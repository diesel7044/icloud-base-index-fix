//! Reusable macOS app lifecycle for programs packaged as one .app bundle.
//!
//! Caller supplies an `AppSpec` (name, bundle id, service label, plist name,
//! installed path, service argument, address and an optional Finder-open hook);
//! this module contains no program-specific text. It handles SMAppService
//! registration from Finder, proof that the background service is actually
//! running with a stable pid, repair of a broken or outdated job, the `app`
//! subcommands and cleanup when the app bundle is moved to the Trash.
//!
//! Two items belong to one app: the background agent (does the work) and the
//! app itself in Open at Login (starts at login and makes sure the agent runs).
//! Only an explicit switch-off (approval required in Login Items, or the switch
//! in the host's own window) keeps them off. NotRegistered and NotFound mean
//! the item needs to be registered.

use objc2_foundation::{NSAppleEventManager, NSProcessInfo, NSString};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Minimum gap between launchctl checks driven by the window tick.
const CHECK_MIN_GAP: Duration = Duration::from_secs(5);
/// Time between two samples that prove the service pid stays alive.
const SETTLE_GAP: Duration = Duration::from_secs(2);
/// How long to wait for a registered job to reach `state = running`.
const STARTUP_WAIT: Duration = Duration::from_secs(10);
/// How long a registered but not yet running job may take to come up before
/// it is repaired. At login launchd and the app start together, and after an
/// update launchd needs about 10 seconds for the restart.
const HEALTHY_START_WAIT: Duration = Duration::from_secs(15);
/// How long to wait for an unregistered job to disappear from launchd.
const GONE_WAIT: Duration = Duration::from_secs(5);
/// How many unregister / register rounds to try before giving up.
const REPAIR_ROUNDS: usize = 3;
/// Poll interval of the bundle watcher and the minimum number of polls before cleanup.
const WATCH_POLL: Duration = Duration::from_secs(2);
const WATCH_MISSING_TICKS: usize = 3;
/// Cap of ~/Library/Logs/<name>/service.log, with slack before trimming.
const LOG_MAX_BYTES: usize = 1024 * 1024;
const LOG_TRIM_SLACK: usize = 64 * 1024;

static LAST_CHECK: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_DECISION: Mutex<Option<CheckDecision>> = Mutex::new(None);
static REPAIR_BUSY: AtomicBool = AtomicBool::new(false);
/// Only one ensure_running or switch at a time in this process: at the first
/// start the window tick and the login path used to race each other, and a
/// check could register the service between a switch-off's unregister and its
/// marker file.
static ENSURE_LOCK: Mutex<()> = Mutex::new(());
/// True while `set_background` holds ENSURE_LOCK and works on both items, so
/// `check_and_repair` does not start a repair from a half-done state.
static SWITCHING: AtomicBool = AtomicBool::new(false);

/// Marks a switch as under way and clears the flag on every return path.
struct SwitchGuard;

impl SwitchGuard {
    fn new() -> Self {
        SWITCHING.store(true, Ordering::SeqCst);
        Self
    }
}

impl Drop for SwitchGuard {
    fn drop(&mut self) {
        SWITCHING.store(false, Ordering::SeqCst);
    }
}

/// Registration state reduced to the cases relevant for service repair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registration {
    Enabled,
    NotRegistered,
    RequiresApproval,
    Other,
}

impl Registration {
    /// ASCII label used in log lines.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::NotRegistered => "not registered",
            Self::RequiresApproval => "requires approval",
            Self::Other => "other",
        }
    }
}

/// Pure decision for a service check: repair only when the service is enabled but not running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairAction {
    /// SMAppService reports enabled but launchd has no running job: register and start it again.
    Repair,
    /// The owner switched it off (or approval is required): do not switch it on again.
    LeaveOff,
    /// Enabled and running: nothing to do.
    Nothing,
}

/// Outcome of a service check, including a throttled tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOutcome {
    Repair,
    LeaveOff,
    Nothing,
    Throttled,
}

/// Decision remembered between checks so a 5-second window tick stays quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckDecision {
    pub status: Registration,
    pub running: bool,
    pub action: RepairAction,
}

/// Result of looking at launchd and SMAppService.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceOutcome {
    pub status: Registration,
    pub running: bool,
    pub pid: Option<u32>,
    pub proof: String,
}

/// Why the background activity is off. `OwnSwitch` is the switch in the
/// host's window, `SystemSettings` is the owner turning it off in Login Items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffReason {
    OwnSwitch,
    SystemSettings,
}

/// What happened to the app's Open at Login entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginEvent {
    /// The app was installed or updated.
    Installed,
    /// The owner turned the background activity on.
    SwitchOn,
    /// The owner turned the background activity off.
    SwitchOff,
}

/// What the small `open-at-login` file remembers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginMemory {
    /// No file yet.
    None,
    /// We added the entry, or adopted one made by hand.
    Added,
    /// The owner's switch-off removed the entry.
    RemovedBySwitch,
}

impl LoginMemory {
    fn as_str(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Added => Some("added"),
            Self::RemovedBySwitch => Some("removed-by-switch"),
        }
    }

    fn parse(text: &str) -> Self {
        match text.trim() {
            "added" => Self::Added,
            "removed-by-switch" => Self::RemovedBySwitch,
            _ => Self::None,
        }
    }
}

/// What to do with the app's Open at Login entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginAction {
    /// Leave the entry and the memory alone.
    Nothing,
    /// The entry is already there: only remember it as added.
    Adopt,
    /// Register the entry, then remember it as added.
    Register,
    /// Unregister and register again (the record holds the old build's hash),
    /// then remember it as added.
    Renew,
    /// Unregister the entry and remember removed-by-switch.
    Unregister,
}

/// Log the first check, any change of decision, and every repair attempt.
pub fn should_log_check(last: Option<CheckDecision>, current: CheckDecision) -> bool {
    last != Some(current) || current.action == RepairAction::Repair
}

/// Pure decision used by the reopen and tick checks.
/// `off` is an explicit choice by the owner: Login Items asks for approval, or
/// the switch in the host's own window left its small file behind.
/// NotRegistered and NotFound mean "register".
pub fn repair_decision(status: Registration, running: bool, off: bool) -> RepairAction {
    if status == Registration::Enabled {
        return if running {
            RepairAction::Nothing
        } else {
            RepairAction::Repair
        };
    }
    if status == Registration::RequiresApproval || off {
        RepairAction::LeaveOff
    } else {
        RepairAction::Repair
    }
}

/// True only when the owner explicitly switched the item off.
/// NotRegistered (never registered, our own unregister or a reset) and NotFound
/// are not off; they mean "register".
pub fn background_off_decision(status: SMAppServiceStatus, own_off: bool) -> bool {
    status != SMAppServiceStatus::Enabled
        && (status == SMAppServiceStatus::RequiresApproval || own_off)
}

/// Exit 0 only when the app was moved to the Trash or switched off on purpose.
/// Any other termination must be non-zero so KeepAlive/SuccessfulExit=false
/// starts the service again after a plain kill or an update.
pub fn serve_exit_code(bundle_gone: bool, off: bool) -> i32 {
    if bundle_gone || off {
        0
    } else {
        1
    }
}

/// Name of the second Login Items list, which holds background services.
/// macOS 27 renamed it; the pure function takes the major version so it can be
/// tested, [`background_list_name`] reads the running system's version.
pub fn background_list_name_for(major: isize) -> &'static str {
    if major >= 27 {
        "Background App Activity"
    } else {
        "App Background Activity"
    }
}

/// Name of the background list on this Mac.
pub fn background_list_name() -> &'static str {
    let version = NSProcessInfo::processInfo().operatingSystemVersion();
    background_list_name_for(version.majorVersion)
}

/// One decision for the app's Open at Login entry.
///
/// `enabled` is the current `mainAppService` status, `memory` is what the
/// `open-at-login` file remembers, and `background_on` is the background
/// activity state (only the `Installed` event uses it).
pub fn login_action(
    event: LoginEvent,
    enabled: bool,
    memory: LoginMemory,
    background_on: bool,
) -> LoginAction {
    match event {
        LoginEvent::Installed => {
            if !background_on {
                return LoginAction::Nothing;
            }
            if enabled {
                // Renew: the record holds the hash of the build it was added for.
                return LoginAction::Renew;
            }
            match memory {
                LoginMemory::Added => LoginAction::Nothing,
                LoginMemory::None | LoginMemory::RemovedBySwitch => LoginAction::Register,
            }
        }
        LoginEvent::SwitchOff => {
            if enabled {
                LoginAction::Unregister
            } else {
                // Already off; an "added" memory stays so it is not re-added.
                LoginAction::Nothing
            }
        }
        LoginEvent::SwitchOn => {
            if memory == LoginMemory::Added && !enabled {
                LoginAction::Nothing
            } else if enabled {
                LoginAction::Adopt
            } else {
                LoginAction::Register
            }
        }
    }
}

/// Keep the newest whole lines of a log within `max_bytes`.
pub fn trimmed_log_bytes(content: &[u8], max_bytes: usize) -> &[u8] {
    if content.len() <= max_bytes || max_bytes == 0 {
        return content;
    }
    let start = content.len() - max_bytes;
    match content[start..].iter().position(|&b| b == b'\n') {
        Some(off) => &content[start + off + 1..],
        None => &content[start..],
    }
}

fn registration_of(status: SMAppServiceStatus) -> Registration {
    match status {
        SMAppServiceStatus::Enabled => Registration::Enabled,
        SMAppServiceStatus::RequiresApproval => Registration::RequiresApproval,
        SMAppServiceStatus::NotRegistered | SMAppServiceStatus::NotFound => Registration::NotRegistered,
        _ => Registration::Other,
    }
}

/// Reserve a launchctl check slot; periodic checks are at most one per 5 seconds.
/// A user reopen passes `force = true` so a job booted out just after the last
/// tick is still repaired immediately.
fn check_allowed(force: bool, last: Option<Instant>, now: Instant) -> bool {
    force
        || last
            .map(|prev| now.duration_since(prev) >= CHECK_MIN_GAP)
            .unwrap_or(true)
}

fn check_slot(force: bool) -> bool {
    let mut last = LAST_CHECK.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let allowed = check_allowed(force, *last, now);
    if allowed {
        *last = Some(now);
    }
    allowed
}

/// True only when this is the exact installed bundle, not a copy elsewhere.
pub fn in_correct_place(bundle: &Path, install_path: &Path) -> bool {
    let a = bundle.to_string_lossy();
    let b = install_path.to_string_lossy();
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// True for a path inside the user's Trash (including a volume's .Trashes).
pub fn is_trashed(path: &Path) -> bool {
    path.components().any(|c| {
        matches!(c, Component::Normal(s) if s == ".Trash" || s == ".Trashes")
    })
}

/// Pure decision: the app is gone only when all observations agree.
pub fn bundle_gone(original_gone: bool, current_gone: bool, install_gone: bool) -> bool {
    original_gone && current_gone && install_gone
}

/// True when the running process started before the current executable was written.
pub fn needs_restart(proc_start: Option<i64>, binary_changed: Option<i64>) -> bool {
    match (proc_start, binary_changed) {
        (Some(start), Some(built)) => start < built - 1,
        _ => false,
    }
}

/// Running service with a positive pid in launchctl's proof.
pub fn running_pid(proof: &str) -> Option<u32> {
    if !proof.contains("state = running") || proof.contains("Could not find service") {
        return None;
    }
    for line in proof.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("pid = ") {
            if let Ok(pid) = rest.trim().parse::<u32>() {
                return (pid > 0).then_some(pid);
            }
        }
    }
    None
}

/// The same pid still running in a second launchctl proof.
pub fn stable_running_pid(first: &str, second: &str) -> Option<u32> {
    match (running_pid(first), running_pid(second)) {
        (Some(a), Some(b)) if a == b => Some(a),
        _ => None,
    }
}

/// The known macOS 27 Launch Constraint Violation: job scheduled, exit 78 (EX_CONFIG).
pub fn spawn_scheduled_ex_config(proof: &str) -> bool {
    proof.contains("spawn scheduled")
        && (proof.contains("last exit code = 78") || proof.contains("EX_CONFIG"))
}

fn job_present(proof: &str) -> bool {
    proof.contains("state = ") && !proof.contains("Could not find service")
}

fn proof_summary(proof: &str) -> String {
    let mut bits: Vec<String> = Vec::new();
    for line in proof.lines() {
        let t = line.trim();
        if t.starts_with("state = ")
            || t.starts_with("pid = ")
            || t.starts_with("last exit code = ")
            || t.contains("Could not find service")
            || t.contains("spawn scheduled")
            || t.contains("spawn failed")
        {
            bits.push(t.to_string());
        }
    }
    if bits.is_empty() {
        "no job state seen".to_string()
    } else {
        bits.join("; ")
    }
}

fn outcome_summary(outcome: &ServiceOutcome) -> String {
    match outcome.pid {
        Some(pid) if outcome.running => format!("running (pid {pid})"),
        _ => proof_summary(&outcome.proof),
    }
}

/// Everything this module needs to know about the app using it.
#[derive(Clone, Copy)]
pub struct AppSpec {
    /// Bundle and display name.
    pub name: &'static str,
    /// Bundle identifier.
    pub label: &'static str,
    /// LaunchAgent label, separate from the bundle identifier.
    pub service_label: &'static str,
    /// Name of the LaunchAgent plist in Contents/Library/LaunchAgents.
    pub plist_name: &'static str,
    /// Absolute path of the installed app bundle.
    pub install_path: &'static str,
    /// Argument that starts the long-running service.
    pub service_arg: &'static str,
    /// Address shown when the app is opened from Finder.
    pub address: &'static str,
    /// Called after registration on a Finder launch (not on a login-item launch).
    pub on_finder_open: Option<fn(&AppSpec, &str)>,
}

impl AppSpec {
    /// Path of the app bundle this process runs from.
    pub fn bundle_dir(&self) -> Option<PathBuf> {
        bundle_dir()
    }

    /// Handle the `app` subcommands and Finder launches. Returns true if handled.
    pub fn handle(&self, args: &[String]) -> bool {
        if args.first().map(String::as_str) == Some("app") {
            match args.get(1).map(String::as_str) {
                Some("register") => match self.set_background(true) {
                    Ok(()) => println!("{}: background activity on", self.service_label),
                    Err(e) => {
                        eprintln!("{}: {e}", self.service_label);
                        std::process::exit(1);
                    }
                },
                Some("unregister") => match self.set_background(false) {
                    Ok(()) => println!("{}: background activity off", self.service_label),
                    Err(e) => {
                        eprintln!("{}: {e}", self.service_label);
                        std::process::exit(1);
                    }
                },
                Some("status") => {
                    let outcome = self.service_state();
                    println!(
                        "{}: {}; {}",
                        self.service_label,
                        status_text(service_status(self.plist_name)),
                        outcome_summary(&outcome)
                    );
                    println!(
                        "Open at Login: {}",
                        if self.open_at_login() { "enabled" } else { "not enabled" }
                    );
                    let off = match self.background_off() {
                        None => "on",
                        Some(OffReason::OwnSwitch) => "off (own switch)",
                        Some(OffReason::SystemSettings) => "off (System Settings)",
                    };
                    println!("{}: {off}", background_list_name());
                }
                _ => {
                    eprintln!("usage: {} app register | unregister | status", self.name);
                    std::process::exit(2);
                }
            }
            return true;
        }
        let finder_launch = args.is_empty() || args.iter().all(|a| a.starts_with("-psn_"));
        if finder_launch && in_app_bundle() {
            if launched_at_login() {
                return true;
            }
            let outcome = self.ensure_running();
            if let Some(hook) = self.on_finder_open {
                hook(self, &outcome_summary(&outcome));
            }
            return true;
        }
        false
    }

    /// Current SMAppService registration status of the background service.
    pub fn status(&self) -> &'static str {
        status_text(service_status(self.plist_name))
    }

    /// One launchctl observation without sleeping.
    pub fn service_state(&self) -> ServiceOutcome {
        let proof = launchctl_print(self.service_label);
        ServiceOutcome {
            status: registration_of(service_status(self.plist_name)),
            running: running_pid(&proof).is_some(),
            pid: running_pid(&proof),
            proof,
        }
    }

    /// Plain-words reason why the background service is not running, or None.
    pub fn service_problem(&self) -> Option<String> {
        let state = self.service_state();
        if state.running {
            return None;
        }
        if let Some(text) = self.background_off_message() {
            return Some(text);
        }
        let raw = service_status(self.plist_name);
        let text = match raw {
            SMAppServiceStatus::RequiresApproval => format!(
                "{} needs approval in Login Items before its background service can run.",
                self.name
            ),
            SMAppServiceStatus::NotFound | SMAppServiceStatus::NotRegistered => format!(
                "{} has no background service registered yet.",
                self.name
            ),
            SMAppServiceStatus::Enabled => format!(
                "The {} background service is not running ({}).",
                self.name,
                proof_summary(&state.proof)
            ),
            _ => format!("The {} background service is not running.", self.name),
        };
        Some(text)
    }

    /// Why the background activity is off, or None when it is on.
    pub fn background_off(&self) -> Option<OffReason> {
        let raw = service_status(self.plist_name);
        if raw == SMAppServiceStatus::Enabled {
            return None;
        }
        if own_background_off(self.name) {
            return Some(OffReason::OwnSwitch);
        }
        if raw == SMAppServiceStatus::RequiresApproval {
            return Some(OffReason::SystemSettings);
        }
        None
    }

    /// Plain-words message for a background activity that is off, or None.
    pub fn background_off_message(&self) -> Option<String> {
        match self.background_off()? {
            OffReason::OwnSwitch => Some(format!(
                "{} background activity is switched off in the app's own window. Turn it on there to let it run in the background.",
                self.name
            )),
            OffReason::SystemSettings => Some(format!(
                "{} is switched off in System Settings > General > Login Items & Extensions > {}. Turn it on there to let it run in the background.",
                self.name,
                background_list_name()
            )),
        }
    }

    /// True when the app itself is in Open at Login.
    pub fn open_at_login(&self) -> bool {
        main_app_status() == SMAppServiceStatus::Enabled
    }

    /// Verify through launchctl that the job is running with a pid that stays,
    /// and repair it when SMAppService still reports enabled. A job that the
    /// owner switched off (not registered / requires approval) is left alone.
    /// `force = true` is used for a user reopen; the window tick passes false.
    /// Registration runs on a worker thread so the main thread is not blocked.
    pub fn check_and_repair(&self, force: bool) -> CheckOutcome {
        if SWITCHING.load(Ordering::SeqCst) {
            return CheckOutcome::Nothing;
        }
        if !check_slot(force) {
            return CheckOutcome::Throttled;
        }
        let raw = service_status(self.plist_name);
        let own_off = own_background_off(self.name);
        let status = registration_of(raw);
        let proof = launchctl_print(self.service_label);
        let running = running_pid(&proof).is_some();
        let action = repair_decision(status, running, background_off_decision(raw, own_off));
        let decision = CheckDecision {
            status,
            running,
            action,
        };
        let write_log = {
            let mut last = LAST_DECISION.lock().unwrap_or_else(|e| e.into_inner());
            let write = should_log_check(*last, decision);
            *last = Some(decision);
            write
        };
        if write_log {
            self.log(&format!(
                "service check: status {}, running: {}, decision: {:?}, launchctl print: {}",
                status.as_str(),
                running,
                action,
                proof_summary(&proof)
            ));
        }
        match action {
            RepairAction::Repair => {
                if !REPAIR_BUSY.swap(true, Ordering::SeqCst) {
                    let spec = *self;
                    std::thread::spawn(move || {
                        spec.ensure_running();
                        REPAIR_BUSY.store(false, Ordering::SeqCst);
                    });
                }
                CheckOutcome::Repair
            }
            RepairAction::LeaveOff => CheckOutcome::LeaveOff,
            RepairAction::Nothing => CheckOutcome::Nothing,
        }
    }

    /// Register the LaunchAgent, restart it once if an update left the old
    /// binary running, and prove through launchctl that a stable pid runs.
    /// Never switches on a service the owner turned off.
    ///
    /// One call at a time in this process. A job that is registered but not
    /// running yet gets up to 15 seconds before it is repaired: at login
    /// launchd and the app start together.
    pub fn ensure_running(&self) -> ServiceOutcome {
        let _one_at_a_time = ENSURE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_running_locked()
    }

    /// `ensure_running` without taking ENSURE_LOCK: the caller already holds it.
    fn ensure_running_locked(&self) -> ServiceOutcome {
        prepare_dirs(self.name);
        let raw = service_status(self.plist_name);
        let off = background_off_decision(raw, own_background_off(self.name));
        if raw == SMAppServiceStatus::Enabled {
            clear_background_off(self.name);
            let first = self.wait_running(Duration::from_millis(1));
            if first.running {
                if binary_is_old(first.pid) {
                    self.log("service: running binary is older than the installed app; restarting once");
                    let extra = kickstart(self.service_label);
                    let after = self.wait_running(STARTUP_WAIT);
                    self.log(&format!(
                        "service: after restart {extra}; {}",
                        outcome_summary(&after)
                    ));
                    if after.running {
                        return after;
                    }
                } else {
                    return first;
                }
            } else {
                self.log("service: enabled but not running yet; waiting for launchd");
                let waited = self.wait_running(HEALTHY_START_WAIT);
                if waited.running {
                    self.log(&format!("service: came up by itself; {}", outcome_summary(&waited)));
                    return waited;
                }
                self.log(&format!(
                    "service: still not running after waiting; {}",
                    proof_summary(&waited.proof)
                ));
            }
        }
        if off {
            let outcome = self.service_state();
            self.log(&format!(
                "service: switched off ({}); leaving off; {}",
                status_text(raw),
                proof_summary(&outcome.proof)
            ));
            return outcome;
        }
        for round in 1..=REPAIR_ROUNDS {
            let raw = service_status(self.plist_name);
            let own_off = own_background_off(self.name);
            if raw == SMAppServiceStatus::Enabled && own_off {
                clear_background_off(self.name);
            }
            if background_off_decision(raw, own_off) {
                self.log(&format!(
                    "service: switched off during repair ({}); stopping",
                    status_text(raw)
                ));
                return self.service_state();
            }
            if raw == SMAppServiceStatus::Enabled {
                let svc = agent_service(self.plist_name);
                let unreg = match unsafe { svc.unregisterAndReturnError() } {
                    Ok(()) => "unregistered".to_string(),
                    Err(e) => format!("unregister: {}", e.localizedDescription()),
                };
                wait_job_gone(self.service_label, GONE_WAIT);
                self.log(&format!("service: round {round}/{REPAIR_ROUNDS}: {unreg}"));
            } else {
                // A never registered item is not unregistered: that call only
                // logs "Operation not permitted".
                self.log(&format!(
                    "service: round {round}/{REPAIR_ROUNDS}: {}; registering",
                    status_text(raw)
                ));
            }
            let svc = agent_service(self.plist_name);
            let reg = match unsafe { svc.registerAndReturnError() } {
                Ok(()) => status_text(unsafe { svc.status() }).to_string(),
                Err(e) => format!(
                    "{} ({})",
                    status_text(unsafe { svc.status() }),
                    e.localizedDescription()
                ),
            };
            let outcome = self.wait_running(STARTUP_WAIT);
            self.log(&format!(
                "service: round {round}/{REPAIR_ROUNDS}: register {reg}; {}",
                outcome_summary(&outcome)
            ));
            if outcome.running {
                return outcome;
            }
        }
        self.service_state()
    }

    /// The switch in the host's window: on registers and starts the background
    /// service and puts the app in Open at Login; off unregisters both and
    /// remembers the owner's choice so later starts do not switch it on again.
    /// Blocking, so a window calls it on a worker thread.
    pub fn set_background(&self, on: bool) -> Result<(), String> {
        // One lock for the whole switch: no ensure_running and no check may see
        // "unregistered, no marker yet" between the two steps.
        let _one_at_a_time = ENSURE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _switching = SwitchGuard::new();
        if on {
            clear_background_off(self.name);
            self.apply_login_action(LoginEvent::SwitchOn, true);
            let outcome = self.ensure_running_locked();
            if service_status(self.plist_name) == SMAppServiceStatus::Enabled {
                Ok(())
            } else {
                Err(outcome_summary(&outcome))
            }
        } else {
            if service_status(self.plist_name) == SMAppServiceStatus::Enabled {
                self.unregister();
            }
            self.apply_login_action(LoginEvent::SwitchOff, false);
            if service_status(self.plist_name) == SMAppServiceStatus::Enabled {
                Err("service is still enabled".to_string())
            } else {
                mark_background_off(self.name);
                Ok(())
            }
        }
    }

    /// Called only at `installed` (not at a Finder start: it renews the Open
    /// at Login entry): clean start after a reinstall, the Open at Login rule,
    /// then the background service. Both respect an owner's switch-off.
    pub fn install_items(&self) -> ServiceOutcome {
        let _one_at_a_time = ENSURE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.clean_start();
        let background_on = self.background_off().is_none();
        self.apply_login_action(LoginEvent::Installed, background_on);
        self.ensure_running_locked()
    }

    /// Called only at `installed`: when macOS has no service item at all and
    /// this bundle was created after the background-off marker, the app had
    /// been removed and reinstalled, so start clean.
    pub fn clean_start(&self) {
        if service_status(self.plist_name) != SMAppServiceStatus::NotFound {
            return;
        }
        let Some(marker) = background_off_marker(self.name) else { return };
        let Ok(meta) = std::fs::metadata(&marker) else { return };
        let marker_written = meta.created().ok().or_else(|| meta.modified().ok());
        let bundle_created = self
            .bundle_dir()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.created().ok());
        if clean_start_after_removal(SMAppServiceStatus::NotFound, bundle_created, marker_written) {
            clear_background_off(self.name);
        }
    }

    /// Exit code for `serve` after it stops: 0 only for Trash removal or an
    /// intentional off switch, non-zero otherwise so launchd keeps it alive.
    pub fn serve_exit_code(&self) -> i32 {
        let gone = bundle_dir()
            .is_some_and(|p| is_trashed(&p) || !p.exists());
        let raw = service_status(self.plist_name);
        let off = background_off_decision(raw, own_background_off(self.name));
        serve_exit_code(gone, off)
    }

    /// Kickstart the running service once (used after Full Disk Access is granted).
    pub fn kickstart(&self) -> String {
        let msg = kickstart(self.service_label);
        self.log(&format!(
            "kickstart: {msg}; {}",
            proof_summary(&launchctl_print(self.service_label))
        ));
        msg
    }

    /// Unregister the LaunchAgent and wait until its job is gone.
    pub fn unregister(&self) {
        prepare_dirs(self.name);
        let svc = agent_service(self.plist_name);
        let text = match unsafe { svc.unregisterAndReturnError() } {
            Ok(()) => status_text(unsafe { svc.status() }).to_string(),
            Err(e) => format!("{} ({})", status_text(unsafe { svc.status() }), e.localizedDescription()),
        };
        wait_job_gone(self.service_label, GONE_WAIT);
        log_line(self.name, &format!("unregister: {text}"));
        println!("{}: {text}", self.service_label);
    }

    /// Watch our own bundle while the service runs; remove app data, the
    /// background service and the Open at Login entry after the bundle is
    /// gone or moved to the Trash.
    pub fn watch_bundle(&self) {
        let Some(original) = bundle_dir() else { return };
        let install_path = self.install_path;
        let wait = self_remove_wait(self.label);
        let name = self.name;
        let label = self.service_label;
        let plist = self.plist_name;
        std::thread::spawn(move || {
            let mut missing_since: Option<Instant> = None;
            loop {
                std::thread::sleep(WATCH_POLL);
                let current = current_bundle_dir();
                let original_gone = is_trashed(&original) || !original.exists();
                let current_gone = match &current {
                    Some(p) => is_trashed(p) || !p.exists(),
                    None => true,
                };
                let install = Path::new(install_path);
                let install_gone = is_trashed(install) || !install.exists();
                if !bundle_gone(original_gone, current_gone, install_gone) {
                    missing_since = None;
                    continue;
                }
                let since = *missing_since.get_or_insert_with(Instant::now);
                if since.elapsed() < wait {
                    continue;
                }
                log_line(name, "bundle is gone or in the Trash; removing own data, service and login items");
                trash_own_data(name);
                let main = unsafe { SMAppService::mainAppService() };
                let _ = unsafe { main.unregisterAndReturnError() };
                let svc = agent_service(plist);
                let _ = unsafe { svc.unregisterAndReturnError() };
                let uid = unsafe { libc::getuid() };
                let target = format!("gui/{uid}/{label}");
                let _ = Command::new("/bin/launchctl").args(["bootout", &target]).status();
                std::process::exit(0);
            }
        });
    }

    /// Append one timestamped line to ~/Library/Logs/<name>/service.log.
    pub fn log(&self, msg: &str) {
        log_line(self.name, msg);
    }

    /// Carry out one Open at Login decision and update the memory file.
    fn apply_login_action(&self, event: LoginEvent, background_on: bool) {
        let enabled = self.open_at_login();
        let memory = read_login_memory(self.name);
        let action = login_action(event, enabled, memory, background_on);
        self.log(&format!(
            "open at login: event {event:?}, enabled {enabled}, memory {memory:?} -> {action:?}"
        ));
        match action {
            LoginAction::Nothing => {}
            LoginAction::Adopt => write_login_memory(self.name, LoginMemory::Added),
            LoginAction::Register => match register_main_app() {
                Ok(()) => write_login_memory(self.name, LoginMemory::Added),
                Err(e) => self.log(&format!("open at login: register failed: {e}")),
            },
            LoginAction::Renew => {
                if let Err(e) = unregister_main_app() {
                    self.log(&format!("open at login: unregister for renew failed: {e}"));
                }
                match register_main_app() {
                    Ok(()) => write_login_memory(self.name, LoginMemory::Added),
                    Err(first) => {
                        self.log(&format!(
                            "open at login: register after renew failed: {first}; trying once more"
                        ));
                        match register_main_app() {
                            Ok(()) => write_login_memory(self.name, LoginMemory::Added),
                            Err(second) => {
                                self.log(&format!("open at login: second register failed: {second}"))
                            }
                        }
                    }
                }
            }
            LoginAction::Unregister => {
                if let Err(e) = unregister_main_app() {
                    self.log(&format!("open at login: unregister failed: {e}"));
                }
                write_login_memory(self.name, LoginMemory::RemovedBySwitch);
            }
        }
    }

    /// Wait until launchd shows a running service with a pid that stays.
    fn wait_running(&self, timeout: Duration) -> ServiceOutcome {
        let deadline = Instant::now() + timeout;
        loop {
            let proof = launchctl_print(self.service_label);
            if running_pid(&proof).is_some() {
                std::thread::sleep(SETTLE_GAP);
                let second = launchctl_print(self.service_label);
                if let Some(pid) = stable_running_pid(&proof, &second) {
                    return ServiceOutcome {
                        status: registration_of(service_status(self.plist_name)),
                        running: true,
                        pid: Some(pid),
                        proof: second,
                    };
                }
            }
            if Instant::now() >= deadline {
                return ServiceOutcome {
                    status: registration_of(service_status(self.plist_name)),
                    running: false,
                    pid: None,
                    proof,
                };
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

fn prepare_dirs(name: &str) {
    if let Ok(home) = std::env::var("HOME") {
        let _ = std::fs::create_dir_all(PathBuf::from(&home).join("Library/Logs").join(name));
        let _ = std::fs::create_dir_all(PathBuf::from(&home).join("Library/Application Support").join(name));
    }
}

fn support_dir(name: &str) -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|home| PathBuf::from(home).join("Library/Application Support").join(name))
}

/// Small file remembering the owner's explicit switch-off in our own window.
fn background_off_marker(name: &str) -> Option<PathBuf> {
    support_dir(name).map(|dir| dir.join("background-off"))
}

fn own_background_off(name: &str) -> bool {
    background_off_marker(name).is_some_and(|p| p.exists())
}

fn mark_background_off(name: &str) {
    if let Some(path) = background_off_marker(name) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, b"off\n");
    }
}

fn clear_background_off(name: &str) {
    if let Some(path) = background_off_marker(name) {
        let _ = std::fs::remove_file(path);
    }
}

/// Small file remembering what happened to the app's Open at Login entry.
fn open_at_login_memory_path(name: &str) -> Option<PathBuf> {
    support_dir(name).map(|dir| dir.join("open-at-login"))
}

fn read_login_memory(name: &str) -> LoginMemory {
    open_at_login_memory_path(name)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|text| LoginMemory::parse(&text))
        .unwrap_or(LoginMemory::None)
}

fn write_login_memory(name: &str, memory: LoginMemory) {
    let Some(path) = open_at_login_memory_path(name) else { return };
    match memory.as_str() {
        Some(text) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, format!("{text}\n"));
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Pure decision for a clean start at `installed` after the app was removed:
/// macOS has no service item at all, and this bundle is newer than the marker.
pub fn clean_start_after_removal(
    status: SMAppServiceStatus,
    bundle_created: Option<SystemTime>,
    marker_written: Option<SystemTime>,
) -> bool {
    status == SMAppServiceStatus::NotFound
        && matches!((bundle_created, marker_written), (Some(b), Some(m)) if b > m)
}

fn main_app_service() -> objc2::rc::Retained<SMAppService> {
    unsafe { SMAppService::mainAppService() }
}

fn main_app_status() -> SMAppServiceStatus {
    unsafe { main_app_service().status() }
}

fn register_main_app() -> Result<(), String> {
    let svc = main_app_service();
    unsafe { svc.registerAndReturnError() }.map_err(|e| e.localizedDescription().to_string())
}

fn unregister_main_app() -> Result<(), String> {
    let svc = main_app_service();
    unsafe { svc.unregisterAndReturnError() }.map_err(|e| e.localizedDescription().to_string())
}

fn agent_service(plist_name: &str) -> objc2::rc::Retained<SMAppService> {
    unsafe { SMAppService::agentServiceWithPlistName(&NSString::from_str(plist_name)) }
}

pub fn service_status(plist_name: &str) -> SMAppServiceStatus {
    unsafe { agent_service(plist_name).status() }
}

fn kickstart(label: &str) -> String {
    let uid = unsafe { libc::getuid() };
    let target = format!("gui/{uid}/{label}");
    match Command::new("/bin/launchctl").args(["kickstart", "-k", &target]).output() {
        Ok(out) if out.status.success() => "kickstarted".to_string(),
        Ok(out) => format!("kickstart failed: {}", String::from_utf8_lossy(&out.stderr).trim()),
        Err(e) => format!("kickstart failed: {e}"),
    }
}

fn launchctl_print(label: &str) -> String {
    let uid = unsafe { libc::getuid() };
    let target = format!("gui/{uid}/{label}");
    match Command::new("/bin/launchctl").args(["print", &target]).output() {
        Ok(out) => format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .trim()
        .to_string(),
        Err(e) => format!("launchctl print failed: {e}"),
    }
}

fn wait_job_gone(label: &str, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if !job_present(&launchctl_print(label)) {
            return;
        }
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Newest of the executable's mtime and ctime: ctime changes when an installer
/// replaces the file even if the file's mtime came from the build.
fn binary_changed_epoch() -> Option<i64> {
    let exe = std::env::current_exe().ok()?;
    let out = Command::new("/usr/bin/stat").args(["-f", "%m %c"]).arg(&exe).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut nums = text.split_whitespace();
    let mtime = nums.next()?.parse::<i64>().ok()?;
    let ctime = nums.next()?.parse::<i64>().ok()?;
    Some(mtime.max(ctime))
}

fn process_start_epoch(pid: u32) -> Option<i64> {
    let out = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let started = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let out = Command::new("/bin/date")
        .args(["-j", "-f", "%a %b %e %H:%M:%S %Y", &started, "+%s"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse::<i64>().ok()
}

fn binary_is_old(pid: Option<u32>) -> bool {
    needs_restart(pid.and_then(process_start_epoch), binary_changed_epoch())
}

fn status_text(status: SMAppServiceStatus) -> &'static str {
    match status {
        SMAppServiceStatus::Enabled => "enabled",
        SMAppServiceStatus::RequiresApproval => "requires approval",
        SMAppServiceStatus::NotFound => "not found",
        SMAppServiceStatus::NotRegistered => "not registered",
        _ => "other",
    }
}

fn log_line(name: &str, msg: &str) {
    eprintln!("{name}: {msg}");
    let Ok(home) = std::env::var("HOME") else { return };
    let dir = PathBuf::from(&home).join("Library/Logs").join(name);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let line = format!("{secs} {msg}\n");
    let path = dir.join("service.log");
    let mut f = match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(f) => f,
        Err(_) => return,
    };
    use std::io::Write;
    let _ = f.write_all(line.as_bytes());
    drop(f);
    let too_big = std::fs::metadata(&path)
        .map(|m| m.len() as usize > LOG_MAX_BYTES + LOG_TRIM_SLACK)
        .unwrap_or(false);
    if too_big {
        if let Ok(text) = std::fs::read(&path) {
            let trimmed = trimmed_log_bytes(&text, LOG_MAX_BYTES);
            if trimmed.len() < text.len() {
                let _ = std::fs::write(&path, trimmed);
            }
        }
    }
}

fn trash_own_data(name: &str) {
    let Ok(home) = std::env::var("HOME") else { return };
    let trash = PathBuf::from(&home).join(".Trash");
    if std::fs::create_dir_all(&trash).is_err() {
        return;
    }
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    for sub in [
        PathBuf::from(&home).join("Library/Logs").join(name),
        PathBuf::from(&home).join("Library/Application Support").join(name),
    ] {
        if !sub.exists() {
            continue;
        }
        let base = sub.file_name().and_then(|s| s.to_str()).unwrap_or("app-data");
        let mut dest = trash.join(format!("{base}-{suffix}"));
        let mut n = 1;
        while dest.exists() {
            dest = trash.join(format!("{base}-{suffix}-{n}"));
            n += 1;
        }
        if let Err(e) = std::fs::rename(&sub, &dest) {
            eprintln!("{name}: cannot move {} to Trash: {e}", sub.display());
        }
    }
}

fn in_app_bundle() -> bool {
    bundle_dir().is_some()
}

fn bundle_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().and_then(|e| e.to_str()) == Some("app")).map(Path::to_path_buf)
}

/// Resolve the bundle of the current executable again on every watcher tick:
/// moving the app can change what `current_exe()` reports.
fn current_bundle_dir() -> Option<PathBuf> {
    bundle_dir()
}

/// Login item launches carry the AppleEvent attribute keyAELaunchedAsLogInItem ('lgin'),
/// or the LaunchAgent environment marker set in the bundle's plist.
fn launched_at_login() -> bool {
    if std::env::var("LAUNCHED_AS_LOGIN_ITEM").as_deref() == Ok("1") {
        return true;
    }
    let mgr = NSAppleEventManager::sharedAppleEventManager();
    let Some(event) = mgr.currentAppleEvent() else { return false };
    let Some(attr) = event.attributeDescriptorForKeyword(0x6C67696E) else { return false };
    attr.booleanValue() != 0 || attr.enumCodeValue() == 0x74727565
}

fn self_remove_wait(label: &str) -> Duration {
    let tail = label.rsplit('.').next().unwrap_or(label);
    let key = format!("{}_SELF_REMOVE_WAIT", tail.to_ascii_uppercase().replace('-', "_"));
    let secs = std::env::var(&key)
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(WATCH_POLL.as_secs_f64() * WATCH_MISSING_TICKS as f64);
    Duration::from_secs_f64(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNNING: &str = "gui/501/com.example.app.background = {\n\tstate = running\n\tpid = 33202\n}";
    const EX_CONFIG: &str = "gui/501/com.example.app.background = {\n\tstate = waiting\n\tspawn scheduled = 1\n\tlast exit code = 78: EX_CONFIG\n}";
    const NOT_FOUND: &str = "Could not find service \"com.example.app.background\" in domain for gui/501";

    #[test]
    fn running_requires_state_running_and_pid() {
        assert_eq!(running_pid(RUNNING), Some(33202));
        assert_eq!(running_pid(EX_CONFIG), None);
        assert_eq!(running_pid(NOT_FOUND), None);
        assert_eq!(running_pid("state = waiting\n\tpid = 33202"), None);
        assert_eq!(running_pid("state = running"), None);
        assert_eq!(running_pid("state = running\n\tpid = 0"), None);
    }

    #[test]
    fn spawn_scheduled_with_ex_config_is_not_running() {
        assert!(spawn_scheduled_ex_config(EX_CONFIG));
        assert!(!spawn_scheduled_ex_config(RUNNING));
        assert!(!spawn_scheduled_ex_config(NOT_FOUND));
    }

    #[test]
    fn stable_pid_requires_the_same_pid_twice() {
        assert_eq!(stable_running_pid(RUNNING, RUNNING), Some(33202));
        assert_eq!(stable_running_pid(RUNNING, "state = running\n\tpid = 33203"), None);
        assert_eq!(stable_running_pid(RUNNING, EX_CONFIG), None);
    }

    #[test]
    fn not_loaded_is_reported_by_launchctl_proof() {
        assert!(job_present(RUNNING));
        assert!(!job_present(NOT_FOUND));
        assert!(!job_present(""));
    }

    #[test]
    fn enabled_without_running_repairs() {
        assert_eq!(repair_decision(Registration::Enabled, false, false), RepairAction::Repair);
    }

    #[test]
    fn enabled_and_running_does_nothing() {
        assert_eq!(repair_decision(Registration::Enabled, true, false), RepairAction::Nothing);
    }

    #[test]
    fn not_registered_means_register() {
        for status in [Registration::NotRegistered, Registration::Other] {
            assert_eq!(repair_decision(status, false, false), RepairAction::Repair);
            assert_eq!(repair_decision(status, true, false), RepairAction::Repair);
        }
    }

    #[test]
    fn explicit_off_or_approval_is_left_off() {
        for status in [Registration::NotRegistered, Registration::RequiresApproval, Registration::Other] {
            assert_eq!(repair_decision(status, false, true), RepairAction::LeaveOff);
            assert_eq!(repair_decision(status, true, true), RepairAction::LeaveOff);
        }
        assert_eq!(repair_decision(Registration::RequiresApproval, false, false), RepairAction::LeaveOff);
    }

    #[test]
    fn background_off_decision_needs_explicit_choice() {
        assert!(!background_off_decision(SMAppServiceStatus::NotRegistered, false));
        assert!(!background_off_decision(SMAppServiceStatus::NotFound, false));
        assert!(!background_off_decision(SMAppServiceStatus::Enabled, true));
        assert!(background_off_decision(SMAppServiceStatus::RequiresApproval, false));
        assert!(background_off_decision(SMAppServiceStatus::NotRegistered, true));
        assert!(background_off_decision(SMAppServiceStatus::NotFound, true));
    }

    #[test]
    fn registration_of_maps_smappservice_statuses() {
        assert_eq!(registration_of(SMAppServiceStatus::Enabled), Registration::Enabled);
        assert_eq!(registration_of(SMAppServiceStatus::RequiresApproval), Registration::RequiresApproval);
        assert_eq!(registration_of(SMAppServiceStatus::NotFound), Registration::NotRegistered);
        assert_eq!(registration_of(SMAppServiceStatus::NotRegistered), Registration::NotRegistered);
        assert_eq!(registration_of(SMAppServiceStatus(99)), Registration::Other);
    }

    #[test]
    fn serve_exit_is_zero_only_for_trash_or_off() {
        assert_eq!(serve_exit_code(true, false), 0);
        assert_eq!(serve_exit_code(false, true), 0);
        assert_eq!(serve_exit_code(true, true), 0);
        assert_eq!(serve_exit_code(false, false), 1);
    }

    #[test]
    fn log_trim_keeps_newest_whole_lines() {
        let mut text = String::new();
        for i in 0..100 {
            text.push_str(&format!("{i} line of log text\n"));
        }
        let kept = trimmed_log_bytes(text.as_bytes(), 200);
        assert!(kept.len() <= 200);
        assert!(kept.starts_with(b"9"));
        assert!(kept.ends_with(b"99 line of log text\n"));
        assert!(text.ends_with(std::str::from_utf8(kept).unwrap()));
        assert!(kept.iter().filter(|&&b| b == b'\n').count() >= 9);
        assert_eq!(trimmed_log_bytes(b"short\n", 200), b"short\n");
    }

    #[test]
    fn wrong_place_is_not_the_installed_bundle() {
        let installed = Path::new("/Applications/Example.app");
        assert!(in_correct_place(installed, installed));
        assert!(!in_correct_place(Path::new("/Users/me/.Trash/Example.app"), installed));
        assert!(!in_correct_place(Path::new("/Users/me/Downloads/Example.app"), installed));
        assert!(!in_correct_place(Path::new("/Applications/Example.app-build-copy"), installed));
    }

    #[test]
    fn trash_and_bundle_gone_decisions() {
        assert!(is_trashed(Path::new("/Users/me/.Trash/Example.app")));
        assert!(is_trashed(Path::new("/Volumes/Disk/.Trashes/501/Example.app")));
        assert!(!is_trashed(Path::new("/Applications/Example.app")));
        assert!(bundle_gone(true, true, true));
        assert!(!bundle_gone(true, false, true));
    }

    #[test]
    fn old_binary_needs_one_restart() {
        assert!(needs_restart(Some(1000), Some(2000)));
        assert!(!needs_restart(Some(2000), Some(2000)));
        assert!(!needs_restart(Some(3000), Some(2000)));
        assert!(!needs_restart(None, Some(2000)));
        assert!(!needs_restart(Some(1000), None));
    }

    #[test]
    fn periodic_checks_are_at_least_five_seconds_apart() {
        let base = Instant::now();
        assert!(check_allowed(false, None, base));
        assert!(!check_allowed(false, Some(base), base + Duration::from_secs(4)));
        assert!(check_allowed(false, Some(base), base + Duration::from_secs(5)));
        assert!(check_allowed(true, Some(base), base + Duration::from_millis(1)));
    }

    #[test]
    fn repeated_steady_decision_is_not_logged() {
        let steady = CheckDecision { status: Registration::Enabled, running: true, action: RepairAction::Nothing };
        let off = CheckDecision { status: Registration::Other, running: false, action: RepairAction::LeaveOff };
        assert!(should_log_check(None, steady));
        assert!(!should_log_check(Some(steady), steady));
        assert!(should_log_check(Some(steady), off));
        assert!(!should_log_check(Some(off), off));
    }

    #[test]
    fn changed_decision_or_repair_is_logged() {
        let repair = CheckDecision { status: Registration::Enabled, running: false, action: RepairAction::Repair };
        let steady = CheckDecision { status: Registration::Enabled, running: true, action: RepairAction::Nothing };
        assert!(should_log_check(None, repair));
        assert!(should_log_check(Some(repair), repair));
        assert!(should_log_check(Some(repair), steady));
        assert!(!should_log_check(Some(steady), steady));
    }

    #[test]
    fn proof_summary_keeps_state_pid_and_failure() {
        assert!(proof_summary(EX_CONFIG).contains("last exit code = 78"));
        assert!(proof_summary(NOT_FOUND).contains("Could not find service"));
        assert_eq!(proof_summary(""), "no job state seen");
    }

    #[test]
    fn clean_start_requires_not_found_and_a_newer_bundle() {
        let older = UNIX_EPOCH + Duration::from_secs(1000);
        let newer = UNIX_EPOCH + Duration::from_secs(2000);
        assert!(clean_start_after_removal(SMAppServiceStatus::NotFound, Some(newer), Some(older)));
        assert!(!clean_start_after_removal(SMAppServiceStatus::NotFound, Some(older), Some(newer)));
        assert!(!clean_start_after_removal(SMAppServiceStatus::NotFound, Some(newer), Some(newer)));
        assert!(!clean_start_after_removal(SMAppServiceStatus::NotFound, None, Some(older)));
        assert!(!clean_start_after_removal(SMAppServiceStatus::NotFound, Some(newer), None));
        assert!(!clean_start_after_removal(SMAppServiceStatus::NotRegistered, Some(newer), Some(older)));
        assert!(!clean_start_after_removal(SMAppServiceStatus::Enabled, Some(newer), Some(older)));
    }

    #[test]
    fn background_list_names_follow_macos_version() {
        assert_eq!(background_list_name_for(15), "App Background Activity");
        assert_eq!(background_list_name_for(26), "App Background Activity");
        assert_eq!(background_list_name_for(27), "Background App Activity");
        assert_eq!(background_list_name_for(28), "Background App Activity");
    }

    #[test]
    fn login_memory_round_trip() {
        assert_eq!(LoginMemory::None.as_str(), None);
        assert_eq!(LoginMemory::Added.as_str(), Some("added"));
        assert_eq!(LoginMemory::RemovedBySwitch.as_str(), Some("removed-by-switch"));
        assert_eq!(LoginMemory::parse("added\n"), LoginMemory::Added);
        assert_eq!(LoginMemory::parse(" removed-by-switch "), LoginMemory::RemovedBySwitch);
        assert_eq!(LoginMemory::parse(""), LoginMemory::None);
        assert_eq!(LoginMemory::parse("something else"), LoginMemory::None);
    }

    #[test]
    fn installed_respects_background_off() {
        for enabled in [true, false] {
            for memory in [LoginMemory::None, LoginMemory::Added, LoginMemory::RemovedBySwitch] {
                assert_eq!(
                    login_action(LoginEvent::Installed, enabled, memory, false),
                    LoginAction::Nothing
                );
            }
        }
    }

    #[test]
    fn installed_registers_adopts_and_renews() {
        // Nothing remembered: register, or adopt a hand-made entry by renewing it.
        assert_eq!(login_action(LoginEvent::Installed, false, LoginMemory::None, true), LoginAction::Register);
        assert_eq!(login_action(LoginEvent::Installed, true, LoginMemory::None, true), LoginAction::Renew);
        // We added it and it is still there: renew for the new build's hash.
        assert_eq!(login_action(LoginEvent::Installed, true, LoginMemory::Added, true), LoginAction::Renew);
        // We added it and the owner removed it: leave it.
        assert_eq!(login_action(LoginEvent::Installed, false, LoginMemory::Added, true), LoginAction::Nothing);
        // Our switch removed it: only put it back while the background is on.
        assert_eq!(login_action(LoginEvent::Installed, false, LoginMemory::RemovedBySwitch, true), LoginAction::Register);
        assert_eq!(login_action(LoginEvent::Installed, true, LoginMemory::RemovedBySwitch, true), LoginAction::Renew);
    }

    #[test]
    fn switch_off_removes_an_enabled_entry() {
        assert_eq!(login_action(LoginEvent::SwitchOff, true, LoginMemory::None, false), LoginAction::Unregister);
        assert_eq!(login_action(LoginEvent::SwitchOff, true, LoginMemory::Added, false), LoginAction::Unregister);
        assert_eq!(login_action(LoginEvent::SwitchOff, false, LoginMemory::Added, false), LoginAction::Nothing);
        assert_eq!(login_action(LoginEvent::SwitchOff, false, LoginMemory::None, false), LoginAction::Nothing);
    }

    #[test]
    fn update_from_the_1_2_0_state_turns_both_items_on() {
        // The owner's Mac: the old `switched-off` marker (not read any more),
        // no service item, an Open at Login record that is there but not
        // enabled, and no memory file. Full Disk Access is already granted.
        let old_marker_is_ignored = false;
        assert!(!background_off_decision(
            SMAppServiceStatus::NotRegistered,
            old_marker_is_ignored
        ));
        assert_eq!(
            repair_decision(Registration::NotRegistered, false, false),
            RepairAction::Repair
        );
        assert_eq!(
            login_action(LoginEvent::Installed, false, LoginMemory::None, true),
            LoginAction::Register
        );
    }

    #[test]
    fn a_switch_off_survives_an_update() {
        // Switched off in 1.3.0 (marker, service unregistered, entry removed by
        // the switch), then 1.3.1 is installed: everything stays off.
        assert!(background_off_decision(SMAppServiceStatus::NotRegistered, true));
        assert_eq!(
            repair_decision(Registration::NotRegistered, false, true),
            RepairAction::LeaveOff
        );
        assert_eq!(
            login_action(LoginEvent::Installed, false, LoginMemory::RemovedBySwitch, false),
            LoginAction::Nothing
        );
    }

    #[test]
    fn an_entry_removed_by_the_owner_stays_out_while_the_service_stays_on() {
        // We had added it (memory "added"); the owner removed it in System
        // Settings; then an update: the entry is not put back, the service is
        // enabled and running and is left alone.
        assert_eq!(
            login_action(LoginEvent::Installed, false, LoginMemory::Added, true),
            LoginAction::Nothing
        );
        assert_eq!(
            repair_decision(Registration::Enabled, true, false),
            RepairAction::Nothing
        );
        assert!(!background_off_decision(SMAppServiceStatus::Enabled, false));
    }

    #[test]
    fn switch_on_registers_unless_remembered() {
        assert_eq!(login_action(LoginEvent::SwitchOn, false, LoginMemory::Added, true), LoginAction::Nothing);
        assert_eq!(login_action(LoginEvent::SwitchOn, false, LoginMemory::None, true), LoginAction::Register);
        assert_eq!(login_action(LoginEvent::SwitchOn, false, LoginMemory::RemovedBySwitch, true), LoginAction::Register);
        assert_eq!(login_action(LoginEvent::SwitchOn, true, LoginMemory::None, true), LoginAction::Adopt);
    }
}
