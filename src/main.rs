//! iCloud Base Index Fix: silent background index agent and one-time setup window.

mod permissions;
mod setup;

use icloud_base_index_fix::fix::{self, ExeStamp, StatusRecord};
use icloud_base_index_fix::macapp::{self, AppSpec, OffReason};
use icloud_base_index_fix::names::{ID, INSTALL_PATH, NAME, PLIST, SERVICE, TAGLINE};
use setup::{LoginStart, LoginState, Permission, SetupConfig};
use std::os::unix::io::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const APP: AppSpec = AppSpec {
    name: NAME,
    label: ID,
    service_label: SERVICE,
    plist_name: PLIST,
    install_path: INSTALL_PATH,
    service_arg: "service",
    address: "System Settings > General > Login Items & Extensions",
    on_finder_open: None,
};

/// A status older than two minutes while the service is said to run counts as
/// a problem only when its outcome was not good.
const STALE_STATUS_SECS: u64 = 120;
/// Time allowed for a freshly started or updated service to write a good outcome.
const INSTALL_SETTLE_SECS: u64 = 15;
/// Secondary line under the window's switch when the background is on.
const ON_TEXT: &str = "On: the index is watched all the time, also after a restart.";
/// Secondary line under the window's switch when the background is off.
const OFF_TEXT: &str =
    "Off: nobody watches the index. The program does nothing until you turn it on.";
static WINDOW_LOCK: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn main_thread() -> objc2::MainThreadMarker {
    objc2::MainThreadMarker::new().expect("AppKit must be used on the main thread")
}

fn show_message(text: &str) {
    use objc2_app_kit::{NSAlert, NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::NSString;
    let app = NSApplication::sharedApplication(main_thread());
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let alert = NSAlert::new(main_thread());
    alert.setMessageText(&NSString::from_str(text));
    let _ = alert.runModal();
}

fn installed_exe() -> PathBuf {
    Path::new(APP.install_path).join("Contents/MacOS").join(NAME)
}

/// Pure decision: the no-access loop may re-execute itself only while our
/// executable is still at its place in the installed app. Once the app is in
/// the Trash, stay in the loop and let `watch_bundle` do the clean-up.
fn may_re_exec(exe: &Path, installed: &Path, present: bool) -> bool {
    present && exe == installed
}

fn re_exec_allowed(exe: &Path) -> bool {
    may_re_exec(exe, &installed_exe(), exe.is_file())
}

/// Plain-words problem from the last service outcome, if the index is not in place.
pub fn status_problem(rec: Option<&StatusRecord>, now: u64) -> Option<String> {
    let Some(rec) = rec else {
        return Some("Checking the index; no outcome yet.".to_string());
    };
    let good = matches!(rec.code.as_str(), "created" | "present");
    let stale = now.saturating_sub(rec.time) > STALE_STATUS_SECS;
    if good {
        return None;
    }
    if stale && rec.code == "unknown" {
        return Some("The index has not been checked for over two minutes.".to_string());
    }
    Some(fix::status_sentence(Some(&rec.code), &rec.detail))
}

/// First the launchd state from macapp; then the last outcome of the service.
fn service_problem() -> Option<String> {
    if let Some(problem) = APP.service_problem() {
        return Some(problem);
    }
    status_problem(fix::read_status_in(&fix::status_dir()).as_ref(), fix::unix_now())
}

/// Only one process owns the setup window; the lock is released when it exits.
fn acquire_window_lock() -> bool {
    let Ok(home) = std::env::var("HOME") else { return true };
    let dir = PathBuf::from(home).join("Library/Application Support").join(APP.name);
    if std::fs::create_dir_all(&dir).is_err() {
        return true;
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).write(true).open(dir.join("window.lock"))
    else {
        return true;
    };
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return false;
    }
    if let Ok(mut slot) = WINDOW_LOCK.lock() {
        *slot = Some(file);
    }
    true
}

/// Run the setup window once; a second start brings the first window to the front.
fn run_window(cfg: SetupConfig) {
    if !acquire_window_lock() {
        let _ = Command::new("/usr/bin/open").arg(APP.install_path).status();
        return;
    }
    setup::run(cfg);
}

/// A copy outside /Applications never registers a service: open the installed
/// app if there is one, otherwise tell the person to move this copy.
fn handle_wrong_place(bundle: &Path) {
    let installed = Path::new(APP.install_path);
    if installed.exists() {
        eprintln!("{}: opened installed app from {}", APP.name, installed.display());
        let _ = Command::new("/usr/bin/open").arg(installed).status();
    } else {
        let text = format!("Move {} to the Applications folder first.", APP.name);
        eprintln!("{}: {text} (this copy: {})", APP.name, bundle.display());
        show_message(&text);
    }
}

/// True while a freshly started service has yet to produce a settled outcome.
fn settled_outcome(rec: Option<&StatusRecord>, now: u64) -> bool {
    match rec {
        Some(r) if matches!(r.code.as_str(), "created" | "present") => true,
        None => false,
        Some(r) => !(matches!(r.code.as_str(), "unknown" | "busy")
            && now.saturating_sub(r.time) <= STALE_STATUS_SECS),
    }
}

/// True for problems that can clear by themselves while the service starts.
fn is_transient_problem(problem: &str) -> bool {
    problem.starts_with("Checking the index")
        || problem == "The database is busy; trying again."
}

/// What the window's switch shows for the background activity.
fn login_state(status: &str, plist_present: bool, off: Option<OffReason>) -> LoginState {
    if !plist_present {
        return LoginState::Unsupported;
    }
    match off {
        Some(OffReason::SystemSettings) => LoginState::RequiresApproval,
        Some(OffReason::OwnSwitch) => LoginState::Disabled,
        None if status == "enabled" => LoginState::Enabled,
        // Raw status without an off reason still never hides an approval.
        None if status == "requires approval" => LoginState::RequiresApproval,
        None => LoginState::Disabled,
    }
}

fn background_state() -> LoginState {
    login_state(APP.status(), bundle_has_plist(), APP.background_off())
}

/// What a login start should do: end when the background is running and the
/// index outcome is good or still settling; show the window when the
/// background is off, access is missing or the outcome is a real problem;
/// wait while the service is coming up.
fn login_start() -> LoginStart {
    if !permissions::probe_fulldisk() {
        return LoginStart::Show;
    }
    if APP.background_off().is_some() {
        return LoginStart::Show;
    }
    if !APP.service_state().running {
        return LoginStart::Wait;
    }
    let problem =
        status_problem(fix::read_status_in(&fix::status_dir()).as_ref(), fix::unix_now());
    match problem {
        None => LoginStart::Quit,
        Some(p) if is_transient_problem(&p) => LoginStart::Quit,
        Some(_) => LoginStart::Show,
    }
}

/// Wait for the updated service to prove a good outcome (or give up after 15 s).
fn wait_install_outcome(cfg: &SetupConfig) {
    let deadline = Instant::now() + Duration::from_secs(INSTALL_SETTLE_SECS);
    loop {
        let rec = fix::read_status_in(&fix::status_dir());
        if settled_outcome(rec.as_ref(), fix::unix_now())
            || !permissions::probe_fulldisk()
            || setup::needed(cfg)
        {
            return;
        }
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Postinstall opens the app with `installed`: bring both items into line and
/// show the window only when there is something to set up or a problem. An
/// intentional switch-off is not a problem: the window stays away.
fn handle_installed() {
    let cfg = setup_cfg(None, true, None);
    let missing_access = !permissions::probe_fulldisk();
    let needed = setup::needed(&cfg);
    if missing_access || needed {
        let spec = APP;
        std::thread::spawn(move || {
            spec.install_items();
        });
        run_window(cfg);
        return;
    }
    APP.install_items();
    wait_install_outcome(&cfg);
    let off = APP.background_off().is_some();
    if setup::needed(&cfg) || (!off && service_problem().is_some()) {
        run_window(cfg);
    }
}

/// A Finder start (or a login start): the service is made sure of on a worker
/// thread and the window decides, at login, whether it may end unseen.
fn handle_open() {
    let cfg = setup_cfg(None, false, Some(login_start));
    if !acquire_window_lock() {
        let _ = Command::new("/usr/bin/open").arg(APP.install_path).status();
        return;
    }
    // At login launchd starts the service itself; a repair here could still be
    // running when a good login start ends the process.
    if !setup::started_at_login() {
        let spec = APP;
        std::thread::spawn(move || {
            spec.ensure_running();
        });
    }
    setup::run(cfg);
}

fn bundle_has_plist() -> bool {
    let dir = APP
        .bundle_dir()
        .unwrap_or_else(|| PathBuf::from(APP.install_path));
    dir.join("Contents/Library/LaunchAgents").join(PLIST).is_file()
}

fn no_problem() -> Option<String> {
    None
}

fn fulldisk_problem() -> Option<String> {
    Some("Waiting for Full Disk Access.".to_string())
}

fn no_database_problem() -> Option<String> {
    Some("iCloud has no database here yet.".to_string())
}

fn error_problem() -> Option<String> {
    Some("Could not check the index: disk I/O error.".to_string())
}

fn setup_cfg(
    problem_override: Option<&'static str>,
    close_when_ready: bool,
    at_login: Option<fn() -> LoginStart>,
) -> SetupConfig {
    SetupConfig {
        name: APP.name,
        tagline: TAGLINE,
        bundle_id: APP.label,
        address: None,
        permissions: vec![Permission::FullDisk],
        background_status: background_state,
        set_background: |on| APP.set_background(on),
        open_at_login: || APP.open_at_login(),
        background_name: macapp::background_list_name,
        on_text: Some(ON_TEXT),
        off_text: Some(OFF_TEXT),
        on_grant: || {},
        on_finish: || {},
        service_check: |force| {
            APP.check_and_repair(force);
        },
        service_problem: match problem_override {
            Some("ok") => no_problem as fn() -> Option<String>,
            Some("access") => fulldisk_problem,
            Some("database") => no_database_problem,
            Some("error") => error_problem,
            _ => service_problem,
        },
        fulldisk_reason: Some("Needed once, to add the index to iCloud's database."),
        ready_text: Some("The background service keeps the index in place."),
        close_when_ready,
        at_login,
    }
}

fn check_update(stamp: &ExeStamp, exe: &Path) {
    if stamp.changed(exe) {
        APP.log("new version installed, restarting");
        std::process::exit(75);
    }
}

fn re_exec(args: &[String]) -> ! {
    let err = Command::new(std::env::current_exe().unwrap_or_default())
        .args(args)
        .exec();
    eprintln!("{NAME}: cannot re-execute: {err}");
    std::process::exit(1);
}

fn run_service(args: &[String]) {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("{NAME}: cannot find our own executable: {e}");
            std::process::exit(1);
        }
    };
    let stamp = ExeStamp::capture(&exe);
    let status_dir = fix::status_dir();
    let log_dir = fix::default_log_dir();

    APP.watch_bundle();
    let mut last_logged = fix::read_status_in(&status_dir).map(|r| (r.code, r.detail));
    if last_logged.is_none() {
        APP.log("service started");
    }

    loop {
        if let Some(stamp) = &stamp {
            check_update(stamp, &exe);
        }
        let outcome = fix::index_db(&fix::default_db(), &log_dir);
        fix::write_status_in(&status_dir, &outcome, fix::unix_now());
        let key = (outcome.code().to_string(), outcome.detail());
        if outcome.is_created() || last_logged.as_ref() != Some(&key) {
            APP.log(&outcome.to_string());
            last_logged = Some(key);
        }
        fix::trim_service_log(&log_dir);

        let wait = if outcome == fix::Outcome::NoAccess {
            Duration::from_secs(10)
        } else {
            Duration::from_secs(30)
        };
        std::thread::sleep(wait);
        if outcome == fix::Outcome::NoAccess && re_exec_allowed(&exe) {
            if let Some(stamp) = &stamp {
                check_update(stamp, &exe);
            }
            re_exec(args);
        }
    }
}

/// Layout proof. AppKit needs the main thread, so this is a subcommand and not
/// a cargo test: on macOS 27 sizing a button on a test thread waits forever.
fn assert_inside(view: &objc2_app_kit::NSView, parent: &objc2_foundation::NSRect, depth: usize) {
    let f = view.alignmentRectForFrame(view.frame());
    assert!(
        f.origin.x >= parent.origin.x - 1.0
            && f.origin.y >= parent.origin.y - 1.0
            && f.origin.x + f.size.width <= parent.origin.x + parent.size.width + 1.0
            && f.origin.y + f.size.height <= parent.origin.y + parent.size.height + 1.0,
        "frame {:?} outside {:?} at depth {}",
        f,
        parent,
        depth
    );
    let inside = view.bounds();
    let subs = view.subviews();
    for i in 0..subs.len() {
        assert_inside(&subs.objectAtIndex(i), &inside, depth + 1);
    }
}

fn layout_check(cfg: &SetupConfig) {
    use objc2::Message;
    use objc2_app_kit::{NSStackView, NSUserInterfaceLayoutOrientation, NSView};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    let bounds = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(setup::WIDTH, setup::HEIGHT));
    for card in 0..=cfg.permissions.len() {
        for dark in [false, true] {
            let v = setup::content_view(cfg, dark, card);
            assert_eq!(v.frame(), bounds, "root frame for card {}", card);
            assert_inside(&v, &bounds, 0);
        }
    }
    let final_card = cfg.permissions.len();
    for dark in [false, true] {
        for (calm, auto_close) in [(true, false), (false, false), (false, true)] {
            let v = setup::content_view_state(cfg, dark, final_card, calm, auto_close);
            assert_eq!(v.frame(), bounds, "final card frame");
            assert_inside(&v, &bounds, 0);
        }
    }
    fn main_stack(view: &NSView) -> Option<objc2::rc::Retained<NSStackView>> {
        let subs = view.subviews();
        for i in 0..subs.len() {
            let sub = subs.objectAtIndex(i);
            if let Some(stack) = sub.downcast_ref::<NSStackView>() {
                if stack.arrangedSubviews().len() >= 2
                    && stack.orientation() == NSUserInterfaceLayoutOrientation::Vertical
                {
                    return Some(stack.retain());
                }
            }
            if let Some(found) = main_stack(&sub) {
                return Some(found);
            }
        }
        None
    }
    for card in 0..=cfg.permissions.len() {
        let v = setup::content_view(cfg, false, card);
        let stack = main_stack(&v).expect("a stack with the steps");
        let arranged = stack.arrangedSubviews();
        for i in 0..arranged.len() {
            let a = arranged.objectAtIndex(i);
            if a.isHidden() {
                continue;
            }
            let fa = a.frame();
            assert!(fa.size.height > 0.0, "zero height arranged view at {}", i);
            for j in (i + 1)..arranged.len() {
                let b = arranged.objectAtIndex(j);
                if b.isHidden() {
                    continue;
                }
                let fb = b.frame();
                let overlap_y = (fa.origin.y < fb.origin.y + fb.size.height - 0.5)
                    && (fb.origin.y < fa.origin.y + fa.size.height - 0.5);
                assert!(!overlap_y, "overlap between {} and {} on card {}", i, j, card);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.as_slice(), [a, b] if a == "probe" && b == "fulldisk")
        || matches!(args.as_slice(), [a, b, c] if a == "app" && b == "probe" && c == "fulldisk")
    {
        println!("{}", if permissions::probe_fulldisk() { 1 } else { 0 });
        return;
    }
    if args.first().map(String::as_str) == Some("layout-check") {
        layout_check(&setup_cfg(None, false, None));
        println!("layout OK");
        return;
    }
    if args.first().map(String::as_str) == Some("render") {
        let dark = match args.get(2).map(String::as_str) {
            Some("light") => false,
            Some("dark") => true,
            _ => {
                eprintln!("usage: {NAME} render <path> <light|dark> <card> [ok|access|database|error] [finishing|problem|ready|autoclose]");
                std::process::exit(2);
            }
        };
        let card: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
            eprintln!("invalid card index");
            std::process::exit(2);
        });
        let problem: Option<&'static str> = match args.get(4).map(String::as_str) {
            Some("ok") => Some("ok"),
            Some("access") => Some("access"),
            Some("database") => Some("database"),
            Some("error") => Some("error"),
            None => None,
            _ => {
                eprintln!("usage: {NAME} render <path> <light|dark> <card> [ok|access|database|error] [finishing|problem|ready|autoclose]");
                std::process::exit(2);
            }
        };
        let state = args.get(5).map(String::as_str).unwrap_or("ready");
        if !matches!(state, "finishing" | "problem" | "ready" | "autoclose") {
            eprintln!("usage: {NAME} render <path> <light|dark> <card> [ok|access|database|error] [finishing|problem|ready|autoclose] [on|off|system|busy-on|busy-off|no-login]");
            std::process::exit(2);
        }
        // Pictures need states that the live system does not have right now.
        let mode = args.get(6).map(String::as_str).unwrap_or("on");
        let mut cfg = setup_cfg(problem, false, None);
        cfg.background_status = match mode {
            "off" | "busy-on" => || LoginState::Disabled,
            "system" => || LoginState::RequiresApproval,
            _ => || LoginState::Enabled,
        };
        // Off means the app leaves Open at Login too, so the picture shows it.
        cfg.open_at_login = if matches!(mode, "off" | "no-login") {
            || false
        } else {
            || true
        };
        let busy = match mode {
            "busy-on" => Some(true),
            "busy-off" => Some(false),
            _ => None,
        };
        println!(
            "{:?}",
            setup::render_png_full(
                &cfg,
                &args[1],
                dark,
                card,
                state == "finishing",
                state == "autoclose",
                busy
            )
        );
        return;
    }
    if let Some(bundle) = APP.bundle_dir() {
        if !macapp::in_correct_place(&bundle, Path::new(APP.install_path)) {
            handle_wrong_place(&bundle);
            return;
        }
    }
    if args.iter().any(|a| a == "installed") {
        handle_installed();
        return;
    }
    let finder_launch = args.is_empty() || args.iter().all(|a| a.starts_with("-psn_"));
    if finder_launch && APP.bundle_dir().is_some() {
        handle_open();
        return;
    }
    if APP.handle(&args) {
        return;
    }
    match args.first().map(String::as_str) {
        Some("index") => {
            fix::index();
        }
        Some("check") => {
            print!("{}", fix::check());
        }
        Some("service") => {
            run_service(&args);
        }
        _ => {
            eprintln!("usage: {NAME} index | check | service | probe fulldisk | app register | unregister | status | installed");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_exe_is_inside_the_installed_bundle() {
        let exe = installed_exe();
        assert_eq!(exe.parent().unwrap(), Path::new(APP.install_path).join("Contents/MacOS"));
        assert_eq!(exe.file_name().unwrap(), NAME);
    }

    #[test]
    fn re_execute_only_while_installed_and_present() {
        let installed = installed_exe();
        let trashed = Path::new("/Users/me/.Trash/iCloud Base Index Fix.app/Contents/MacOS/iCloud Base Index Fix");
        let other = Path::new("/Applications/Other.app/Contents/MacOS/Other");
        assert!(may_re_exec(&installed, &installed, true));
        assert!(!may_re_exec(&installed, &installed, false));
        assert!(!may_re_exec(&trashed, &installed, true));
        assert!(!may_re_exec(&other, &installed, true));
        assert!(!may_re_exec(&installed, &trashed, true));
    }

    #[test]
    fn install_waits_only_for_a_missing_or_transient_outcome() {
        let now = 10_000;
        assert!(!settled_outcome(None, now));
        let busy = StatusRecord { time: now, code: "busy".into(), detail: String::new() };
        assert!(!settled_outcome(Some(&busy), now));
        let unknown = StatusRecord { time: now, code: "unknown".into(), detail: String::new() };
        assert!(!settled_outcome(Some(&unknown), now));
        let old_unknown = StatusRecord { time: now - 600, code: "unknown".into(), detail: String::new() };
        assert!(settled_outcome(Some(&old_unknown), now));
        let good = StatusRecord { time: now, code: "present".into(), detail: String::new() };
        assert!(settled_outcome(Some(&good), now));
        let no_access = StatusRecord { time: now, code: "no_access".into(), detail: String::new() };
        assert!(settled_outcome(Some(&no_access), now));
    }

    #[test]
    fn switch_state_follows_both_items_and_never_hides_an_approval() {
        assert_eq!(login_state("not found", false, None), LoginState::Unsupported);
        assert_eq!(login_state("enabled", true, None), LoginState::Enabled);
        assert_eq!(login_state("not found", true, None), LoginState::Disabled);
        assert_eq!(
            login_state("requires approval", true, None),
            LoginState::RequiresApproval
        );
        assert_eq!(
            login_state("not registered", true, Some(OffReason::OwnSwitch)),
            LoginState::Disabled
        );
        assert_eq!(
            login_state("not registered", true, Some(OffReason::SystemSettings)),
            LoginState::RequiresApproval
        );
        // The switch reports the service, not Open at Login.
        assert_eq!(login_state("enabled", true, None), LoginState::Enabled);
    }

    #[test]
    fn status_problem_is_none_only_when_index_is_in_place() {
        let now = 10_000;
        let fresh = StatusRecord { time: now, code: "present".into(), detail: "42".into() };
        let old_good = StatusRecord { time: now - 600, code: "created".into(), detail: "42".into() };
        assert_eq!(status_problem(Some(&fresh), now), None);
        assert_eq!(status_problem(Some(&old_good), now), None);

        let no_access = StatusRecord { time: now, code: "no_access".into(), detail: String::new() };
        assert_eq!(status_problem(Some(&no_access), now), Some("Waiting for Full Disk Access.".into()));
        let old_no_access = StatusRecord { time: now - 600, code: "no_access".into(), detail: String::new() };
        assert_eq!(status_problem(Some(&old_no_access), now), Some("Waiting for Full Disk Access.".into()));
        let no_db = StatusRecord { time: now, code: "no_database".into(), detail: String::new() };
        assert_eq!(status_problem(Some(&no_db), now), Some("iCloud has no database here yet.".into()));
        let err = StatusRecord { time: now, code: "error".into(), detail: "disk full".into() };
        assert_eq!(status_problem(Some(&err), now), Some("Could not check the index: disk full.".into()));
        let old_unknown = StatusRecord { time: now - 600, code: "unknown".into(), detail: String::new() };
        assert_eq!(
            status_problem(Some(&old_unknown), now),
            Some("The index has not been checked for over two minutes.".into())
        );
        let fresh_unknown = StatusRecord { time: now, code: "unknown".into(), detail: String::new() };
        assert_eq!(status_problem(Some(&fresh_unknown), now), Some("Checking the index.".into()));
        assert_eq!(status_problem(None, now), Some("Checking the index; no outcome yet.".into()));
    }
}
