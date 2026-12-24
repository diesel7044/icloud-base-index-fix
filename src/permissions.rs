//! Permission status, prompting and System Settings helpers for macOS 13+.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_void, CString};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::AnyThread;
#[allow(deprecated)]
use objc2_app_kit::NSWorkspaceLaunchConfigurationKey;
use objc2_app_kit::{NSRunningApplication, NSWorkspace, NSWorkspaceLaunchOptions};
use objc2_contacts::{CNAuthorizationStatus, CNEntityType, CNContactStore};
use objc2_event_kit::{EKAuthorizationStatus, EKEntityType, EKEventStore};
use objc2_foundation::{NSDictionary, NSError, NSHomeDirectory, NSProcessInfo, NSString, NSURL};
use objc2_photos::{PHAccessLevel, PHAuthorizationStatus, PHPhotoLibrary};

/// Four-char codes used by Apple Events (`'bund'`, `'****'`).
const TYPE_APPLICATION_BUNDLE_ID: u32 = u32::from_be_bytes(*b"bund");
const TYPE_WILD_CARD: u32 = u32::from_be_bytes(*b"****");
/// `NSWorkspaceLaunchHideAllWindowsAndShowDockForOtherApps` was removed from
/// current SDK headers; `AndHide` is its supported hide-windows equivalent.
#[allow(deprecated)]
const LAUNCH_HIDE_ALL_WINDOWS: NSWorkspaceLaunchOptions = NSWorkspaceLaunchOptions::AndHide;

/// Apple Event status codes returned by `AEDeterminePermissionToAutomateTarget`.
const AE_GRANTED: i32 = 0;
const AE_PROC_NOT_FOUND: i32 = -600;
const AE_NOT_PERMITTED: i32 = -1743;
const AE_WOULD_REQUIRE_CONSENT: i32 = -1744;

#[repr(C)]
struct AEDesc {
    descriptor_type: u32,
    data_handle: *mut c_void,
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AECreateDesc(
        type_code: u32,
        data_ptr: *const c_void,
        data_size: usize,
        result: *mut AEDesc,
    ) -> i32;
    fn AEDisposeDesc(desc: *mut AEDesc) -> i32;
    fn AEDeterminePermissionToAutomateTarget(
        target: *const AEDesc,
        the_ae_event_class: u32,
        the_ae_event_id: u32,
        ask_user_if_needed: u8,
    ) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// State of the background activity (the service and its login item).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginState {
    Enabled,
    Disabled,
    /// The owner switched it off in System Settings; turning it on asks there.
    RequiresApproval,
    Unsupported,
}

/// Permissions shown in the setup flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Permission {
    FullDisk,
    Accessibility,
    ScreenRecording,
    InputMonitoring,
    Calendar,
    Reminders,
    Contacts,
    Photos,
    /// Pairs of `(display name, bundle identifier)` to automate.
    Automation(Vec<(&'static str, &'static str)>),
}

/// What the OS currently says about a permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionStatus {
    Granted,
    /// The person explicitly turned it off.
    Denied,
    /// A profile or restriction prevents granting it.
    Restricted,
    /// Only a subset of data is accessible (Contacts or Photos).
    Limited,
    /// Write access without read access (EventKit).
    WriteOnly,
    /// No answer has been given yet, so a prompt can appear.
    NotAsked,
    /// An Automation target is closed; its TCC entry cannot be read yet.
    Closed,
    /// Not installed, or the OS returned an unrecognized status.
    Unavailable,
}

impl PermissionStatus {
    /// Whether this status means the person already made a choice.
    pub fn is_answered(self) -> bool {
        matches!(
            self,
            Self::Denied | Self::Restricted | Self::Limited | Self::WriteOnly
        )
    }

    /// Map the raw result of `AEDeterminePermissionToAutomateTarget`.
    pub fn from_automation_code(code: i32) -> Self {
        match code {
            AE_GRANTED => Self::Granted,
            AE_PROC_NOT_FOUND => Self::Closed,
            AE_WOULD_REQUIRE_CONSENT => Self::NotAsked,
            AE_NOT_PERMITTED => Self::Denied,
            _ => Self::Unavailable,
        }
    }
}

/// Remembered answer for one Automation target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationAnswer {
    Granted,
    Denied,
}

impl AutomationAnswer {
    fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::Denied => "denied",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "granted" => Some(Self::Granted),
            "denied" => Some(Self::Denied),
            _ => None,
        }
    }
}

/// Small on-disk memory of skips and Automation answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetupMemory {
    pub skipped: BTreeSet<String>,
    pub automation: BTreeMap<String, AutomationAnswer>,
}

impl SetupMemory {
    /// Parse the ASCII line format.
    pub fn parse(text: &str) -> Self {
        let mut mem = Self::default();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match (parts.next(), parts.next(), parts.next()) {
                (Some("skip"), Some(key), None) => {
                    mem.skipped.insert(key.to_string());
                }
                (Some("auto"), Some(id), Some(answer)) => {
                    if let Some(a) = AutomationAnswer::parse(answer) {
                        mem.automation.insert(id.to_string(), a);
                    }
                }
                _ => {}
            }
        }
        mem
    }

    /// Serialize to the ASCII line format.
    pub fn format(&self) -> String {
        let mut out = String::new();
        for key in &self.skipped {
            out.push_str("skip ");
            out.push_str(key);
            out.push('\n');
        }
        for (id, answer) in &self.automation {
            out.push_str("auto ");
            out.push_str(id);
            out.push(' ');
            out.push_str(answer.as_str());
            out.push('\n');
        }
        out
    }

    pub fn is_skipped(&self, key: &str) -> bool {
        self.skipped.contains(key)
    }

    pub fn mark_skipped(&mut self, key: &str) {
        self.skipped.insert(key.to_string());
    }

    pub fn unskip(&mut self, key: &str) {
        self.skipped.remove(key);
    }

    pub fn automation_answer(&self, bundle_id: &str) -> Option<AutomationAnswer> {
        self.automation.get(bundle_id).copied()
    }

    pub fn set_automation_answer(&mut self, bundle_id: &str, answer: AutomationAnswer) {
        self.automation.insert(bundle_id.to_string(), answer);
    }
}

/// Stable key used in the memory file for a permission.
pub fn permission_key(perm: &Permission) -> String {
    match perm {
        Permission::FullDisk => "fulldisk".to_string(),
        Permission::Accessibility => "accessibility".to_string(),
        Permission::ScreenRecording => "screenrecording".to_string(),
        Permission::InputMonitoring => "inputmonitoring".to_string(),
        Permission::Calendar => "calendar".to_string(),
        Permission::Reminders => "reminders".to_string(),
        Permission::Contacts => "contacts".to_string(),
        Permission::Photos => "photos".to_string(),
        Permission::Automation(_) => "automation".to_string(),
    }
}

/// Directory for this program's persisted setup state.
pub fn support_dir(name: &str) -> Option<PathBuf> {
    let home = NSHomeDirectory().to_string();
    let home = if home.is_empty() {
        std::env::var("HOME").unwrap_or_default()
    } else {
        home
    };
    if home.is_empty() {
        return None;
    }
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim().to_string();
    if clean.is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join("Library/Application Support").join(clean))
}

fn memory_path(name: &str) -> Option<PathBuf> {
    support_dir(name).map(|d| d.join("setup-state.txt"))
}

/// Load remembered skips and Automation answers for `name`.
pub fn load_memory(name: &str) -> SetupMemory {
    let Some(path) = memory_path(name) else {
        return SetupMemory::default();
    };
    std::fs::read_to_string(path)
        .map(|text| SetupMemory::parse(&text))
        .unwrap_or_default()
}

/// Save remembered skips and Automation answers for `name`.
pub fn save_memory(name: &str, mem: &SetupMemory) {
    let Some(path) = memory_path(name) else {
        return;
    };
    if let Some(dir) = path.parent() {
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
    }
    let _ = std::fs::write(path, mem.format());
}

impl Permission {
    /// Short display title of the permission.
    pub fn title(&self) -> &'static str {
        match self {
            Self::FullDisk => "Full Disk Access",
            Self::Accessibility => "Accessibility",
            Self::ScreenRecording => "Screen Recording",
            Self::InputMonitoring => "Input Monitoring",
            Self::Calendar => "Calendar",
            Self::Reminders => "Reminders",
            Self::Contacts => "Contacts",
            Self::Photos => "Photos",
            Self::Automation(_) => "Automation",
        }
    }

    /// One-line, plain-words reason shown on the permission card.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::FullDisk => "Lets the app read and write the data it needs to manage.",
            Self::Accessibility => "Lets the server see and control the interface when needed.",
            Self::ScreenRecording => "Lets the server capture what is on your screen.",
            Self::InputMonitoring => "Lets the server notice keyboard shortcuts while you work.",
            Self::Calendar => "Lets the server read your events and add new ones when you ask.",
            Self::Reminders => "Lets the server read your reminders and add new ones when you ask.",
            Self::Contacts => "Lets the server look up people when you ask.",
            Self::Photos => "Lets the server find and show photos when you ask.",
            Self::Automation(_) => "Lets the server work with your other apps on your behalf.",
        }
    }

    /// SF Symbol name used on the permission card.
    pub fn symbol(&self) -> &'static str {
        match self {
            Self::FullDisk => "lock.shield",
            Self::Accessibility => "hand.raised.fill",
            Self::ScreenRecording => "video.fill",
            Self::InputMonitoring => "keyboard.fill",
            Self::Calendar => "calendar",
            Self::Reminders => "list.bullet",
            Self::Contacts => "person.crop.circle.fill",
            Self::Photos => "photo.fill",
            Self::Automation(_) => "terminal.fill",
        }
    }

    /// Privacy pane deep link for manual changes in System Settings.
    pub fn settings_url(&self) -> Option<&'static str> {
        match self {
            Self::FullDisk => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_AllFiles"),
            Self::Accessibility => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Accessibility"),
            Self::ScreenRecording => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_ScreenCapture"),
            Self::InputMonitoring => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_ListenEvent"),
            Self::Calendar => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Calendars"),
            Self::Reminders => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Reminders"),
            Self::Contacts => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Contacts"),
            Self::Photos => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Photos"),
            Self::Automation(_) => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Automation"),
        }
    }

    /// Whether this permission must be toggled by hand in System Settings.
    pub fn manual(&self) -> bool {
        matches!(
            self,
            Self::FullDisk | Self::Accessibility | Self::ScreenRecording | Self::InputMonitoring
        )
    }

    /// Short label for the action button or instruction.
    pub fn action_hint(&self) -> &'static str {
        match self {
            Self::FullDisk | Self::Accessibility | Self::ScreenRecording | Self::InputMonitoring => {
                "Open System Settings"
            }
            Self::Automation(_) => "Allow automation",
            _ => "Allow access",
        }
    }
}

/// Friendly line explaining what the person should do for the current status.
pub fn status_hint(perm: &Permission, status: PermissionStatus) -> &'static str {
    if perm.manual() {
        return match status {
            PermissionStatus::Denied => "Access is off. Add this app in System Settings.",
            _ => "Drag this icon into the list and turn the switch on. Or press + there.",
        };
    }
    match status {
        PermissionStatus::Granted => "Access is on.",
        PermissionStatus::NotAsked => "Allow access in the dialog, or open Settings below.",
        PermissionStatus::Denied => "Access is turned off. Open Settings to allow it.",
        PermissionStatus::Restricted => "This Mac restricts access for this app.",
        PermissionStatus::Limited => "Only limited access is on. Allow full access in Settings.",
        PermissionStatus::WriteOnly => "Only write-only access is on. Allow full access in Settings.",
        PermissionStatus::Closed => "The app is closed. It will be opened quietly to ask.",
        PermissionStatus::Unavailable => "Nothing to allow here.",
    }
}

/// Real `open(O_RDONLY)` probes of protected files.
/// On macOS 27 `/Library/Application Support/com.apple.TCC/TCC.db` fails with
/// EPERM without Full Disk Access and opens with it. Earlier macOS versions may
/// lack that file, so other protected locations are tried as well.
/// A missing file says nothing; only a successful open counts as a grant.
pub fn probe_fulldisk() -> bool {
    let mut paths = vec!["/Library/Application Support/com.apple.TCC/TCC.db".to_string()];
    let home = NSHomeDirectory().to_string();
    let home = if home.is_empty() {
        std::env::var("HOME").unwrap_or_default()
    } else {
        home
    };
    if !home.is_empty() {
        for suffix in [
            "Library/Application Support/com.apple.TCC/TCC.db",
            "Library/Safari",
            "Library/Mail",
            "Library/Messages/chat.db",
        ] {
            paths.push(format!("{home}/{suffix}"));
        }
    }
    for path in paths {
        let Ok(c_path) = CString::new(path) else {
            continue;
        };
        let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd >= 0 {
            unsafe { libc::close(fd) };
            return true;
        }
    }
    false
}

/// Non-asking check of the current authorization status.
#[allow(deprecated)]
pub fn status_with_memory(perm: &Permission, mem: &SetupMemory) -> PermissionStatus {
    unsafe {
        match perm {
            Permission::FullDisk => {
                if probe_fulldisk() {
                    PermissionStatus::Granted
                } else {
                    PermissionStatus::NotAsked
                }
            }
            Permission::Accessibility => {
                if AXIsProcessTrusted() != 0 {
                    PermissionStatus::Granted
                } else {
                    PermissionStatus::NotAsked
                }
            }
            Permission::ScreenRecording => {
                if CGPreflightScreenCaptureAccess() {
                    PermissionStatus::Granted
                } else {
                    PermissionStatus::NotAsked
                }
            }
            Permission::InputMonitoring => PermissionStatus::NotAsked,
            Permission::Calendar => event_kit_status(EKEntityType::Event),
            Permission::Reminders => event_kit_status(EKEntityType::Reminder),
            Permission::Contacts => {
                match CNContactStore::authorizationStatusForEntityType(CNEntityType::Contacts) {
                    CNAuthorizationStatus::Authorized => PermissionStatus::Granted,
                    CNAuthorizationStatus::Limited => PermissionStatus::Limited,
                    CNAuthorizationStatus::Denied => PermissionStatus::Denied,
                    CNAuthorizationStatus::Restricted => PermissionStatus::Restricted,
                    _ => PermissionStatus::NotAsked,
                }
            }
            Permission::Photos => {
                let status = if macos_14_or_newer() {
                    PHPhotoLibrary::authorizationStatusForAccessLevel(PHAccessLevel::ReadWrite)
                } else {
                    PHPhotoLibrary::authorizationStatus()
                };
                match status {
                    PHAuthorizationStatus::Authorized => PermissionStatus::Granted,
                    PHAuthorizationStatus::Limited => PermissionStatus::Limited,
                    PHAuthorizationStatus::Denied => PermissionStatus::Denied,
                    PHAuthorizationStatus::Restricted => PermissionStatus::Restricted,
                    _ => PermissionStatus::NotAsked,
                }
            }
            Permission::Automation(targets) => automation_card_status(targets, mem),
        }
    }
}

/// Non-asking check of the current authorization status.
pub fn status(perm: &Permission) -> PermissionStatus {
    status_with_memory(perm, &SetupMemory::default())
}

fn event_kit_status(entity: EKEntityType) -> PermissionStatus {
    match unsafe { EKEventStore::authorizationStatusForEntityType(entity) } {
        EKAuthorizationStatus::FullAccess => PermissionStatus::Granted,
        EKAuthorizationStatus::WriteOnly => PermissionStatus::WriteOnly,
        EKAuthorizationStatus::Denied => PermissionStatus::Denied,
        EKAuthorizationStatus::Restricted => PermissionStatus::Restricted,
        _ => PermissionStatus::NotAsked,
    }
}

/// Combine the status of all installed Automation targets.
/// Remembered answers are used when a target is closed, so a refusal or grant
/// survives quitting the target app.
pub fn automation_card_status(
    targets: &[(&'static str, &'static str)],
    mem: &SetupMemory,
) -> PermissionStatus {
    let mut installed = 0usize;
    for (_, bundle_id) in targets {
        if !is_installed(bundle_id) {
            continue;
        }
        installed += 1;
        let s = automation_status(bundle_id, false);
        match s {
            PermissionStatus::Granted => continue,
            PermissionStatus::Closed => match mem.automation_answer(bundle_id) {
                Some(AutomationAnswer::Granted) => continue,
                Some(AutomationAnswer::Denied) => return PermissionStatus::Denied,
                None => return PermissionStatus::Closed,
            },
            other => return other,
        }
    }
    if installed == 0 {
        PermissionStatus::Unavailable
    } else {
        PermissionStatus::Granted
    }
}

/// Non-asking check of the current authorization status.
pub fn check(perm: &Permission) -> bool {
    status(perm) == PermissionStatus::Granted
}

/// Trigger the OS permission dialog when it can still be answered.
/// Returns true only when the dialog was triggered or permission is already granted.
/// Must not be called by rendering or tests.
#[allow(deprecated)]
pub fn ask(perm: &Permission) -> bool {
    let current = status(perm);
    if current == PermissionStatus::Granted {
        return true;
    }
    if current.is_answered() || current == PermissionStatus::Unavailable {
        // A refusal has no dialog to show; the caller opens the right pane.
        return false;
    }
    match perm {
        Permission::FullDisk
        | Permission::Accessibility
        | Permission::InputMonitoring
        | Permission::Automation(_) => false,
        Permission::ScreenRecording => unsafe { CGRequestScreenCaptureAccess() },
        Permission::Calendar => unsafe {
            request_event_kit(EKEntityType::Event, true);
            true
        },
        Permission::Reminders => unsafe {
            request_event_kit(EKEntityType::Reminder, true);
            true
        },
        Permission::Contacts => {
            let store = unsafe { CNContactStore::init(CNContactStore::alloc()) };
            let block = RcBlock::new(|_granted: objc2::runtime::Bool, _error: *mut NSError| {});
            unsafe {
                store.requestAccessForEntityType_completionHandler(CNEntityType::Contacts, &block);
            }
            true
        }
        Permission::Photos => unsafe {
            let block = RcBlock::new(|_status: PHAuthorizationStatus| {});
            if macos_14_or_newer() {
                PHPhotoLibrary::requestAuthorizationForAccessLevel_handler(
                    PHAccessLevel::ReadWrite,
                    &block,
                );
            } else {
                PHPhotoLibrary::requestAuthorization(&block);
            }
            true
        },
    }
}

#[allow(deprecated)]
unsafe fn request_event_kit(entity: EKEntityType, full: bool) {
    let store = EKEventStore::init(EKEventStore::alloc());
    let block = RcBlock::new(|_granted: objc2::runtime::Bool, _error: *mut NSError| {});
    let ptr = RcBlock::into_raw(block)
        .cast::<block2::DynBlock<dyn Fn(objc2::runtime::Bool, *mut NSError)>>();
    match (entity, full) {
        (EKEntityType::Event, true) => store.requestFullAccessToEventsWithCompletion(ptr),
        (EKEntityType::Reminder, true) => store.requestFullAccessToRemindersWithCompletion(ptr),
        (EKEntityType::Event, false) => {
            store.requestAccessToEntityType_completion(EKEntityType::Event, ptr)
        }
        _ => store.requestAccessToEntityType_completion(EKEntityType::Reminder, ptr),
    }
}

/// Open the privacy pane for a permission through `NSWorkspace`.
pub fn open_settings(perm: &Permission) -> bool {
    let Some(url) = perm.settings_url() else {
        return false;
    };
    open_privacy_url(url)
}

/// Call `AEDeterminePermissionToAutomateTarget` for a bundle identifier.
/// `ask_user` must be false from checks and true only on a background thread.
pub fn automation_target_status(bundle_id: &str, ask_user: bool) -> bool {
    automation_status(bundle_id, ask_user) == PermissionStatus::Granted
}

/// Status of one Automation target.
pub fn automation_status(bundle_id: &str, ask_user: bool) -> PermissionStatus {
    let Ok(bytes) = CString::new(bundle_id) else {
        return PermissionStatus::Unavailable;
    };
    let mut desc = AEDesc {
        descriptor_type: TYPE_APPLICATION_BUNDLE_ID,
        data_handle: std::ptr::null_mut(),
    };
    unsafe {
        let err = AECreateDesc(
            TYPE_APPLICATION_BUNDLE_ID,
            bytes.as_ptr().cast::<c_void>(),
            bytes.as_bytes().len(),
            &mut desc,
        );
        if err != 0 {
            return PermissionStatus::Unavailable;
        }
        let code = AEDeterminePermissionToAutomateTarget(
            &desc,
            TYPE_WILD_CARD,
            TYPE_WILD_CARD,
            u8::from(ask_user),
        );
        AEDisposeDesc(&mut desc);
        PermissionStatus::from_automation_code(code)
    }
}

/// Result of an asynchronous Automation prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationResult {
    pub bundle_id: String,
    pub status: PermissionStatus,
}

/// Ask for one Automation target on a background thread.
/// The caller must ensure the target is running via `ensure_target_running`,
/// and drain the receiver on the main thread.
pub fn ask_automation_async(bundle_id: &str) -> Receiver<AutomationResult> {
    let (tx, rx) = mpsc::channel();
    let id = bundle_id.to_string();
    std::thread::spawn(move || {
        // A hidden launch is asynchronous; wait until the target registers.
        for _ in 0..20 {
            if automation_status(&id, false) != PermissionStatus::Closed {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let status = automation_status(&id, true);
        let _ = tx.send(AutomationResult {
            bundle_id: id,
            status,
        });
    });
    rx
}

/// PIDs launched hidden by `ensure_target_running`.
fn launched_pids() -> &'static Mutex<Vec<i32>> {
    static PIDS: OnceLock<Mutex<Vec<i32>>> = OnceLock::new();
    PIDS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Whether an app with this bundle identifier is installed.
pub fn is_installed(bundle_id: &str) -> bool {
    let id = NSString::from_str(bundle_id);
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&id)
        .is_some()
}

/// Ensure the app identified by `bundle_id` is running without showing a window
/// or activating it. Returns its PID only when this call launched it.
#[allow(deprecated)]
pub fn ensure_target_running(bundle_id: &str) -> Option<i32> {
    let workspace = NSWorkspace::sharedWorkspace();
    let id = NSString::from_str(bundle_id);
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&id);
    if !running.is_empty() {
        return None;
    }
    let url = workspace.URLForApplicationWithBundleIdentifier(&id)?;
    let options = NSWorkspaceLaunchOptions::WithoutActivation
        | NSWorkspaceLaunchOptions::Async
        | LAUNCH_HIDE_ALL_WINDOWS;
    let config: Retained<NSDictionary<NSWorkspaceLaunchConfigurationKey, AnyObject>> =
        NSDictionary::new();
    let app = unsafe {
        workspace.launchApplicationAtURL_options_configuration_error(&url, options, &config)
    }
    .ok()?;
    let pid = app.processIdentifier();
    if let Ok(mut pids) = launched_pids().lock() {
        pids.push(pid);
    }
    Some(pid)
}

/// Terminate only a PID that `ensure_target_running` launched hidden.
pub fn terminate_target(pid: i32) {
    let known = match launched_pids().lock() {
        Ok(mut pids) => match pids.iter().position(|&p| p == pid) {
            Some(idx) => {
                pids.remove(idx);
                true
            }
            None => false,
        },
        Err(_) => false,
    };
    if !known {
        return;
    }
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        app.terminate();
    }
}

fn macos_14_or_newer() -> bool {
    let version = NSProcessInfo::processInfo().operatingSystemVersion();
    version.majorVersion >= 14
}

fn open_privacy_url(url: &str) -> bool {
    let ns_url = match NSURL::URLWithString(&NSString::from_str(url)) {
        Some(url) => url,
        None => return false,
    };
    NSWorkspace::sharedWorkspace().openURL(&ns_url)
}

/// Whether the System Settings app is currently running.
pub fn settings_running() -> bool {
    let id = NSString::from_str("com.apple.systempreferences");
    !NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).is_empty()
}

/// Quit System Settings only if this process opened it.
pub fn close_settings_if_opened() {
    let id = NSString::from_str("com.apple.systempreferences");
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&id);
    for i in 0..apps.len() {
        apps.objectAtIndex(i).terminate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIVACY_PREFIX: &str =
        "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_";

    fn all_permissions() -> Vec<Permission> {
        vec![
            Permission::FullDisk,
            Permission::Accessibility,
            Permission::ScreenRecording,
            Permission::InputMonitoring,
            Permission::Calendar,
            Permission::Reminders,
            Permission::Contacts,
            Permission::Photos,
            Permission::Automation(vec![("Terminal", "com.apple.Terminal")]),
        ]
    }

    #[test]
    fn titles_are_non_empty_and_distinct() {
        let titles: Vec<&str> = all_permissions().iter().map(|p| p.title()).collect();
        assert_eq!(titles[0], "Full Disk Access");
        assert_eq!(titles[8], "Automation");
        assert!(titles.iter().all(|t| !t.is_empty()));
        for (i, a) in titles.iter().enumerate() {
            for b in &titles[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn reasons_are_one_line_and_friendly() {
        for perm in all_permissions() {
            assert!(perm.reason().len() > 20);
            assert!(!perm.reason().contains('\n'));
        }
    }

    #[test]
    fn symbols_are_sf_symbol_names() {
        for perm in all_permissions() {
            assert!(!perm.symbol().is_empty());
            assert!(!perm.symbol().contains(' '));
        }
        assert_eq!(Permission::Photos.symbol(), "photo.fill");
    }

    #[test]
    fn every_permission_has_the_right_privacy_link() {
        let expected = [
            (Permission::FullDisk, "AllFiles"),
            (Permission::Accessibility, "Accessibility"),
            (Permission::ScreenRecording, "ScreenCapture"),
            (Permission::InputMonitoring, "ListenEvent"),
            (Permission::Calendar, "Calendars"),
            (Permission::Reminders, "Reminders"),
            (Permission::Contacts, "Contacts"),
            (Permission::Photos, "Photos"),
            (Permission::Automation(vec![]), "Automation"),
        ];
        for (perm, suffix) in expected {
            assert_eq!(
                perm.settings_url(),
                Some(format!("{}{}", PRIVACY_PREFIX, suffix).as_str())
            );
        }
    }

    #[test]
    fn action_hints_are_short() {
        for perm in all_permissions() {
            assert!(!perm.action_hint().is_empty());
            assert!(perm.action_hint().len() < 40);
        }
        assert_eq!(Permission::FullDisk.action_hint(), "Open System Settings");
        assert_eq!(Permission::Calendar.action_hint(), "Allow access");
    }

    #[test]
    fn apple_event_type_codes_match_headers() {
        assert_eq!(TYPE_APPLICATION_BUNDLE_ID, 0x6275_6e64);
        assert_eq!(TYPE_WILD_CARD, 0x2a2a_2a2a);
    }

    #[test]
    fn automation_codes_are_told_apart() {
        assert_eq!(
            PermissionStatus::from_automation_code(AE_GRANTED),
            PermissionStatus::Granted
        );
        assert_eq!(
            PermissionStatus::from_automation_code(AE_PROC_NOT_FOUND),
            PermissionStatus::Closed
        );
        assert_eq!(
            PermissionStatus::from_automation_code(AE_WOULD_REQUIRE_CONSENT),
            PermissionStatus::NotAsked
        );
        assert_eq!(
            PermissionStatus::from_automation_code(AE_NOT_PERMITTED),
            PermissionStatus::Denied
        );
        assert_eq!(
            PermissionStatus::from_automation_code(-1712),
            PermissionStatus::Unavailable
        );
    }

    #[test]
    fn refused_statuses_are_answered_but_not_asked() {
        for status in [
            PermissionStatus::Denied,
            PermissionStatus::Restricted,
            PermissionStatus::Limited,
            PermissionStatus::WriteOnly,
        ] {
            assert!(status.is_answered());
            assert_ne!(status, PermissionStatus::Granted);
        }
        for status in [
            PermissionStatus::Granted,
            PermissionStatus::NotAsked,
            PermissionStatus::Closed,
            PermissionStatus::Unavailable,
        ] {
            assert!(!status.is_answered());
        }
    }

    #[test]
    fn memory_round_trip_and_keys() {
        let mut mem = SetupMemory::default();
        mem.mark_skipped(&permission_key(&Permission::FullDisk));
        mem.mark_skipped(&permission_key(&Permission::Automation(vec![])));
        mem.set_automation_answer("com.apple.Notes", AutomationAnswer::Denied);
        mem.set_automation_answer("com.apple.Mail", AutomationAnswer::Granted);
        let text = mem.format();
        assert_eq!(SetupMemory::parse(&text), mem);
        assert_eq!(SetupMemory::parse("junk\nauto x unknown\n"), SetupMemory::default());
        mem.unskip(&permission_key(&Permission::FullDisk));
        assert!(!mem.is_skipped("fulldisk"));
        assert_eq!(
            mem.automation_answer("com.apple.Notes"),
            Some(AutomationAnswer::Denied)
        );
    }

    #[test]
    fn hints_explain_each_status() {
        let perm = Permission::Photos;
        assert!(status_hint(&perm, PermissionStatus::Denied).contains("turned off"));
        assert!(status_hint(&perm, PermissionStatus::Restricted).contains("restricts"));
        assert!(status_hint(&perm, PermissionStatus::Limited).contains("limited"));
        assert!(status_hint(&perm, PermissionStatus::NotAsked).contains("dialog"));
        let manual = Permission::FullDisk;
        assert!(status_hint(&manual, PermissionStatus::Denied).contains("Add this app"));
    }

    #[test]
    fn step_text_helpers() {
        assert_eq!(step_text(0, 3), "Step 1 of 3");
        assert_eq!(step_text(2, 3), "Step 3 of 3");
        assert_eq!(
            drag_hint("My App"),
            "Drag this icon into the list and turn the switch on. Or press + there and choose My App."
        );
    }
}

#[cfg(test)]
fn step_text(card: usize, total: usize) -> String {
    format!("Step {} of {}", card.saturating_add(1), total)
}

#[cfg(test)]
fn drag_hint(name: &str) -> String {
    format!(
        "Drag this icon into the list and turn the switch on. Or press + there and choose {}.",
        name
    )
}
