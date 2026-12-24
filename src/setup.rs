//! Setup assistant UI and automatic permission flow for macOS 13+.

use std::cell::RefCell;
use std::ffi::CStr;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{
    define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceName, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua,
    NSApplicationActivationPolicy, NSApplicationDelegate, NSAttributedStringNSStringDrawing,
    NSBackingStoreType, NSBezelStyle, NSBezierPath, NSBitmapImageFileType, NSBitmapImageRep,
    NSBitmapImageRepPropertyKey, NSButton, NSButtonType, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSDragOperation, NSDraggingContext, NSDraggingItem,
    NSDraggingSession, NSDraggingSource, NSEvent, NSEventModifierFlags, NSFloatingWindowLevel,
    NSFont, NSFontAttributeName, NSFontWeightBold, NSFontWeightRegular, NSFontWeightSemibold,
    NSForegroundColorAttributeName, NSImage, NSImageView, NSImageScaling,
    NSImageSymbolConfiguration, NSImageSymbolScale, NSLayoutAttribute, NSLayoutConstraint,
    NSLineBreakMode, NSMenu, NSMenuItem, NSPasteboard, NSPasteboardTypeString,
    NSPasteboardWriting, NSRunningApplication, NSStackView, NSStackViewDistribution, NSSwitch,
    NSTextAlignment, NSTextField, NSTextFieldCell, NSUserInterfaceLayoutOrientation, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CFArray, CFString, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID, CGWindowListCopyWindowInfo,
    CGWindowListOption,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSBundle, NSDictionary, NSNumber, NSObject, NSObjectProtocol,
    NSNotification, NSRect, NSString, NSTimer, NSURL,
};

pub use crate::permissions::{AutomationAnswer, LoginState, Permission, PermissionStatus, SetupMemory};

pub const WIDTH: f64 = 560.0;
pub const HEIGHT: f64 = 600.0;
const CHILD_PROBE_ENV: &str = "MACAPP_FULLDISK_CHILD_PROBE";
const PRIVACY_PANE: &str =
    "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension";
const CHECK_SYMBOL: &str = "checkmark.circle.fill";
const FALLBACK_SYMBOL: &str = "lock.shield";
const NEUTRAL_FULLDISK_REASON: &str = "Lets the app read and write the data it needs to manage.";
const NEUTRAL_READY_TEXT: &str = "The background service takes care of things quietly.";
/// Secondary line under the switch when the background activity is on.
const ON_TEXT: &str = "On: the program works all the time, also after a restart.";
/// Secondary line under the switch when the background activity is off.
const OFF_TEXT: &str = "Off: the program does nothing until you turn it on again.";
/// Seconds after the console login in which a launch counts as a login launch
/// when macOS gives no Apple event.
pub const LOGIN_ITEM_WINDOW_SECS: u64 = 120;
/// Four-character codes of the launch Apple event: `oapp`, `prdt`, `lgit`.
const KAE_OPEN_APPLICATION: u32 = 0x6f617070;
const KEY_AE_PROP_DATA: u32 = 0x70726474;
const KAE_LAUNCHED_AS_LOGIN_ITEM: u32 = 0x6c676974;
const FINISHING_SECS: u64 = 25;
const AUTO_CLOSE_SECS: f64 = 8.0;
/// `NSTextAlignmentCenter` (the generated bindings omit this constant).
const TEXT_ALIGN_CENTER: NSTextAlignment = NSTextAlignment(1);

fn font_weight_regular() -> f64 {
    unsafe { NSFontWeightRegular }
}

fn font_weight_semibold() -> f64 {
    unsafe { NSFontWeightSemibold }
}

fn font_weight_bold() -> f64 {
    unsafe { NSFontWeightBold }
}

fn appearance_name(dark: bool) -> &'static NSAppearanceName {
    unsafe {
        if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    }
}

/// What the program wants when macOS started it at login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginStart {
    /// Everything is well: end without a window.
    Quit,
    /// Not ready yet: ask again in a second.
    Wait,
    /// Show the window.
    Show,
}

/// Configuration supplied by the host application.
pub struct SetupConfig {
    pub name: &'static str,
    pub tagline: &'static str,
    pub bundle_id: &'static str,
    pub address: Option<String>,
    pub permissions: Vec<Permission>,
    /// State of the background activity (the service and its login item).
    pub background_status: fn() -> LoginState,
    /// Turns the background activity on or off; can take seconds, so the
    /// window calls it on a worker thread.
    pub set_background: fn(bool) -> Result<(), String>,
    /// Whether the app itself is in Open at Login.
    pub open_at_login: fn() -> bool,
    /// Name of the background activity, as System Settings shows it.
    pub background_name: fn() -> &'static str,
    /// Small secondary line under the switch when it is on; None uses a neutral one.
    pub on_text: Option<&'static str>,
    /// Small secondary line under the switch when it is off; None uses a neutral one.
    pub off_text: Option<&'static str>,
    /// Called when a permission becomes granted in the window.
    pub on_grant: fn(),
    /// Called once when the window session ends, from `applicationWillTerminate`
    /// after hidden targets and System Settings opened by us are cleaned up.
    pub on_finish: fn(),
    /// Called on reopen (force = true) and on each window tick (force = false)
    /// to check the background service and repair a missing launchd job.
    pub service_check: fn(bool),
    /// Plain-words reason why the background service does not run, or None when it runs.
    pub service_problem: fn() -> Option<String>,
    /// Program-specific reason on the Full Disk Access card; None uses a neutral one.
    pub fulldisk_reason: Option<&'static str>,
    /// Program-specific sentence on the final card; None uses a neutral one.
    pub ready_text: Option<&'static str>,
    /// End the process 8 s after a good final card (install or in-window grant).
    pub close_when_ready: bool,
    /// Asked at login, once a second, whether to quit, wait or show the window.
    pub at_login: Option<fn() -> LoginStart>,
}

/// Owns the setup window and its state machine.
pub struct SetupWindow {
    controller: Retained<SetupController>,
}

impl SetupWindow {
    /// Builds the window without ordering it front.
    pub fn new(cfg: SetupConfig) -> Self {
        let controller = SetupController::create(cfg);
        Self { controller }
    }

    /// Orders the window front, activates the app and floats beside System Settings.
    pub fn show(&self) {
        self.controller.activate();
    }

    /// Returns the underlying window.
    pub fn window(&self) -> Retained<NSWindow> {
        self.controller.window()
    }
}

/// Whether the setup window has to open by itself after an install or update.
/// A permission the person granted, refused (Denied, Restricted, Limited,
/// WriteOnly), or skipped is an answer and does not reopen the window. Opening
/// the app by hand still shows the window and the way to change an answer.
/// Moving the app to the Trash removes the state file, so a new install asks anew.
pub fn needed(cfg: &SetupConfig) -> bool {
    let mem = crate::permissions::load_memory(cfg.name);
    let fd_child = fresh_fulldisk_allowed(cfg);
    needed_with_memory(cfg, &mem, fd_child)
}

/// Pure decision used by `needed`, with an injectable status probe.
pub fn needed_with_probe<F: FnMut(&Permission) -> PermissionStatus>(
    cfg: &SetupConfig,
    mut status: F,
) -> bool {
    needed_from_statuses(cfg.permissions.iter().map(|p| status(p)))
}

/// Pure decision used by `needed`.
pub fn needed_with_memory(cfg: &SetupConfig, mem: &SetupMemory, fd_child: bool) -> bool {
    needed_with_probe_and_memory(cfg, mem, |p, m| permission_status(p, m, fd_child))
}

/// Pure decision with injectable memory and status probe.
pub fn needed_with_probe_and_memory<F: FnMut(&Permission, &SetupMemory) -> PermissionStatus>(
    cfg: &SetupConfig,
    mem: &SetupMemory,
    mut status: F,
) -> bool {
    needed_from_decisions(cfg.permissions.iter().map(|p| {
        (
            status(p, mem),
            mem.is_skipped(&crate::permissions::permission_key(p)),
        )
    }))
}

/// A permission is settled once the OS says it is granted, unavailable, or
/// refused (Denied, Restricted, Limited, WriteOnly). Only an unanswered
/// permission (NotAsked or Closed) can still prompt.
pub fn is_settled(status: PermissionStatus) -> bool {
    !matches!(status, PermissionStatus::NotAsked | PermissionStatus::Closed)
}

pub fn needed_from_statuses<I: IntoIterator<Item = PermissionStatus>>(items: I) -> bool {
    items.into_iter().any(|s| !is_settled(s))
}

/// Pure decision from `(status, skipped)` pairs; skipped permissions are answered.
pub fn needed_from_decisions<I: IntoIterator<Item = (PermissionStatus, bool)>>(items: I) -> bool {
    items
        .into_iter()
        .any(|(status, skipped)| !skipped && !is_settled(status))
}

/// Remember one permission's answer on exit: a refusal or skip stays an answer
/// on the next launch, while a granted permission is not skipped.
pub fn remember_answer(mem: &mut SetupMemory, key: &str, status: PermissionStatus) -> bool {
    if status == PermissionStatus::Granted || mem.is_skipped(key) {
        false
    } else {
        mem.mark_skipped(key);
        true
    }
}

/// Status of one permission, including a fresh Full Disk Access child result.
pub fn permission_status(
    perm: &Permission,
    mem: &SetupMemory,
    fd_child: bool,
) -> PermissionStatus {
    if fd_child && matches!(perm, Permission::FullDisk) {
        PermissionStatus::Granted
    } else {
        crate::permissions::status_with_memory(perm, mem)
    }
}

/// True when macOS started this app at login: the launch Apple event says
/// `kAELaunchedAsLogInItem`, or, in every other case, the console login is at
/// most 120 s old. A missing `lgit` mark is not proof against a login start:
/// it is not proven that macOS 26/27 sets it for entries of the new login item
/// list, and a window at every login would be the result.
pub fn started_at_login() -> bool {
    login_start_decision(apple_event_at_login(), console_login_age_secs())
}

/// Pure decision: only a yes from the Apple event proves a login start;
/// anything else falls back to the age of the console login.
fn login_start_decision(event: Option<bool>, age: Option<u64>) -> bool {
    event == Some(true) || matches!(age, Some(age) if age <= LOGIN_ITEM_WINDOW_SECS)
}

/// Pure part of the Apple event check, for tests.
fn launched_at_login(event_id: u32, prop_data: Option<u32>) -> bool {
    event_id == KAE_OPEN_APPLICATION && prop_data == Some(KAE_LAUNCHED_AS_LOGIN_ITEM)
}

/// Reads the current Apple event: `kAEOpenApplication` with
/// `keyAEPropData = kAELaunchedAsLogInItem` means a login launch.
fn apple_event_at_login() -> Option<bool> {
    if cfg!(test) {
        return None;
    }
    unsafe {
        let manager: *mut AnyObject =
            msg_send![objc2::class!(NSAppleEventManager), sharedAppleEventManager];
        if manager.is_null() {
            return None;
        }
        let event: *mut AnyObject = msg_send![manager, currentAppleEvent];
        if event.is_null() {
            return None;
        }
        let event_id: u32 = msg_send![event, eventID];
        let data: *mut AnyObject = msg_send![event, paramDescriptorForKeyword: KEY_AE_PROP_DATA];
        let prop_data = if data.is_null() {
            None
        } else {
            Some(msg_send![data, enumCodeValue])
        };
        Some(launched_at_login(event_id, prop_data))
    }
}

/// Seconds since the console login of this user, read from utmpx.
pub fn console_login_age_secs() -> Option<u64> {
    let uid = unsafe { libc::getuid() };
    let name = unsafe { libc::getpwuid(uid).as_ref() }
        .and_then(|pw| unsafe { CStr::from_ptr(pw.pw_name).to_str().ok() })
        .map(str::to_owned)
        .or_else(|| std::env::var("USER").ok())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    unsafe { libc::setutxent() };
    let mut recent: Option<u64> = None;
    while let Some(ut) = unsafe { libc::getutxent().as_ref() } {
        if ut.ut_type != libc::USER_PROCESS {
            continue;
        }
        let line = unsafe { CStr::from_ptr(ut.ut_line.as_ptr()) }.to_bytes();
        if line != b"console" {
            continue;
        }
        let user = unsafe { CStr::from_ptr(ut.ut_user.as_ptr()) }.to_bytes();
        if user != name.as_bytes() {
            continue;
        }
        let login = ut.ut_tv.tv_sec as i64;
        if login <= 0 {
            continue;
        }
        let age = now.saturating_sub(login as u64);
        recent = Some(recent.map_or(age, |r| r.min(age)));
    }
    unsafe { libc::endutxent() };
    recent
}

/// Index of the first permission that is not currently granted.
pub fn first_missing(cfg: &SetupConfig) -> Option<usize> {
    let mem = crate::permissions::load_memory(cfg.name);
    let fd_child = fresh_fulldisk_allowed(cfg);
    cfg.permissions
        .iter()
        .position(|p| permission_status(p, &mem, fd_child) != PermissionStatus::Granted)
}

/// Ask a fresh child process (`probe fulldisk`) whether Full Disk Access is on.
/// A running process can keep an old EPERM even after the grant; the child asks
/// the kernel anew. No app relaunch is needed.
fn fresh_fulldisk_allowed(cfg: &SetupConfig) -> bool {
    if cfg!(test)
        || std::env::var_os(CHILD_PROBE_ENV).is_some()
        || !cfg.permissions.iter().any(|p| matches!(p, Permission::FullDisk))
    {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Ok(out) = std::process::Command::new(&exe)
        .args(["probe", "fulldisk"])
        .env(CHILD_PROBE_ENV, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&out.stdout).trim() == "1"
}

/// Builds the 560 x 600 content view for `card` without showing a window or asking permissions.
pub fn content_view(cfg: &SetupConfig, dark: bool, card: usize) -> Retained<NSView> {
    content_view_state(cfg, dark, card, false, false)
}

/// Offscreen view with explicit calm and auto-close state for visual checks.
pub fn content_view_state(
    cfg: &SetupConfig,
    dark: bool,
    card: usize,
    calm: bool,
    auto_close: bool,
) -> Retained<NSView> {
    content_view_full(cfg, dark, card, calm, auto_close, None)
}

/// Offscreen view for visual checks, including a switch that is still working.
pub fn content_view_full(
    cfg: &SetupConfig,
    dark: bool,
    card: usize,
    calm: bool,
    auto_close: bool,
    busy: Option<bool>,
) -> Retained<NSView> {
    let state = render_state_for(cfg, dark, card, calm, auto_close, busy);
    let effect = build_view(&state, None);
    effect.layoutSubtreeIfNeeded();
    effect.into_super()
}

fn render_state_for(
    cfg: &SetupConfig,
    dark: bool,
    card: usize,
    calm: bool,
    auto_close: bool,
    busy: Option<bool>,
) -> State {
    let mut state = State::for_render(cfg, dark, card);
    state.calm_override = Some(calm);
    state.granted_in_window = auto_close;
    state.background_busy = busy;
    state
}

/// Renders `card` offscreen to a PNG file at `path` with explicit final-card state.
pub fn render_png(
    cfg: impl std::borrow::Borrow<SetupConfig>,
    path: &str,
    dark: bool,
    card: usize,
    calm: bool,
    auto_close: bool,
) -> Result<(), String> {
    render_png_full(cfg, path, dark, card, calm, auto_close, None)
}

/// Renders a card offscreen, including a switch that is still working.
pub fn render_png_full(
    cfg: impl std::borrow::Borrow<SetupConfig>,
    path: &str,
    dark: bool,
    card: usize,
    calm: bool,
    auto_close: bool,
    busy: Option<bool>,
) -> Result<(), String> {
    let cfg = cfg.borrow();
    let state = render_state_for(cfg, dark, card, calm, auto_close, busy);
    render_state(&state, path)
}

fn render_state(state: &State, path: &str) -> Result<(), String> {
    let view = build_view(state, None);
    let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(WIDTH, HEIGHT));
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm()),
            rect,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    if let Some(appearance) = NSAppearance::appearanceNamed(appearance_name(state.dark)) {
        window.setAppearance(Some(&appearance));
    }
    window.setContentView(Some(&view));
    window.layoutIfNeeded();
    view.layoutSubtreeIfNeeded();
    let rep = view
        .bitmapImageRepForCachingDisplayInRect(rect)
        .ok_or("failed to create bitmap image rep")?;
    view.cacheDisplayInRect_toBitmapImageRep(rect, &rep);
    let tiff = rep.TIFFRepresentation().ok_or("failed to get TIFF data")?;
    let bitmap =
        NSBitmapImageRep::imageRepWithData(&tiff).ok_or("failed to decode TIFF representation")?;
    let props: Retained<NSDictionary<NSBitmapImageRepPropertyKey, AnyObject>> = NSDictionary::new();
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &props)
    }
    .ok_or("failed to encode PNG")?;
    std::fs::write(path, png.to_vec()).map_err(|e| e.to_string())
}

/// Starts the NSApplication run loop and shows the setup assistant.
/// The app stays an Accessory (no Dock icon) for its whole lifetime.
pub fn run(cfg: SetupConfig) {
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm());
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let name = cfg.name;
    let window = SetupWindow::new(cfg);
    let delegate = AppDelegate::create(window.controller.clone());
    let delegate_obj: &ProtocolObject<dyn NSApplicationDelegate> =
        ProtocolObject::from_ref(&*delegate);
    app.setDelegate(Some(delegate_obj));
    install_menu(&window.controller, name);
    // The delegate decides in applicationDidFinishLaunching whether this is a
    // login start that may end without a window, or a normal start.
    app.run();
}

/// Key equivalents work without a Dock icon or visible menu bar.
fn install_menu(controller: &SetupController, name: &'static str) {
    let main = NSMenu::new(mtm());
    let app_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm()),
            &NSString::from_str(name),
            None,
            &NSString::from_str(""),
        )
    };
    let app_menu = NSMenu::new(mtm());
    app_menu.setTitle(&NSString::from_str(name));
    let target: Option<&AnyObject> = Some(&**controller as &AnyObject);
    for (title, key, modifiers) in [
        ("Close Window", "w", NSEventModifierFlags::Command),
        ("Quit", "q", NSEventModifierFlags::Command),
        ("Cancel", "\x1b", NSEventModifierFlags::empty()),
    ] {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm()),
                &NSString::from_str(title),
                Some(sel!(done)),
                &NSString::from_str(key),
            )
        };
        unsafe {
            item.setTarget(target);
            item.setKeyEquivalentModifierMask(modifiers);
        }
        app_menu.addItem(&item);
    }
    main.addItem(&app_item);
    main.setSubmenu_forItem(Some(&app_menu), &app_item);
    objc2_app_kit::NSApplication::sharedApplication(mtm()).setMainMenu(Some(&main));
}

fn mtm() -> MainThreadMarker {
    #[cfg(test)]
    {
        // libtest runs each test on a worker thread; these tests only lay out offscreen views.
        MainThreadMarker::new()
            .unwrap_or_else(|| unsafe { MainThreadMarker::new_unchecked() })
    }
    #[cfg(not(test))]
    {
        MainThreadMarker::new().expect("AppKit must be used on the main thread")
    }
}

fn activate_app() {
    // `-activate` is newer than the macOS 13 deployment target.
    #[allow(deprecated)]
    objc2_app_kit::NSApplication::sharedApplication(mtm()).activateIgnoringOtherApps(true);
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

struct State {
    cfg: SetupConfig,
    dark: bool,
    window: Option<Retained<NSWindow>>,
    root: Option<Retained<NSVisualEffectView>>,
    current: usize,
    /// For offscreen rendering only: permissions before this index look granted.
    render_prefix: usize,
    skipped: Vec<usize>,
    memory: SetupMemory,
    fd_child_granted: bool,
    overlay: bool,
    advancing: bool,
    tick_count: usize,
    dialog_asked_at: Option<usize>,
    opened_settings_for: Option<usize>,
    asked_for: Option<usize>,
    on_grant_called: bool,
    automation_idx: usize,
    automation_pid: Option<i32>,
    automation_rx: Option<Receiver<crate::permissions::AutomationResult>>,
    automation_refusals: Vec<String>,
    automation_retries: usize,
    background_error: Option<String>,
    /// Some(target): the switch is working towards that state.
    background_busy: Option<bool>,
    background_slot: Arc<Mutex<Option<Result<(), String>>>>,
    background_timer: Option<Retained<NSTimer>>,
    /// Set by the login worker, read by the main-thread poll timer.
    login_decision: Arc<Mutex<Option<LoginStart>>>,
    login_cancel: Arc<AtomicBool>,
    login_timer: Option<Retained<NSTimer>>,
    settings_checked: bool,
    settings_started_by_us: bool,
    finished: bool,
    view_key: String,
    timer: Option<Retained<NSTimer>>,
    advance_timer: Option<Retained<NSTimer>>,
    close_timer: Option<Retained<NSTimer>>,
    calm_deadline: Instant,
    calm_override: Option<bool>,
    granted_in_window: bool,
}

impl State {
    fn for_render(cfg: &SetupConfig, dark: bool, card: usize) -> Self {
        let n = cfg.permissions.len();
        Self {
            cfg: SetupConfig {
                name: cfg.name,
                tagline: cfg.tagline,
                bundle_id: cfg.bundle_id,
                address: cfg.address.clone(),
                permissions: cfg.permissions.clone(),
                background_status: cfg.background_status,
                set_background: cfg.set_background,
                open_at_login: cfg.open_at_login,
                background_name: cfg.background_name,
                on_text: cfg.on_text,
                off_text: cfg.off_text,
                on_grant: cfg.on_grant,
                on_finish: cfg.on_finish,
                service_check: |_| {},
                service_problem: cfg.service_problem,
                fulldisk_reason: cfg.fulldisk_reason,
                ready_text: cfg.ready_text,
                close_when_ready: cfg.close_when_ready,
                at_login: None,
            },
            dark,
            window: None,
            root: None,
            current: card.min(n),
            render_prefix: card.min(n),
            skipped: Vec::new(),
            memory: SetupMemory::default(),
            fd_child_granted: false,
            overlay: false,
            advancing: false,
            tick_count: 0,
            dialog_asked_at: None,
            opened_settings_for: None,
            asked_for: None,
            on_grant_called: false,
            automation_idx: 0,
            automation_pid: None,
            automation_rx: None,
            automation_refusals: Vec::new(),
            automation_retries: 0,
            background_error: None,
            background_busy: None,
            background_slot: Arc::new(Mutex::new(None)),
            background_timer: None,
            login_decision: Arc::new(Mutex::new(None)),
            login_cancel: Arc::new(AtomicBool::new(false)),
            login_timer: None,
            settings_checked: false,
            settings_started_by_us: false,
            finished: false,
            view_key: String::new(),
            timer: None,
            advance_timer: None,
            close_timer: None,
            calm_deadline: Instant::now() + Duration::from_secs(FINISHING_SECS),
            calm_override: None,
            granted_in_window: false,
        }
    }

    fn live(cfg: SetupConfig) -> Self {
        let n = cfg.permissions.len();
        let mut memory = crate::permissions::load_memory(cfg.name);
        // Skip lines from an earlier session never suppress a permission that
        // is not granted now. Automation answers stay in memory for closed targets.
        for p in &cfg.permissions {
            memory.unskip(&crate::permissions::permission_key(p));
        }
        let skipped = Vec::new();
        let current = cfg
            .permissions
            .iter()
            .position(|p| {
                crate::permissions::status_with_memory(p, &memory) != PermissionStatus::Granted
            })
            .unwrap_or(n);
        Self {
            cfg,
            dark: is_dark_system(),
            window: None,
            root: None,
            current,
            render_prefix: 0,
            skipped,
            memory,
            fd_child_granted: false,
            overlay: false,
            advancing: false,
            tick_count: 0,
            dialog_asked_at: None,
            opened_settings_for: None,
            asked_for: None,
            on_grant_called: false,
            automation_idx: 0,
            automation_pid: None,
            automation_rx: None,
            automation_refusals: Vec::new(),
            automation_retries: 0,
            background_error: None,
            background_busy: None,
            background_slot: Arc::new(Mutex::new(None)),
            background_timer: None,
            login_decision: Arc::new(Mutex::new(None)),
            login_cancel: Arc::new(AtomicBool::new(false)),
            login_timer: None,
            settings_checked: false,
            settings_started_by_us: false,
            finished: false,
            view_key: String::new(),
            timer: None,
            advance_timer: None,
            close_timer: None,
            calm_deadline: Instant::now() + Duration::from_secs(FINISHING_SECS),
            calm_override: None,
            granted_in_window: false,
        }
    }

    fn is_done(&self) -> bool {
        self.current >= self.cfg.permissions.len()
    }

    /// Unfinished states are shown calmly for a while after opening or a grant.
    fn calm(&self) -> bool {
        self.calm_override
            .unwrap_or_else(|| Instant::now() < self.calm_deadline)
    }

    fn auto_close(&self) -> bool {
        self.cfg.close_when_ready || self.granted_in_window
    }

    fn note_grant(&mut self) {
        self.granted_in_window = true;
        self.calm_deadline = Instant::now() + Duration::from_secs(FINISHING_SECS);
    }

    fn status(&self, i: usize) -> PermissionStatus {
        if i >= self.cfg.permissions.len() {
            return PermissionStatus::Unavailable;
        }
        if self.render_prefix > 0 {
            return if i < self.render_prefix {
                PermissionStatus::Granted
            } else {
                PermissionStatus::NotAsked
            };
        }
        permission_status(&self.cfg.permissions[i], &self.memory, self.fd_child_granted)
    }

    /// Changes to any visible element trigger one rebuild; steady ticks never do.
    fn view_key(&self) -> String {
        let dots: String = (0..self.cfg.permissions.len())
            .map(|i| match self.status(i) {
                PermissionStatus::Granted => 'G',
                s if s.is_answered() => 'D',
                _ => '-',
            })
            .collect();
        let final_part = if self.is_done() {
            format!(
                "|{}|{:?}|{}|{:?}|{}|{}|{}",
                (self.cfg.service_problem)().unwrap_or_default(),
                (self.cfg.background_status)(),
                (self.cfg.open_at_login)(),
                self.background_busy,
                self.background_error.as_deref().unwrap_or(""),
                self.calm(),
                self.auto_close()
            )
        } else {
            String::new()
        };
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.current,
            self.dark,
            self.overlay,
            dots,
            self.skipped
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(","),
            self.automation_idx,
            self.automation_refusals.join(","),
            self.background_error.as_deref().unwrap_or(""),
            self.settings_started_by_us,
            self.fd_child_granted
        ) + &final_part
    }
}

fn is_dark_system() -> bool {
    NSAppearance::currentDrawingAppearance()
        .name()
        .to_string()
        .contains("Dark")
}

// ---------------------------------------------------------------------------
// Small drawing and layout helpers
// ---------------------------------------------------------------------------

fn ns_array<T: Message>(items: &[Retained<T>]) -> Retained<NSArray<T>> {
    let refs: Vec<&T> = items.iter().map(|r| &**r).collect();
    NSArray::from_slice(&refs)
}

fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    let arr = ns_array(constraints);
    NSLayoutConstraint::activateConstraints(&arr);
}

fn pin_edges(view: &NSView, super_view: &NSView, inset: f64) {
    activate(&[
        view.leadingAnchor()
            .constraintEqualToAnchor_constant(&super_view.leadingAnchor(), inset),
        view.trailingAnchor()
            .constraintEqualToAnchor_constant(&super_view.trailingAnchor(), -inset),
        view.topAnchor()
            .constraintEqualToAnchor_constant(&super_view.topAnchor(), inset),
        view.bottomAnchor()
            .constraintEqualToAnchor_constant(&super_view.bottomAnchor(), -inset),
    ]);
}

fn fixed_height(view: &NSView, height: f64) {
    activate(&[view.heightAnchor().constraintEqualToConstant(height)]);
}

fn fixed_size(view: &NSView, width: f64, height: f64) {
    activate(&[
        view.widthAnchor().constraintEqualToConstant(width),
        view.heightAnchor().constraintEqualToConstant(height),
    ]);
}

fn spacer() -> Retained<NSView> {
    let v = NSView::new(mtm());
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
    v
}

fn stack(
    orientation: NSUserInterfaceLayoutOrientation,
    spacing: f64,
    center: bool,
) -> Retained<NSStackView> {
    let s = NSStackView::new(mtm());
    s.setTranslatesAutoresizingMaskIntoConstraints(false);
    s.setOrientation(orientation);
    s.setSpacing(spacing);
    s.setAlignment(if center {
        NSLayoutAttribute::CenterX
    } else {
        NSLayoutAttribute::Leading
    });
    s.setDistribution(NSStackViewDistribution::Fill);
    s.setDetachesHiddenViews(true);
    s
}

fn attr_string(text: &str, font: &NSFont, color: &NSColor) -> Retained<NSAttributedString> {
    let keys: [&NSString; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let objects: [&AnyObject; 2] = [font as &AnyObject, color as &AnyObject];
    let attrs = NSDictionary::from_slices(&keys, &objects);
    let s = NSString::from_str(text);
    unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &s,
            Some(&attrs),
        )
    }
}

fn set_line_break(field: &NSTextField, mode: NSLineBreakMode) {
    if let Some(cell) = field.cell() {
        if let Some(cell) = cell.downcast_ref::<NSTextFieldCell>() {
            cell.setLineBreakMode(mode);
        }
    }
}

fn label(
    text: &str,
    size: f64,
    weight: f64,
    color: &NSColor,
    centered: bool,
    lines: isize,
    max_width: f64,
) -> Retained<NSTextField> {
    let s = NSString::from_str(text);
    let field = NSTextField::labelWithString(&s, mtm());
    field.setTranslatesAutoresizingMaskIntoConstraints(false);
    field.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    field.setTextColor(Some(color));
    field.setDrawsBackground(false);
    field.setEditable(false);
    field.setSelectable(false);
    field.setAlignment(if centered {
        TEXT_ALIGN_CENTER
    } else {
        NSTextAlignment::Left
    });
    field.setMaximumNumberOfLines(lines);
    field.setPreferredMaxLayoutWidth(max_width);
    set_line_break(&field, NSLineBreakMode::ByWordWrapping);
    field
}

fn quiet_button(
    title: &str,
    size: f64,
    color: &NSColor,
    controller: Option<&SetupController>,
    action: Option<objc2::runtime::Sel>,
) -> Retained<NSButton> {
    let s = NSString::from_str(title);
    let target: Option<&AnyObject> = controller.map(|c| &***c);
    let button = unsafe { NSButton::buttonWithTitle_target_action(&s, target, action, mtm()) };
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    button.setBordered(false);
    button.setButtonType(NSButtonType::MomentaryChange);
    button.setBezelStyle(NSBezelStyle::Push);
    let font = NSFont::systemFontOfSize_weight(size, font_weight_regular());
    button.setAttributedTitle(&attr_string(title, &font, color));
    button
}

fn hairline(color: Retained<NSColor>) -> Retained<NSView> {
    let v = HairlineView::new();
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
    v.set_color(color);
    fixed_height(&v, 1.0);
    v.into_super()
}

fn symbol_image(name: &str, point_size: f64, primary: &NSColor) -> Option<Retained<NSImage>> {
    let s = NSString::from_str(name);
    let base = NSImage::imageWithSystemSymbolName_accessibilityDescription(&s, None)?;
    let size_cfg = NSImageSymbolConfiguration::configurationWithPointSize_weight_scale(
        point_size,
        font_weight_regular(),
        NSImageSymbolScale::Large,
    );
    let secondary = primary.colorWithAlphaComponent(0.55);
    let palette = NSImageSymbolConfiguration::configurationWithPaletteColors(
        &NSArray::from_slice(&[primary, &secondary]),
    );
    let cfg = size_cfg.configurationByApplyingConfiguration(&palette);
    base.imageWithSymbolConfiguration(&cfg)
}

fn symbol_view(name: &str, size: f64, color: &NSColor) -> Retained<NSImageView> {
    let img = symbol_image(name, size, color)
        .or_else(|| symbol_image(FALLBACK_SYMBOL, size, color))
        .unwrap_or_else(|| drawn_letter_image("A"));
    let view = NSImageView::imageViewWithImage(&img, mtm());
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    fixed_size(&view, size, size);
    view
}

fn drawn_letter_image(name: &str) -> Retained<NSImage> {
    let side = 128.0_f64;
    let size = CGSize::new(side, side);
    let letter = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "A".to_string());
    let handler = block2::StackBlock::new(move |rect: NSRect| {
        NSColor::controlAccentColor().setFill();
        let path = NSBezierPath::new();
        path.appendBezierPathWithRoundedRect_xRadius_yRadius(rect, 28.0, 28.0);
        path.fill();
        let font = NSFont::systemFontOfSize_weight(68.0, font_weight_bold());
        let text = attr_string(&letter, &font, &NSColor::whiteColor());
        let text_size = text.size();
        let point = CGPoint::new(
            rect.origin.x + (rect.size.width - text_size.width) / 2.0,
            rect.origin.y + (rect.size.height - text_size.height) / 2.0 - 4.0,
        );
        text.drawAtPoint(point);
        Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(size, false, &handler);
    image.setSize(CGSize::new(56.0, 56.0));
    image
}

fn bundle_path(cfg: &SetupConfig) -> Option<String> {
    let ws = NSWorkspace::sharedWorkspace();
    let id = NSString::from_str(cfg.bundle_id);
    if let Some(url) = ws.URLForApplicationWithBundleIdentifier(&id) {
        if let Some(path) = url.path() {
            return Some(path.to_string());
        }
    }
    let main = NSBundle::mainBundle();
    if main.bundleIdentifier().map(|b| b.to_string()).as_deref() == Some(cfg.bundle_id) {
        return Some(main.bundlePath().to_string());
    }
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

fn app_icon(cfg: &SetupConfig) -> Retained<NSImage> {
    let ws = NSWorkspace::sharedWorkspace();
    let id = NSString::from_str(cfg.bundle_id);
    let from_url = ws
        .URLForApplicationWithBundleIdentifier(&id)
        .and_then(|url| url.path())
        .map(|path| ws.iconForFile(&path));
    let main = NSBundle::mainBundle();
    let from_main = if main.bundleIdentifier().map(|b| b.to_string()).as_deref()
        == Some(cfg.bundle_id)
    {
        Some(ws.iconForFile(&main.bundlePath()))
    } else {
        None
    };
    let icon = from_url
        .or(from_main)
        .unwrap_or_else(|| drawn_letter_image(cfg.name));
    icon.setSize(CGSize::new(56.0, 56.0));
    icon
}

fn target_info(name: &str, bundle_id: &str) -> (Retained<NSImage>, String) {
    let ws = NSWorkspace::sharedWorkspace();
    let id = NSString::from_str(bundle_id);
    if let Some(url) = ws.URLForApplicationWithBundleIdentifier(&id) {
        if let Some(path) = url.path() {
            let icon = ws.iconForFile(&path);
            icon.setSize(CGSize::new(28.0, 28.0));
            return (icon, name.to_string());
        }
    }
    (drawn_letter_image(name), name.to_string())
}

fn installed_automation_target<'a>(
    targets: &'a [(&'static str, &'static str)],
    start: usize,
) -> Option<(usize, &'a (&'static str, &'static str))> {
    if targets.is_empty() {
        return None;
    }
    let ws = NSWorkspace::sharedWorkspace();
    for offset in 0..targets.len() {
        let idx = (start + offset) % targets.len();
        let id = NSString::from_str(targets[idx].1);
        if ws.URLForApplicationWithBundleIdentifier(&id).is_some() {
            return Some((idx, &targets[idx]));
        }
    }
    None
}

trait RectInset {
    fn inset_by(&self, dx: f64, dy: f64) -> Self;
}

impl RectInset for NSRect {
    fn inset_by(&self, dx: f64, dy: f64) -> Self {
        NSRect::new(
            CGPoint::new(self.origin.x + dx, self.origin.y + dy),
            CGSize::new(self.size.width - 2.0 * dx, self.size.height - 2.0 * dy),
        )
    }
}

// ---------------------------------------------------------------------------
// Custom views
// ---------------------------------------------------------------------------

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Option<Retained<NSColor>>>]
    struct HairlineView;

    impl HairlineView {
        #[unsafe(method_id(initWithFrame:))]
        fn __init_with_frame(this: Allocated<Self>, frame: NSRect) -> Option<Retained<Self>> {
            unsafe { msg_send![super(this.set_ivars(RefCell::new(None))), initWithFrame: frame] }
        }

        #[unsafe(method(drawRect:))]
        fn __draw_rect(&self, _dirty: NSRect) {
            let color = self
                .ivars()
                .borrow()
                .clone()
                .unwrap_or_else(NSColor::separatorColor);
            color.setFill();
            NSBezierPath::fillRect(self.bounds());
        }
    }

    unsafe impl NSObjectProtocol for HairlineView {}
);

impl HairlineView {
    fn new() -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm()), initWithFrame: NSRect::ZERO] }
    }

    fn set_color(&self, color: Retained<NSColor>) {
        *self.ivars().borrow_mut() = Some(color);
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Retained<NSColor>>]
    struct CardView;

    impl CardView {
        #[unsafe(method_id(initWithFrame:))]
        fn __init_with_frame(this: Allocated<Self>, frame: NSRect) -> Option<Retained<Self>> {
            unsafe {
                msg_send![
                    super(this.set_ivars(RefCell::new(NSColor::controlBackgroundColor()))),
                    initWithFrame: frame
                ]
            }
        }

        #[unsafe(method(drawRect:))]
        fn __draw_rect(&self, _dirty: NSRect) {
            let rect = self.bounds().inset_by(0.5, 0.5);
            let path = NSBezierPath::new();
            path.appendBezierPathWithRoundedRect_xRadius_yRadius(rect, 14.0, 14.0);
            self.ivars().borrow().setFill();
            path.fill();
            NSColor::separatorColor().setStroke();
            path.setLineWidth(1.0);
            path.stroke();
        }
    }

    unsafe impl NSObjectProtocol for CardView {}
);

impl CardView {
    fn new() -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm()), initWithFrame: NSRect::ZERO] }
    }
}

struct IconIvars {
    image: RefCell<Option<Retained<NSImage>>>,
    url: RefCell<Option<Retained<NSURL>>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = IconIvars]
    struct AppIconView;

    impl AppIconView {
        #[unsafe(method_id(initWithFrame:))]
        fn __init_with_frame(this: Allocated<Self>, frame: NSRect) -> Option<Retained<Self>> {
            let ivars = IconIvars {
                image: RefCell::new(None),
                url: RefCell::new(None),
            };
            unsafe { msg_send![super(this.set_ivars(ivars)), initWithFrame: frame] }
        }

        #[unsafe(method(drawRect:))]
        fn __draw_rect(&self, _dirty: NSRect) {
            let rect = self.bounds();
            let radius = rect.size.width.min(rect.size.height) * 0.22;
            let path = NSBezierPath::new();
            path.appendBezierPathWithRoundedRect_xRadius_yRadius(rect, radius, radius);
            path.addClip();
            if let Some(image) = self.ivars().image.borrow().as_ref() {
                image.drawInRect(rect);
            }
            let border = NSBezierPath::new();
            border.appendBezierPathWithRoundedRect_xRadius_yRadius(
                rect.inset_by(0.5, 0.5),
                radius,
                radius,
            );
            NSColor::separatorColor().setStroke();
            border.setLineWidth(1.0);
            border.stroke();
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn __accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn __mouse_down(&self, event: &NSEvent) {
            let (image, url) = {
                let ivars = self.ivars();
                (ivars.image.borrow().clone(), ivars.url.borrow().clone())
            };
            let (Some(image), Some(url)) = (image, url) else {
                return;
            };
            let writer: &ProtocolObject<dyn NSPasteboardWriting> = ProtocolObject::from_ref(&*url);
            let allocated = NSDraggingItem::alloc();
            let item = NSDraggingItem::initWithPasteboardWriter(allocated, writer);
            let size = image.size();
            let frame = NSRect::new(CGPoint::new(0.0, 0.0), size);
            unsafe { item.setDraggingFrame_contents(frame, Some(&*image as &AnyObject)) };
            let source: &ProtocolObject<dyn NSDraggingSource> = ProtocolObject::from_ref(self);
            let items = ns_array(&[item]);
            self.beginDraggingSessionWithItems_event_source(&items, event, source);
        }
    }

    unsafe impl NSObjectProtocol for AppIconView {}

    unsafe impl NSDraggingSource for AppIconView {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn dragging_session_source_operation_mask_for_dragging_context(
            &self,
            _session: &NSDraggingSession,
            _context: NSDraggingContext,
        ) -> NSDragOperation {
            NSDragOperation::Copy
        }
    }
);

impl AppIconView {
    fn new(size: f64, image: &NSImage, url: Option<Retained<NSURL>>) -> Retained<Self> {
        let obj: Retained<Self> =
            unsafe { msg_send![Self::alloc(mtm()), initWithFrame: NSRect::ZERO] };
        obj.setTranslatesAutoresizingMaskIntoConstraints(false);
        fixed_size(&obj, size, size);
        *obj.ivars().image.borrow_mut() = Some(Retained::from(image));
        *obj.ivars().url.borrow_mut() = url;
        obj
    }
}

struct ListIvars {
    title: RefCell<String>,
    app_name: RefCell<String>,
}

define_class!(
    /// Custom-drawn System Settings privacy list with a switch (no image files).
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ListIvars]
    struct SettingsListArt;

    impl SettingsListArt {
        #[unsafe(method_id(initWithFrame:))]
        fn __init_with_frame(this: Allocated<Self>, frame: NSRect) -> Option<Retained<Self>> {
            let ivars = ListIvars {
                title: RefCell::new(String::new()),
                app_name: RefCell::new(String::new()),
            };
            unsafe { msg_send![super(this.set_ivars(ivars)), initWithFrame: frame] }
        }

        #[unsafe(method(drawRect:))]
        fn __draw_rect(&self, _dirty: NSRect) {
            let b = self.bounds();
            let outer = NSBezierPath::new();
            outer.appendBezierPathWithRoundedRect_xRadius_yRadius(b.inset_by(0.5, 0.5), 9.0, 9.0);
            NSColor::controlBackgroundColor().setFill();
            outer.fill();
            NSColor::separatorColor().setStroke();
            outer.setLineWidth(1.0);
            outer.stroke();

            let title = self.ivars().title.borrow().clone();
            let name = self.ivars().app_name.borrow().clone();
            let title_font = NSFont::systemFontOfSize_weight(11.0, font_weight_semibold());
            let row_font = NSFont::systemFontOfSize_weight(10.0, font_weight_regular());
            let title_attr = attr_string(&title, &title_font, &NSColor::labelColor());
            title_attr.drawAtPoint(CGPoint::new(12.0, b.size.height - 21.0));

            let plus = NSBezierPath::bezierPathWithOvalInRect(CGRect::new(
                CGPoint::new(b.size.width - 24.0, b.size.height - 22.0),
                CGSize::new(15.0, 15.0),
            ));
            NSColor::controlAccentColor().setFill();
            plus.fill();
            let plus_text = attr_string(
                "+",
                &NSFont::systemFontOfSize_weight(11.0, font_weight_bold()),
                &NSColor::whiteColor(),
            );
            plus_text.drawAtPoint(CGPoint::new(b.size.width - 19.5, b.size.height - 20.5));
            NSBezierPath::fillRect(CGRect::new(
                CGPoint::new(10.0, b.size.height - 28.0),
                CGSize::new(b.size.width - 20.0, 1.0),
            ));

            draw_list_row(b.size.width, b.size.height - 48.0, "System", &row_font, false, true);
            draw_list_row(b.size.width, 12.0, &name, &row_font, true, false);
        }
    }

    unsafe impl NSObjectProtocol for SettingsListArt {}
);

impl SettingsListArt {
    fn new(width: f64, height: f64, title: &str, app_name: &str) -> Retained<Self> {
        let obj: Retained<Self> =
            unsafe { msg_send![Self::alloc(mtm()), initWithFrame: NSRect::ZERO] };
        obj.setTranslatesAutoresizingMaskIntoConstraints(false);
        fixed_size(&obj, width, height);
        *obj.ivars().title.borrow_mut() = title.to_string();
        *obj.ivars().app_name.borrow_mut() = app_name.to_string();
        obj
    }
}

fn draw_list_row(
    width: f64,
    y: f64,
    name: &str,
    font: &NSFont,
    show_switch: bool,
    show_separator: bool,
) {
    let icon_rect = CGRect::new(CGPoint::new(12.0, y), CGSize::new(22.0, 22.0));
    let icon = NSBezierPath::new();
    icon.appendBezierPathWithRoundedRect_xRadius_yRadius(icon_rect, 5.0, 5.0);
    NSColor::tertiaryLabelColor().setFill();
    icon.fill();
    let text = attr_string(name, font, &NSColor::labelColor());
    text.drawAtPoint(CGPoint::new(42.0, y + 4.0));
    if show_switch {
        let sw = CGRect::new(CGPoint::new(width - 50.0, y + 4.0), CGSize::new(34.0, 14.0));
        let pill = NSBezierPath::new();
        pill.appendBezierPathWithRoundedRect_xRadius_yRadius(sw, 7.0, 7.0);
        NSColor::quaternaryLabelColor().setFill();
        pill.fill();
        let knob = NSBezierPath::bezierPathWithOvalInRect(CGRect::new(
            CGPoint::new(sw.origin.x + 2.0, sw.origin.y + 2.0),
            CGSize::new(10.0, 10.0),
        ));
        NSColor::whiteColor().setFill();
        knob.fill();
    }
    if show_separator {
        NSBezierPath::fillRect(CGRect::new(
            CGPoint::new(10.0, y - 4.0),
            CGSize::new(width - 20.0, 1.0),
        ));
    }
}

// ---------------------------------------------------------------------------
// Content construction
// ---------------------------------------------------------------------------

fn build_view(st: &State, controller: Option<&SetupController>) -> Retained<NSVisualEffectView> {
    let root = NSVisualEffectView::initWithFrame(
        NSVisualEffectView::alloc(mtm()),
        CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(WIDTH, HEIGHT)),
    );
    root.setMaterial(NSVisualEffectMaterial::HUDWindow);
    root.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    root.setState(NSVisualEffectState::Active);
    root.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(appearance) = NSAppearance::appearanceNamed(appearance_name(st.dark)) {
        root.setAppearance(Some(&appearance));
    }

    let main = stack(NSUserInterfaceLayoutOrientation::Vertical, 10.0, false);
    root.addSubview(&main);
    pin_edges(&main, &root, 24.0);

    let header = header_row(st);
    fixed_height(&header, 56.0);
    main.addArrangedSubview(&header);

    let dots = step_dots(st);
    fixed_height(&dots, 16.0);
    main.addArrangedSubview(&dots);
    activate(&[
        dots.trailingAnchor()
            .constraintEqualToAnchor_constant(&main.trailingAnchor(), -10.0),
    ]);

    let sep = hairline(NSColor::separatorColor());
    main.addArrangedSubview(&sep);

    let card = CardView::new();
    card.setTranslatesAutoresizingMaskIntoConstraints(false);
    fixed_height(&card, 400.0);
    main.addArrangedSubview(&card);
    activate(&[
        card.leadingAnchor()
            .constraintEqualToAnchor(&main.leadingAnchor()),
        card.trailingAnchor()
            .constraintEqualToAnchor(&main.trailingAnchor()),
    ]);

    let inner = if st.is_done() {
        final_card_content(st, controller)
    } else {
        permission_card_content(st, controller)
    };
    card.addSubview(&inner);
    pin_edges(&inner, &card, 18.0);

    let footer_text = if st.is_done() {
        "Setup complete"
    } else {
        "Checks automatically - no click needed"
    };
    let footer = label(
        footer_text,
        11.0,
        font_weight_regular(),
        &NSColor::tertiaryLabelColor(),
        true,
        1,
        500.0,
    );
    fixed_height(&footer, 16.0);
    main.addArrangedSubview(&footer);

    main.addArrangedSubview(&spacer());
    root.layoutSubtreeIfNeeded();
    root
}

fn header_row(st: &State) -> Retained<NSStackView> {
    let s = stack(NSUserInterfaceLayoutOrientation::Horizontal, 14.0, false);
    s.setAlignment(NSLayoutAttribute::CenterY);
    let icon = app_icon(&st.cfg);
    let url = bundle_path(&st.cfg).map(|p| NSURL::fileURLWithPath(&NSString::from_str(&p)));
    let icon_view = AppIconView::new(56.0, &icon, url);
    s.addArrangedSubview(&icon_view);

    let texts = stack(NSUserInterfaceLayoutOrientation::Vertical, 3.0, false);
    let name = label(
        st.cfg.name,
        22.0,
        font_weight_bold(),
        &NSColor::labelColor(),
        false,
        1,
        420.0,
    );
    fixed_height(&name, 28.0);
    let tagline = label(
        st.cfg.tagline,
        13.0,
        font_weight_regular(),
        &NSColor::secondaryLabelColor(),
        false,
        1,
        420.0,
    );
    fixed_height(&tagline, 18.0);
    texts.addArrangedSubview(&name);
    texts.addArrangedSubview(&tagline);
    s.addArrangedSubview(&texts);
    s.addArrangedSubview(&spacer());
    s
}

/// One leading flexible spacer pushes the dots to the right edge on every card,
/// light and dark. Two flexible spacers made Auto Layout pick either side.
fn step_dots(st: &State) -> Retained<NSStackView> {
    let s = stack(NSUserInterfaceLayoutOrientation::Horizontal, 10.0, false);
    s.setAlignment(NSLayoutAttribute::CenterY);
    let total = st.cfg.permissions.len().max(1);
    let accent = NSColor::controlAccentColor();
    let green = NSColor::systemGreenColor();
    let grey = NSColor::tertiaryLabelColor();
    for i in 0..total {
        let (symbol, color) = if st.status(i) == PermissionStatus::Granted {
            (CHECK_SYMBOL, &green)
        } else if st.skipped.contains(&i) || st.status(i).is_answered() {
            ("minus.circle", &grey)
        } else if i == st.current {
            ("circle.fill", &accent)
        } else {
            ("circle", &grey)
        };
        let dot = symbol_view(symbol, 13.0, color);
        s.addArrangedSubview(&dot);
    }
    let left = spacer();
    s.insertArrangedSubview_atIndex(&left, 0);
    s
}

fn permission_card_content(
    st: &State,
    controller: Option<&SetupController>,
) -> Retained<NSStackView> {
    let s = stack(NSUserInterfaceLayoutOrientation::Vertical, 8.0, true);
    let perm = &st.cfg.permissions[st.current];
    let status = st.status(st.current);
    let accent = NSColor::controlAccentColor();
    let green = NSColor::systemGreenColor();
    let title_color = if st.overlay || status.is_answered() {
        &NSColor::systemOrangeColor()
    } else {
        &accent
    };

    let big_symbol = symbol_view(perm.symbol(), 56.0, title_color);
    s.addArrangedSubview(&big_symbol);

    let title = label(
        perm.title(),
        20.0,
        font_weight_bold(),
        &NSColor::labelColor(),
        true,
        1,
        460.0,
    );
    fixed_height(&title, 26.0);
    s.addArrangedSubview(&title);

    let reason = label(
        permission_reason(&st.cfg, perm),
        13.0,
        font_weight_regular(),
        &NSColor::secondaryLabelColor(),
        true,
        2,
        460.0,
    );
    fixed_height(&reason, 32.0);
    s.addArrangedSubview(&reason);

    s.addArrangedSubview(&hairline(NSColor::separatorColor()));

    if perm.manual() {
        add_manual_action(&s, st, controller);
    } else {
        add_dialog_action(&s, st, perm, status, controller);
    }

    let skip = quiet_button(
        "Skip for now",
        12.0,
        &NSColor::secondaryLabelColor(),
        controller,
        Some(sel!(skipForNow)),
    );
    fixed_height(&skip, 20.0);
    s.addArrangedSubview(&skip);
    s.addArrangedSubview(&spacer());

    if st.overlay {
        let check = symbol_view(CHECK_SYMBOL, 72.0, &green);
        s.addSubview(&check);
        activate(&[
            check
                .centerXAnchor()
                .constraintEqualToAnchor(&s.centerXAnchor()),
            check
                .centerYAnchor()
                .constraintEqualToAnchor(&big_symbol.centerYAnchor()),
        ]);
    }
    s
}

fn add_manual_action(s: &NSStackView, st: &State, controller: Option<&SetupController>) {
    let row = stack(NSUserInterfaceLayoutOrientation::Horizontal, 14.0, true);
    row.setAlignment(NSLayoutAttribute::CenterY);
    let icon = app_icon(&st.cfg);
    let url = bundle_path(&st.cfg).map(|p| NSURL::fileURLWithPath(&NSString::from_str(&p)));
    let drag = AppIconView::new(68.0, &icon, url);
    row.addArrangedSubview(&drag);

    let arrow = symbol_view("arrow.right", 20.0, &NSColor::controlAccentColor());
    row.addArrangedSubview(&arrow);

    let list = SettingsListArt::new(
        252.0,
        90.0,
        st.cfg.permissions[st.current].title(),
        st.cfg.name,
    );
    row.addArrangedSubview(&list);
    fixed_height(&row, 96.0);
    s.addArrangedSubview(&row);

    let hint = format!(
        "Drag this icon into the list and turn the switch on. Or press + there and choose {}.",
        st.cfg.name
    );
    let hint_label = label(
        &hint,
        11.5,
        font_weight_regular(),
        &NSColor::secondaryLabelColor(),
        true,
        2,
        460.0,
    );
    fixed_height(&hint_label, 32.0);
    s.addArrangedSubview(&hint_label);

    let open = quiet_button(
        "Open Settings",
        12.0,
        &NSColor::controlAccentColor(),
        controller,
        Some(sel!(openSettings)),
    );
    fixed_height(&open, 22.0);
    s.addArrangedSubview(&open);
}

fn add_dialog_action(
    s: &NSStackView,
    st: &State,
    perm: &Permission,
    status: PermissionStatus,
    controller: Option<&SetupController>,
) {
    if let Permission::Automation(targets) = perm {
        if let Some((_, (name, bundle_id))) =
            installed_automation_target(targets, st.automation_idx)
        {
            let target_row = stack(NSUserInterfaceLayoutOrientation::Horizontal, 8.0, false);
            target_row.setAlignment(NSLayoutAttribute::CenterY);
            let (icon, display_name) = target_info(name, bundle_id);
            let img = NSImageView::imageViewWithImage(&icon, mtm());
            img.setTranslatesAutoresizingMaskIntoConstraints(false);
            img.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            fixed_size(&img, 28.0, 28.0);
            target_row.addArrangedSubview(&img);
            let caption = label(
                &format!("{}  -  {}", display_name, perm.action_hint()),
                12.0,
                font_weight_regular(),
                &NSColor::labelColor(),
                false,
                1,
                330.0,
            );
            fixed_height(&caption, 20.0);
            target_row.addArrangedSubview(&caption);
            fixed_height(&target_row, 30.0);
            s.addArrangedSubview(&target_row);
        }
    }

    let hint = crate::permissions::status_hint(perm, status);
    let status_label = label(
        hint,
        11.5,
        font_weight_regular(),
        &NSColor::secondaryLabelColor(),
        true,
        2,
        460.0,
    );
    fixed_height(&status_label, 32.0);
    s.addArrangedSubview(&status_label);

    let open = quiet_button(
        "Open Settings",
        12.0,
        &NSColor::controlAccentColor(),
        controller,
        Some(sel!(openSettings)),
    );
    fixed_height(&open, 22.0);
    s.addArrangedSubview(&open);
    s.addArrangedSubview(&spacer());
}

/// Pure decision for the final card of the window.
#[derive(Debug, PartialEq, Eq)]
enum FinalCard {
    Finishing,
    Ready { auto_close: bool, skipped: usize },
    Problem(String),
    /// The background activity is off (by the owner's switch or in System Settings).
    SwitchedOff { system: bool },
}

fn final_card(
    problem: Option<&str>,
    calm: bool,
    auto_close: bool,
    skipped: usize,
    background: LoginState,
) -> FinalCard {
    if background != LoginState::Enabled {
        return FinalCard::SwitchedOff {
            system: background == LoginState::RequiresApproval,
        };
    }
    match problem {
        Some(_) if calm => FinalCard::Finishing,
        Some(p) => FinalCard::Problem(p.to_string()),
        None => FinalCard::Ready { auto_close, skipped },
    }
}

fn final_title(card: &FinalCard) -> String {
    match card {
        FinalCard::Finishing => "Finishing setup".to_string(),
        FinalCard::Problem(_) => "Not ready yet".to_string(),
        FinalCard::SwitchedOff { system: true } => "Switched off in System Settings".to_string(),
        FinalCard::SwitchedOff { .. } => "Switched off".to_string(),
        FinalCard::Ready {
            auto_close: true, ..
        } => "Everything is ready. This window closes by itself.".to_string(),
        FinalCard::Ready {
            auto_close: false,
            skipped: 0,
        } => "Everything is ready".to_string(),
        FinalCard::Ready { skipped, .. } => format!("Ready, {skipped} skipped"),
    }
}

fn should_auto_close(card: &FinalCard) -> bool {
    matches!(card, FinalCard::Ready { auto_close: true, .. })
}

fn permission_reason(cfg: &SetupConfig, perm: &Permission) -> &'static str {
    match perm {
        Permission::FullDisk => cfg.fulldisk_reason.unwrap_or(NEUTRAL_FULLDISK_REASON),
        _ => perm.reason(),
    }
}

fn final_card_content(
    st: &State,
    controller: Option<&SetupController>,
) -> Retained<NSStackView> {
    let s = stack(NSUserInterfaceLayoutOrientation::Vertical, 6.0, true);
    let green = NSColor::systemGreenColor();
    let problem = (st.cfg.service_problem)();
    let background = (st.cfg.background_status)();
    let card = final_card(
        problem.as_deref(),
        st.calm(),
        st.auto_close(),
        st.skipped.len(),
        background,
    );
    let check = match card {
        FinalCard::Finishing => symbol_view(CHECK_SYMBOL, 28.0, &NSColor::controlAccentColor()),
        FinalCard::Problem(_) => {
            symbol_view("exclamationmark.triangle.fill", 28.0, &NSColor::systemOrangeColor())
        }
        FinalCard::SwitchedOff { system: true } => {
            symbol_view("pause.circle.fill", 28.0, &NSColor::systemOrangeColor())
        }
        FinalCard::SwitchedOff { .. } => {
            symbol_view("pause.circle.fill", 28.0, &NSColor::secondaryLabelColor())
        }
        _ => symbol_view(CHECK_SYMBOL, 28.0, &green),
    };
    s.addArrangedSubview(&check);
    let title_text = final_title(&card);
    let two_lines = title_text.len() > 40;
    let title = label(
        &title_text,
        19.0,
        font_weight_bold(),
        &NSColor::labelColor(),
        true,
        if two_lines { 2 } else { 1 },
        460.0,
    );
    fixed_height(&title, if two_lines { 44.0 } else { 22.0 });
    s.addArrangedSubview(&title);

    let sub_text = match card {
        FinalCard::SwitchedOff { .. } => st.cfg.off_text.unwrap_or(OFF_TEXT),
        _ => st.cfg.ready_text.unwrap_or(NEUTRAL_READY_TEXT),
    };
    let sub = label(
        sub_text,
        10.5,
        font_weight_regular(),
        &NSColor::secondaryLabelColor(),
        true,
        2,
        460.0,
    );
    fixed_height(&sub, 26.0);
    s.addArrangedSubview(&sub);

    match card {
        FinalCard::Finishing | FinalCard::SwitchedOff { .. } => {}
        FinalCard::Ready { .. } => {
            let ok = label(
                "Background service is running",
                11.0,
                font_weight_semibold(),
                &green,
                true,
                1,
                460.0,
            );
            fixed_height(&ok, 16.0);
            s.addArrangedSubview(&ok);
        }
        FinalCard::Problem(problem) => {
            let bad = label(
                &problem,
                10.5,
                font_weight_regular(),
                &NSColor::systemRedColor(),
                true,
                2,
                460.0,
            );
            fixed_height(&bad, 26.0);
            s.addArrangedSubview(&bad);
            let retry = quiet_button(
                "Check again",
                11.5,
                &NSColor::controlAccentColor(),
                controller,
                Some(sel!(retryService)),
            );
            fixed_height(&retry, 16.0);
            s.addArrangedSubview(&retry);
        }
    }

    if let Some(addr) = st.cfg.address.as_deref() {
        let row = stack(NSUserInterfaceLayoutOrientation::Horizontal, 8.0, false);
        row.setAlignment(NSLayoutAttribute::CenterY);
        let mono = NSFont::monospacedSystemFontOfSize_weight(11.5, font_weight_regular());
        let addr_field = NSTextField::labelWithString(&NSString::from_str(addr), mtm());
        addr_field.setTranslatesAutoresizingMaskIntoConstraints(false);
        addr_field.setFont(Some(&mono));
        addr_field.setTextColor(Some(&NSColor::labelColor()));
        addr_field.setDrawsBackground(false);
        addr_field.setEditable(false);
        addr_field.setSelectable(true);
        set_line_break(&addr_field, NSLineBreakMode::ByTruncatingMiddle);
        fixed_height(&addr_field, 18.0);
        row.addArrangedSubview(&addr_field);

        let copy = quiet_button(
            "Copy",
            11.5,
            &NSColor::controlAccentColor(),
            controller,
            Some(sel!(copyAddress)),
        );
        fixed_height(&copy, 18.0);
        row.addArrangedSubview(&copy);
        fixed_height(&row, 20.0);
        s.addArrangedSubview(&row);
    }

    let block = background_block(st, controller);
    s.addArrangedSubview(&block);
    activate(&[
        block.leadingAnchor().constraintEqualToAnchor(&s.leadingAnchor()),
        block.trailingAnchor().constraintEqualToAnchor(&s.trailingAnchor()),
    ]);

    if let Some(err) = st.background_error.as_deref() {
        let err_label = label(
            err,
            10.5,
            font_weight_regular(),
            &NSColor::systemRedColor(),
            false,
            1,
            460.0,
        );
        fixed_height(&err_label, 14.0);
        s.addArrangedSubview(&err_label);
    }

    s.addArrangedSubview(&open_at_login_row(st));

    if !st.skipped.is_empty() {
        let review = quiet_button(
            &format!("Review {} skipped", st.skipped.len()),
            11.5,
            &NSColor::controlAccentColor(),
            controller,
            Some(sel!(reviewSkipped)),
        );
        fixed_height(&review, 16.0);
        s.addArrangedSubview(&review);
    }

    s.addArrangedSubview(&hairline(NSColor::separatorColor()));

    let n = st.cfg.permissions.len().max(1);
    let row_h = ((100.0 - (n - 1) as f64) / n as f64).clamp(8.0, 12.0);
    let list = stack(NSUserInterfaceLayoutOrientation::Vertical, 1.0, false);
    for (i, perm) in st.cfg.permissions.iter().enumerate() {
        let granted = st.status(i) == PermissionStatus::Granted && !st.skipped.contains(&i);
        let (symbol, color, text_color) = if granted {
            (CHECK_SYMBOL, green.clone(), NSColor::labelColor())
        } else {
            (
                "circle",
                NSColor::tertiaryLabelColor(),
                NSColor::secondaryLabelColor(),
            )
        };
        let row = stack(NSUserInterfaceLayoutOrientation::Horizontal, 6.0, false);
        row.setAlignment(NSLayoutAttribute::CenterY);
        let check_view = symbol_view(symbol, row_h - 1.0, &color);
        row.addArrangedSubview(&check_view);
        let name = label(
            perm.title(),
            (row_h - 2.0).max(9.0),
            font_weight_regular(),
            &text_color,
            false,
            1,
            400.0,
        );
        fixed_height(&name, row_h);
        row.addArrangedSubview(&name);
        fixed_height(&row, row_h);
        list.addArrangedSubview(&row);
    }
    fixed_height(&list, (n as f64) * row_h + ((n - 1) as f64));
    s.addArrangedSubview(&list);

    let done = quiet_button(
        "Done",
        13.0,
        &NSColor::controlAccentColor(),
        controller,
        Some(sel!(done)),
    );
    fixed_height(&done, 20.0);
    s.addArrangedSubview(&done);
    s.addArrangedSubview(&spacer());
    s
}

/// The switch row: the background activity's name and its switch.
fn background_switch_row(
    st: &State,
    controller: Option<&SetupController>,
) -> Retained<NSStackView> {
    let row = stack(NSUserInterfaceLayoutOrientation::Horizontal, 8.0, false);
    row.setAlignment(NSLayoutAttribute::CenterY);
    let name = label(
        (st.cfg.background_name)(),
        12.0,
        font_weight_regular(),
        &NSColor::labelColor(),
        false,
        1,
        300.0,
    );
    fixed_height(&name, 20.0);
    row.addArrangedSubview(&name);
    row.addArrangedSubview(&spacer());

    let status = (st.cfg.background_status)();
    let sw = NSSwitch::new(mtm());
    sw.setTranslatesAutoresizingMaskIntoConstraints(false);
    sw.setState(if status == LoginState::Enabled {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    sw.setEnabled(status != LoginState::Unsupported && st.background_busy.is_none());
    if let Some(c) = controller {
        unsafe {
            sw.setTarget(Some(&*c));
            sw.setAction(Some(sel!(backgroundChanged:)));
        }
    }
    row.addArrangedSubview(&sw);
    fixed_height(&row, 20.0);
    row
}

/// The switch row and its small line. The line starts under the activity's
/// name, left-aligned with it, not centered in the card.
fn background_block(
    st: &State,
    controller: Option<&SetupController>,
) -> Retained<NSStackView> {
    let block = stack(NSUserInterfaceLayoutOrientation::Vertical, 2.0, false);
    let row = background_switch_row(st, controller);
    fixed_height(&row, 20.0);
    block.addArrangedSubview(&row);
    let detail = label(
        &background_detail_text(st),
        10.5,
        font_weight_regular(),
        &NSColor::secondaryLabelColor(),
        false,
        2,
        460.0,
    );
    fixed_height(&detail, 26.0);
    block.addArrangedSubview(&detail);
    activate(&[
        row.leadingAnchor().constraintEqualToAnchor(&block.leadingAnchor()),
        row.trailingAnchor().constraintEqualToAnchor(&block.trailingAnchor()),
    ]);
    block
}

/// One small secondary line that says what the switch does right now.
fn background_detail_text(st: &State) -> String {
    if let Some(target) = st.background_busy {
        return if target {
            "Turning on...".to_string()
        } else {
            "Turning off...".to_string()
        };
    }
    match (st.cfg.background_status)() {
        LoginState::Enabled => st.cfg.on_text.unwrap_or(ON_TEXT).to_string(),
        // The title already says why it is off; keep the line short.
        _ => "Off".to_string(),
    }
}

/// Second line without a control: Open at Login and whether the app is there.
fn open_at_login_row(st: &State) -> Retained<NSStackView> {
    let row = stack(NSUserInterfaceLayoutOrientation::Horizontal, 8.0, false);
    row.setAlignment(NSLayoutAttribute::CenterY);
    let left = label(
        "Open at Login",
        11.0,
        font_weight_regular(),
        &NSColor::labelColor(),
        false,
        1,
        300.0,
    );
    fixed_height(&left, 16.0);
    row.addArrangedSubview(&left);
    row.addArrangedSubview(&spacer());
    let (text, color) = if (st.cfg.open_at_login)() {
        ("Added", NSColor::labelColor())
    } else {
        ("Not in the list", NSColor::secondaryLabelColor())
    };
    let right = label(text, 11.0, font_weight_regular(), &color, true, 1, 200.0);
    fixed_height(&right, 16.0);
    row.addArrangedSubview(&right);
    fixed_height(&row, 16.0);
    row
}

// ---------------------------------------------------------------------------
// Controller state machine
// ---------------------------------------------------------------------------

define_class!(
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Option<Retained<SetupController>>>]
    struct PermissionWindow;

    impl PermissionWindow {
        #[unsafe(method_id(initWithContentRect:styleMask:backing:defer:))]
        fn __init_with_content_rect(
            this: Allocated<Self>,
            rect: NSRect,
            mask: NSWindowStyleMask,
            backing: NSBackingStoreType,
            defer: bool,
        ) -> Option<Retained<Self>> {
            unsafe {
                msg_send![
                    super(this.set_ivars(RefCell::new(None))),
                    initWithContentRect: rect,
                    styleMask: mask,
                    backing: backing,
                    defer: defer
                ]
            }
        }

        #[unsafe(method(keyDown:))]
        fn __key_down(&self, event: &NSEvent) {
            let cmd = event.modifierFlags().contains(NSEventModifierFlags::Command);
            let code = event.keyCode();
            if code == 53 || (cmd && (code == 12 || code == 13)) {
                if let Some(controller) = self.ivars().borrow().as_ref().cloned() {
                    controller_done(&controller);
                }
                return;
            }
            unsafe { msg_send![super(self), keyDown: event] }
        }
    }

    unsafe impl NSObjectProtocol for PermissionWindow {}
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<State>]
    struct SetupController;

    impl SetupController {
        #[unsafe(method(tick))]
        fn __tick(&self) {
            controller_tick(self);
        }

        #[unsafe(method(advanceNow))]
        fn __advance_now(&self) {
            controller_advance(self);
        }

        #[unsafe(method(skipForNow))]
        fn __skip_for_now(&self) {
            controller_skip(self);
        }

        #[unsafe(method(openSettings))]
        fn __open_settings(&self) {
            controller_open_settings(self);
        }

        #[unsafe(method(copyAddress))]
        fn __copy_address(&self) {
            controller_copy_address(self);
        }

        #[unsafe(method(backgroundChanged:))]
        fn __background_changed(&self, sender: &NSSwitch) {
            controller_background_changed(self, sender);
        }

        #[unsafe(method(backgroundPoll))]
        fn __background_poll(&self) {
            controller_background_poll(self);
        }

        #[unsafe(method(loginPoll))]
        fn __login_poll(&self) {
            controller_login_poll(self);
        }

        #[unsafe(method(reviewSkipped))]
        fn __review_skipped(&self) {
            controller_review_skipped(self);
        }

        #[unsafe(method(retryService))]
        fn __retry_service(&self) {
            let check = self.ivars().borrow().cfg.service_check;
            check(true);
            self.rebuild();
        }

        #[unsafe(method(done))]
        fn __done(&self) {
            controller_done(self);
        }

        #[unsafe(method(closeNow))]
        fn __close_now(&self) {
            controller_done(self);
        }
    }

    unsafe impl NSObjectProtocol for SetupController {}
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<SetupController>]
    struct AppDelegate;

    impl AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn __did_finish_launching(&self, _notification: &NSNotification) {
            controller_start(&self.ivars());
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn __should_terminate(&self, _sender: &objc2_app_kit::NSApplication) -> bool {
            true
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn __will_terminate(&self, _notification: &NSNotification) {
            controller_cleanup_on_exit(&self.ivars());
        }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn __should_handle_reopen(
            &self,
            _sender: &objc2_app_kit::NSApplication,
            _has_visible_windows: bool,
        ) -> bool {
            self.ivars().handle_reopen()
        }
    }

    unsafe impl NSObjectProtocol for AppDelegate {}
    unsafe impl NSApplicationDelegate for AppDelegate {}
);

impl AppDelegate {
    fn create(controller: Retained<SetupController>) -> Retained<Self> {
        let this = Self::alloc(mtm()).set_ivars(controller);
        let obj: Retained<Self> = unsafe { msg_send![super(this), init] };
        obj
    }
}

impl SetupController {
    fn create(cfg: SetupConfig) -> Retained<Self> {
        let state = State::live(cfg);
        let this = Self::alloc(mtm()).set_ivars(RefCell::new(state));
        let obj: Retained<Self> = unsafe { msg_send![super(this), init] };
        obj.build_window();
        obj
    }

    fn build_window(&self) {
        let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(WIDTH, HEIGHT));
        let mask = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::FullSizeContentView;
        let window: Retained<PermissionWindow> = unsafe {
            msg_send![
                PermissionWindow::alloc(mtm()),
                initWithContentRect: rect,
                styleMask: mask,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        *window.ivars().borrow_mut() = Some(self.retain());
        window.setTitle(&NSString::from_str(self.ivars().borrow().cfg.name));
        window.setTitlebarAppearsTransparent(true);
        window.setMovableByWindowBackground(true);
        window.setLevel(NSFloatingWindowLevel);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setOpaque(false);
        window.setHasShadow(true);
        window.center();

        let dark = self.ivars().borrow().dark;
        if let Some(appearance) = NSAppearance::appearanceNamed(appearance_name(dark)) {
            window.setAppearance(Some(&appearance));
        }
        let view = build_view(&*self.ivars().borrow(), Some(self));
        window.setContentView(Some(&view));
        let mut st = self.ivars().borrow_mut();
        st.root = Some(view);
        st.window = Some(window.into_super());
    }

    fn window(&self) -> Retained<NSWindow> {
        self.ivars()
            .borrow()
            .window
            .as_ref()
            .expect("window")
            .clone()
    }

    fn handle_reopen(&self) -> bool {
        // The person opened the app while a login start waited: show it now.
        self.cancel_login_wait();
        let check = self.ivars().borrow().cfg.service_check;
        check(true);
        let window = self.window();
        window.deminiaturize(None);
        activate_app();
        window.orderFrontRegardless();
        true
    }

    fn activate(&self) {
        {
            let mut st = self.ivars().borrow_mut();
            if !st.fd_child_granted && fresh_fulldisk_allowed(&st.cfg) {
                st.fd_child_granted = true;
                st.on_grant_called = true;
                st.memory.unskip("fulldisk");
                st.current = (0..st.cfg.permissions.len())
                    .find(|&i| st.status(i) != PermissionStatus::Granted)
                    .unwrap_or(st.cfg.permissions.len());
                let name = st.cfg.name;
                crate::permissions::save_memory(name, &st.memory);
                let on_grant = st.cfg.on_grant;
                drop(st);
                on_grant();
            }
        }
        self.rebuild();
        let window = self.window();
        window.orderFrontRegardless();
        window.makeKeyAndOrderFront(None);
        activate_app();
        window.makeKeyAndOrderFront(None);
        self.start_polling();
        self.enter_card();
    }

    fn start_polling(&self) {
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                1.0,
                &**self as &AnyObject,
                sel!(tick),
                None,
                true,
            )
        };
        self.ivars().borrow_mut().timer = Some(timer);
    }

    /// Polls the worker that turns the background activity on or off.
    fn start_background_poll(&self) {
        if self.ivars().borrow().background_timer.is_some() {
            return;
        }
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.25,
                &**self as &AnyObject,
                sel!(backgroundPoll),
                None,
                true,
            )
        };
        self.ivars().borrow_mut().background_timer = Some(timer);
    }

    /// Asks the program once a second on a worker thread whether a login start
    /// may end, wait or show the window; a main-thread timer acts on the answer.
    fn start_login_wait(&self, ask: fn() -> LoginStart) {
        let (decision, cancel) = {
            let st = self.ivars().borrow();
            (st.login_decision.clone(), st.login_cancel.clone())
        };
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(FINISHING_SECS);
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let next = match ask() {
                    LoginStart::Wait if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                    LoginStart::Wait => LoginStart::Show,
                    decided => decided,
                };
                if let Ok(mut slot) = decision.lock() {
                    *slot = Some(next);
                }
                return;
            }
        });
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.2,
                &**self as &AnyObject,
                sel!(loginPoll),
                None,
                true,
            )
        };
        self.ivars().borrow_mut().login_timer = Some(timer);
    }

    fn cancel_login_wait(&self) {
        let mut st = self.ivars().borrow_mut();
        if let Some(t) = st.login_timer.take() {
            t.invalidate();
        }
        st.login_cancel.store(true, Ordering::Relaxed);
    }

    fn rebuild(&self) {
        let (view, key) = {
            let st = self.ivars().borrow();
            (build_view(&*st, Some(self)), st.view_key())
        };
        let window = self.window();
        window.setContentView(Some(&view));
        {
            let mut st = self.ivars().borrow_mut();
            st.root = Some(view);
            st.view_key = key;
            self.maybe_schedule_close(&mut st);
        }
    }

    /// Once a good final card is shown for an install or an in-window grant,
    /// end the process 8 s later so the owner never has to close the window.
    fn maybe_schedule_close(&self, st: &mut State) {
        if st.close_timer.is_some() || !st.is_done() {
            return;
        }
        let problem = (st.cfg.service_problem)();
        let card = final_card(
            problem.as_deref(),
            st.calm(),
            st.auto_close(),
            st.skipped.len(),
            (st.cfg.background_status)(),
        );
        if !should_auto_close(&card) {
            return;
        }
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                AUTO_CLOSE_SECS,
                &**self as &AnyObject,
                sel!(closeNow),
                None,
                false,
            )
        };
        st.close_timer = Some(timer);
    }

    fn note_settings_before_open(&self) {
        let mut st = self.ivars().borrow_mut();
        if st.settings_checked {
            return;
        }
        st.settings_checked = true;
        st.settings_started_by_us = !crate::permissions::settings_running();
    }

    fn open_refusal_settings(&self) {
        let current = self.ivars().borrow().current;
        let already = self.ivars().borrow().opened_settings_for == Some(current);
        if already {
            return;
        }
        self.ivars().borrow_mut().opened_settings_for = Some(current);
        let Some(perm) = self.ivars().borrow().cfg.permissions.get(current).cloned() else {
            return;
        };
        self.note_settings_before_open();
        open_permission_settings(&perm);
        self.position_beside_settings();
        activate_app();
        self.window().orderFrontRegardless();
    }

    fn enter_card(&self) {
        let (current, active) = {
            let st = self.ivars().borrow();
            (st.current, st.window.is_some() && st.timer.is_some())
        };
        if !active {
            return;
        }
        let Some(perm) = self
            .ivars()
            .borrow()
            .cfg
            .permissions
            .get(current)
            .cloned()
        else {
            self.finish_all();
            return;
        };
        self.rebuild();
        let status = {
            let st = self.ivars().borrow();
            st.status(current)
        };
        if perm.manual() {
            if status.is_answered() {
                self.open_refusal_settings();
                return;
            }
            let already_opened = self.ivars().borrow().opened_settings_for == Some(current);
            self.ivars().borrow_mut().opened_settings_for = Some(current);
            if !already_opened {
                self.note_settings_before_open();
                open_permission_settings(&perm);
                self.position_beside_settings();
                activate_app();
                self.window().orderFrontRegardless();
            }
        } else if let Permission::Automation(ref targets) = perm {
            if status.is_answered() {
                self.open_refusal_settings();
                return;
            }
            self.start_next_automation(targets);
        } else if status == PermissionStatus::NotAsked {
            let already_asked = self.ivars().borrow().asked_for == Some(current);
            if !already_asked {
                let asked_at = self.ivars().borrow().tick_count;
                {
                    let mut st = self.ivars().borrow_mut();
                    st.asked_for = Some(current);
                    st.dialog_asked_at = Some(asked_at);
                }
                let _ = crate::permissions::ask(&perm);
            }
        } else if status.is_answered() {
            self.open_refusal_settings();
        }
    }

    /// Ask one installed Automation target at a time.
    fn start_next_automation(&self, targets: &[(&'static str, &'static str)]) {
        let installed: Vec<usize> = targets
            .iter()
            .enumerate()
            .filter(|(_, (_, id))| crate::permissions::is_installed(id))
            .map(|(i, _)| i)
            .collect();
        let (start, mut refused) = {
            let st = self.ivars().borrow();
            let start = installed
                .iter()
                .position(|&i| i >= st.automation_idx)
                .unwrap_or(0);
            (start, st.automation_refusals.clone())
        };
        for k in 0..installed.len() {
            let idx = installed[(start + k) % installed.len()];
            let (name, bundle_id) = targets[idx];
            match crate::permissions::automation_status(bundle_id, false) {
                PermissionStatus::Granted => {
                    self.remember_automation(bundle_id, AutomationAnswer::Granted);
                    continue;
                }
                PermissionStatus::Denied => {
                    self.remember_automation(bundle_id, AutomationAnswer::Denied);
                    if !refused.contains(&name.to_string()) {
                        refused.push(name.to_string());
                    }
                    self.ivars().borrow_mut().automation_refusals = refused.clone();
                    continue;
                }
                PermissionStatus::Unavailable
                | PermissionStatus::Restricted
                | PermissionStatus::Limited
                | PermissionStatus::WriteOnly => continue,
                PermissionStatus::Closed | PermissionStatus::NotAsked => {
                    let pid = crate::permissions::ensure_target_running(bundle_id);
                    let rx = crate::permissions::ask_automation_async(bundle_id);
                    let mut st = self.ivars().borrow_mut();
                    st.automation_idx = idx;
                    st.automation_pid = pid;
                    st.automation_rx = Some(rx);
                    st.automation_refusals = refused;
                    drop(st);
                    self.rebuild();
                    return;
                }
            }
        }
        // Nothing left to ask: refused targets do not block the next card.
        let mut st = self.ivars().borrow_mut();
        let status = crate::permissions::automation_card_status(targets, &st.memory);
        if status != PermissionStatus::Granted {
            for (_, id) in targets {
                if st.memory.automation_answer(id) == Some(AutomationAnswer::Denied) {
                    st.memory.mark_skipped("automation");
                    let current = st.current;
                    if !st.skipped.contains(&current) {
                        st.skipped.push(current);
                    }
                    let name = st.cfg.name;
                    crate::permissions::save_memory(name, &st.memory);
                    break;
                }
            }
        } else {
            st.memory.unskip("automation");
            let name = st.cfg.name;
            crate::permissions::save_memory(name, &st.memory);
        }
        drop(st);
        self.advance_now();
    }

    fn remember_automation(&self, bundle_id: &str, answer: AutomationAnswer) {
        let mut st = self.ivars().borrow_mut();
        st.memory.set_automation_answer(bundle_id, answer);
        if answer == AutomationAnswer::Granted {
            st.note_grant();
        }
        let name = st.cfg.name;
        crate::permissions::save_memory(name, &st.memory);
    }

    fn poll_automation_result(&self) -> bool {
        let result = {
            let st = self.ivars().borrow();
            st.automation_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok())
        };
        let Some(result) = result else {
            return false;
        };
        self.cleanup_target_now();
        let targets = {
            let mut st = self.ivars().borrow_mut();
            st.automation_rx = None;
            let answer = match result.status {
                PermissionStatus::Granted => Some(AutomationAnswer::Granted),
                PermissionStatus::Denied => Some(AutomationAnswer::Denied),
                _ => {
                    st.automation_retries += 1;
                    None
                }
            };
            if let Some(answer) = answer {
                st.memory.set_automation_answer(&result.bundle_id, answer);
                let name = st.cfg.name;
                crate::permissions::save_memory(name, &st.memory);
            }
            if answer == Some(AutomationAnswer::Denied) {
                let display = st.cfg.permissions.get(st.current).and_then(|p| {
                    if let Permission::Automation(targets) = p {
                        targets
                            .iter()
                            .find(|(_, id)| *id == result.bundle_id)
                            .map(|(name, _)| name.to_string())
                    } else {
                        None
                    }
                });
                if let Some(display) = display {
                    if !st.automation_refusals.contains(&display) {
                        st.automation_refusals.push(display);
                    }
                }
            }
            let targets = match st.cfg.permissions.get(st.current) {
                Some(Permission::Automation(t)) => t.clone(),
                _ => Vec::new(),
            };
            st.automation_idx = (idx_of(&targets, &result.bundle_id) + 1) % targets.len().max(1);
            targets
        };
        self.rebuild();
        if targets.is_empty() || self.ivars().borrow().automation_retries > 3 {
            self.advance_now();
        } else {
            self.start_next_automation(&targets);
        }
        true
    }

    /// Notice a later grant made in System Settings while a target was closed.
    fn recheck_refused_automation(&self) {
        let targets = {
            let st = self.ivars().borrow();
            match st.cfg.permissions.get(st.current) {
                Some(Permission::Automation(t)) => t.clone(),
                _ => return,
            }
        };
        for (_, bundle_id) in targets {
            let denied = self
                .ivars()
                .borrow()
                .memory
                .automation_answer(bundle_id)
                == Some(AutomationAnswer::Denied);
            if !denied || !crate::permissions::is_installed(bundle_id) {
                continue;
            }
            let pid = crate::permissions::ensure_target_running(bundle_id);
            let current = crate::permissions::automation_status(bundle_id, false);
            if let Some(pid) = pid {
                crate::permissions::terminate_target(pid);
            }
            if current == PermissionStatus::Granted {
                self.remember_automation(bundle_id, AutomationAnswer::Granted);
                {
                    let mut st = self.ivars().borrow_mut();
                    st.memory.unskip("automation");
                    let current = st.current;
                    st.skipped.retain(|&i| i != current);
                    let name = st.cfg.name;
                    crate::permissions::save_memory(name, &st.memory);
                }
                self.rebuild();
            }
        }
    }

    fn cleanup_target_now(&self) {
        let pid = self.ivars().borrow_mut().automation_pid.take();
        if let Some(pid) = pid {
            crate::permissions::terminate_target(pid);
        }
    }

    fn close_settings_if_ours(&self) {
        let ours = self.ivars().borrow().settings_started_by_us;
        if ours {
            crate::permissions::close_settings_if_opened();
        }
    }

    fn finish_all(&self) {
        // Keep the 1 s tick alive: controller_tick polls service_problem on the
        // final card until the service sees the new Full Disk Access grant.
        self.cleanup_target_now();
        self.close_settings_if_ours();
        self.rebuild();
    }

    fn advance_now(&self) {
        let next = {
            let mut st = self.ivars().borrow_mut();
            if let Some(t) = st.advance_timer.take() {
                t.invalidate();
            }
            let statuses: Vec<PermissionStatus> =
                (0..st.cfg.permissions.len()).map(|i| st.status(i)).collect();
            let next = next_unanswered_card(st.current + 1, &statuses, &st.skipped);
            st.overlay = false;
            st.advancing = false;
            st.asked_for = None;
            st.dialog_asked_at = None;
            st.opened_settings_for = None;
            st.automation_idx = 0;
            st.automation_rx = None;
            st.automation_refusals.clear();
            st.automation_retries = 0;
            st.current = next.unwrap_or(st.cfg.permissions.len());
            next
        };
        self.cleanup_target_now();
        match next {
            Some(_) => self.enter_card(),
            None => self.finish_all(),
        }
    }

    fn position_beside_settings(&self) {
        let window = self.window();
        window.setLevel(NSFloatingWindowLevel);
        let Some(frame) = settings_window_frame() else {
            return;
        };
        let x = if frame.origin.x > WIDTH + 24.0 {
            frame.origin.x - WIDTH - 14.0
        } else {
            frame.origin.x + frame.size.width + 14.0
        };
        let y = frame.origin.y + (frame.size.height - HEIGHT) / 2.0;
        let placed = CGRect::new(CGPoint::new(x, y), CGSize::new(WIDTH, HEIGHT));
        window.setFrame_display(placed, true);
        window.setLevel(NSFloatingWindowLevel);
    }
}

/// First card from `from` onward that still needs the person: granted and
/// answered permissions are skipped so their cards are never shown again.
fn next_unanswered_card(
    from: usize,
    statuses: &[PermissionStatus],
    skipped: &[usize],
) -> Option<usize> {
    (from..statuses.len()).find(|&i| {
        !skipped.contains(&i)
            && statuses[i] != PermissionStatus::Granted
            && !statuses[i].is_answered()
    })
}

fn idx_of(targets: &[(&'static str, &'static str)], bundle_id: &str) -> usize {
    targets
        .iter()
        .position(|(_, id)| *id == bundle_id)
        .unwrap_or(0)
}

fn settings_window_frame() -> Option<CGRect> {
    let id = NSString::from_str("com.apple.systempreferences");
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&id);
    let pid = (0..apps.len())
        .find_map(|i| {
            let app = apps.objectAtIndex(i);
            let p = app.processIdentifier();
            (p > 0).then_some(p)
        })
        .unwrap_or(0);
    let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID)?;
    let arr: &NSArray<NSDictionary<NSString, AnyObject>> = unsafe {
        &*(&*list as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>)
    };
    let (pid_key, layer_key, bounds_key) = unsafe {
        (
            cf_string_as_ns(kCGWindowOwnerPID),
            cf_string_as_ns(kCGWindowLayer),
            cf_string_as_ns(kCGWindowBounds),
        )
    };
    for i in 0..arr.len() {
        let dict = arr.objectAtIndex(i);
        let owner = match dict.objectForKey(pid_key) {
            Some(o) => o
                .downcast_ref::<NSNumber>()
                .map(|n| n.intValue())
                .unwrap_or(0),
            None => 0,
        };
        if pid != 0 && owner != pid {
            continue;
        }
        let layer = match dict.objectForKey(layer_key) {
            Some(o) => o
                .downcast_ref::<NSNumber>()
                .map(|n| n.intValue())
                .unwrap_or(0),
            None => 0,
        };
        if layer != 0 {
            continue;
        }
        if let Some(bounds) = dict.objectForKey(bounds_key) {
            let b: &NSDictionary<NSString, AnyObject> = unsafe {
                &*(&*bounds as *const AnyObject as *const NSDictionary<NSString, AnyObject>)
            };
            let num = |key: &NSString| -> Option<f64> {
                match b.objectForKey(key) {
                    Some(o) => o.downcast_ref::<NSNumber>().map(|n| n.doubleValue()),
                    None => None,
                }
            };
            if let (Some(x), Some(y), Some(w), Some(h)) = (
                num(&NSString::from_str("X")),
                num(&NSString::from_str("Y")),
                num(&NSString::from_str("Width")),
                num(&NSString::from_str("Height")),
            ) {
                if w > 200.0 && h > 200.0 {
                    return Some(CGRect::new(CGPoint::new(x, y), CGSize::new(w, h)));
                }
            }
        }
        if pid != 0 && owner == pid {
            return None;
        }
    }
    None
}

fn cf_string_as_ns(s: &'static CFString) -> &'static NSString {
    unsafe { &*(s as *const CFString as *const NSString) }
}

fn open_permission_settings(perm: &Permission) {
    if !crate::permissions::open_settings(perm) {
        open_privacy_pane();
    }
}

fn open_privacy_pane() {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(PRIVACY_PANE)) {
        let _ = NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

fn controller_tick(controller: &SetupController) {
    let check = controller.ivars().borrow().cfg.service_check;
    check(false);
    {
        let mut st = controller.ivars().borrow_mut();
        st.tick_count += 1;
        if st.is_done() {
            // The service can need up to 10 s to notice a fresh Full Disk Access
            // grant; re-ask every 2 s while the final card is up and redraw it.
            if st.tick_count % 2 == 0 {
                let key = st.view_key();
                let changed = key != st.view_key;
                st.view_key = key;
                if changed {
                    drop(st);
                    controller.rebuild();
                }
            }
            return;
        }
        if st.advancing {
            return;
        }
        if !st.fd_child_granted && fresh_fulldisk_allowed(&st.cfg) {
            st.fd_child_granted = true;
            st.memory.unskip("fulldisk");
            st.note_grant();
            let name = st.cfg.name;
            crate::permissions::save_memory(name, &st.memory);
        }
    }
    let current = controller.ivars().borrow().current;
    let perm = controller
        .ivars()
        .borrow()
        .cfg
        .permissions
        .get(current)
        .cloned();
    let Some(perm) = perm else {
        controller.finish_all();
        return;
    };
    if matches!(perm, Permission::Automation(_)) {
        if controller.poll_automation_result() {
            return;
        }
        if controller.ivars().borrow().tick_count % 8 == 0 {
            controller.recheck_refused_automation();
        }
    }
    let status = {
        let st = controller.ivars().borrow();
        st.status(current)
    };
    if status == PermissionStatus::Granted {
        let on_grant = {
            let mut st = controller.ivars().borrow_mut();
            st.grant_current();
            if !st.on_grant_called {
                st.on_grant_called = true;
                Some(st.cfg.on_grant)
            } else {
                None
            }
        };
        if let Some(cb) = on_grant {
            cb();
        }
        controller.rebuild();
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.7,
                &**controller as &AnyObject,
                sel!(advanceNow),
                None,
                false,
            )
        };
        controller.ivars().borrow_mut().advance_timer = Some(timer);
    } else if status.is_answered() {
        controller.open_refusal_settings();
    }
    let (key, changed) = {
        let mut st = controller.ivars().borrow_mut();
        let key = st.view_key();
        let changed = key != st.view_key;
        st.view_key = key.clone();
        (key, changed)
    };
    let _ = key;
    if changed {
        controller.rebuild();
    }
}

impl State {
    fn grant_current(&mut self) {
        let idx = self.current;
        let key = self
            .cfg
            .permissions
            .get(idx)
            .map(crate::permissions::permission_key)
            .unwrap_or_default();
        self.memory.unskip(&key);
        self.skipped.retain(|&i| i != idx);
        if !self.overlay {
            self.overlay = true;
            self.advancing = true;
        }
        self.note_grant();
        let name = self.cfg.name;
        crate::permissions::save_memory(name, &self.memory);
    }
}

fn controller_advance(controller: &SetupController) {
    controller.advance_now();
}

fn controller_skip(controller: &SetupController) {
    let (current, total) = {
        let st = controller.ivars().borrow();
        (st.current, st.cfg.permissions.len())
    };
    if current >= total || controller.ivars().borrow().advancing {
        return;
    }
    {
        let mut st = controller.ivars().borrow_mut();
        if let Some(t) = st.advance_timer.take() {
            t.invalidate();
        }
        if let Some(key) = st.cfg.permissions.get(current).map(crate::permissions::permission_key) {
            st.memory.mark_skipped(&key);
            let name = st.cfg.name;
            crate::permissions::save_memory(name, &st.memory);
        }
        st.skipped.push(current);
        st.overlay = false;
        st.advancing = false;
    }
    controller.cleanup_target_now();
    controller.advance_now();
}

fn controller_open_settings(controller: &SetupController) {
    let perm = {
        let st = controller.ivars().borrow();
        st.cfg.permissions.get(st.current).cloned()
    };
    controller.note_settings_before_open();
    if let Some(perm) = perm {
        open_permission_settings(&perm);
    } else {
        open_privacy_pane();
    }
    controller.position_beside_settings();
    activate_app();
    controller.window().orderFrontRegardless();
}

fn controller_copy_address(controller: &SetupController) {
    let addr = controller.ivars().borrow().cfg.address.clone();
    if let Some(addr) = addr {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        pb.setString_forType(&NSString::from_str(&addr), unsafe { NSPasteboardTypeString });
    }
}

/// The switch turns the background activity on or off. The call can take
/// seconds, so it runs on a worker thread; the switch is disabled meanwhile and
/// a poll timer redraws the window when the answer is in.
fn controller_background_changed(controller: &SetupController, sender: &NSSwitch) {
    let enable = sender.state() == NSControlStateValueOn;
    let (set, slot) = {
        let st = controller.ivars().borrow();
        if st.background_busy.is_some() {
            return;
        }
        (st.cfg.set_background, st.background_slot.clone())
    };
    {
        let mut st = controller.ivars().borrow_mut();
        st.background_busy = Some(enable);
        st.background_error = None;
    }
    controller.start_background_poll();
    controller.rebuild();
    std::thread::spawn(move || {
        let result = set(enable);
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(result);
        }
    });
}

fn controller_background_poll(controller: &SetupController) {
    let result = controller
        .ivars()
        .borrow()
        .background_slot
        .lock()
        .ok()
        .and_then(|mut slot| slot.take());
    let Some(result) = result else {
        return;
    };
    {
        let mut st = controller.ivars().borrow_mut();
        st.background_busy = None;
        st.background_error = result.err();
        if let Some(t) = st.background_timer.take() {
            t.invalidate();
        }
    }
    controller.rebuild();
}

/// First thing after launch: a login start may end without a window, a normal
/// start shows the window.
fn controller_start(controller: &SetupController) {
    let at_login = controller.ivars().borrow().cfg.at_login;
    if let Some(ask) = at_login {
        if started_at_login() {
            controller.start_login_wait(ask);
            return;
        }
    }
    controller.activate();
}

fn controller_login_poll(controller: &SetupController) {
    let decision = controller
        .ivars()
        .borrow()
        .login_decision
        .lock()
        .ok()
        .and_then(|mut slot| slot.take());
    let Some(decision) = decision else {
        return;
    };
    controller.cancel_login_wait();
    match decision {
        LoginStart::Show => controller.activate(),
        LoginStart::Quit => {
            // Nothing happened in this session: do not record permission answers.
            controller.ivars().borrow_mut().finished = true;
            objc2_app_kit::NSApplication::sharedApplication(mtm()).terminate(None);
        }
        LoginStart::Wait => {}
    }
}

fn controller_review_skipped(controller: &SetupController) {
    let first = controller.ivars().borrow().skipped.first().copied();
    if let Some(idx) = first {
        let mut st = controller.ivars().borrow_mut();
        st.skipped.retain(|&i| i != idx);
        if let Some(key) = st.cfg.permissions.get(idx).map(crate::permissions::permission_key) {
            st.memory.unskip(&key);
            let name = st.cfg.name;
            crate::permissions::save_memory(name, &st.memory);
        }
        st.current = idx;
        st.overlay = false;
        st.advancing = false;
        st.asked_for = None;
        st.dialog_asked_at = None;
        st.opened_settings_for = None;
        st.automation_idx = 0;
    }
    controller.rebuild();
    controller.enter_card();
}

/// Clean up hidden targets, System Settings opened by us, timers and saved
/// answers on every path that ends the window session (Done, red button,
/// Cmd-W, Cmd-Q, Escape, quit from outside). Runs once, then calls `on_finish`.
fn controller_cleanup_on_exit(controller: &SetupController) {
    let on_finish = {
        let mut st = controller.ivars().borrow_mut();
        if st.finished {
            None
        } else {
            st.finished = true;
            if let Some(t) = st.timer.take() {
                t.invalidate();
            }
            if let Some(t) = st.advance_timer.take() {
                t.invalidate();
            }
            if let Some(t) = st.background_timer.take() {
                t.invalidate();
            }
            if let Some(t) = st.login_timer.take() {
                t.invalidate();
            }
            st.login_cancel.store(true, Ordering::Relaxed);
            let mut changed = false;
            for i in 0..st.cfg.permissions.len() {
                let status = st.status(i);
                let key = crate::permissions::permission_key(&st.cfg.permissions[i]);
                if remember_answer(&mut st.memory, &key, status) {
                    changed = true;
                }
            }
            if changed {
                let name = st.cfg.name;
                crate::permissions::save_memory(name, &st.memory);
            }
            Some(st.cfg.on_finish)
        }
    };
    controller.cleanup_target_now();
    controller.close_settings_if_ours();
    if let Some(cb) = on_finish {
        cb();
    }
}

fn controller_done(controller: &SetupController) {
    controller_cleanup_on_exit(controller);
    controller.window().close();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cfg() -> SetupConfig {
        SetupConfig {
            name: "Test App",
            tagline: "A short tagline",
            bundle_id: "com.example.testapp",
            address: Some("127.0.0.1:8765".to_string()),
            permissions: vec![
                Permission::FullDisk,
                Permission::Accessibility,
                Permission::Calendar,
                Permission::Automation(vec![("Terminal", "com.apple.Terminal")]),
            ],
            background_status: || LoginState::Disabled,
            set_background: |_| Ok(()),
            open_at_login: || false,
            background_name: || "Background App Activity",
            on_text: None,
            off_text: None,
            on_grant: || {},
            on_finish: || {},
            service_check: |_| {},
            service_problem: || None,
            fulldisk_reason: None,
            ready_text: None,
            close_when_ready: false,
            at_login: None,
        }
    }

    #[test]
    fn first_missing_never_asks() {
        let mut cfg = test_cfg();
        // Automation answers depend on remembered state and host TCC grants.
        cfg.permissions.retain(|p| !matches!(p, Permission::Automation(_)));
        let missing = first_missing(&cfg);
        let expected = cfg
            .permissions
            .iter()
            .position(|p| !crate::permissions::check(p));
        assert_eq!(missing, expected);
    }

    #[test]
    fn first_missing_empty_config_is_none() {
        let mut cfg = test_cfg();
        cfg.permissions.clear();
        assert_eq!(first_missing(&cfg), None);
    }

    #[test]
    fn refusals_and_unavailable_are_answers_but_not_asked_yet_is() {
        use PermissionStatus::*;
        for settled in [Granted, Unavailable, Denied, Restricted, Limited, WriteOnly] {
            assert!(is_settled(settled));
        }
        for unanswered in [NotAsked, Closed] {
            assert!(!is_settled(unanswered));
        }
        assert!(needed_from_statuses([NotAsked, Closed, Granted]));
        assert!(!needed_from_statuses([Granted, Unavailable]));
        assert!(!needed_from_statuses([Denied, Restricted, Limited, WriteOnly]));
        assert!(!needed_from_statuses([]));
    }

    #[test]
    fn refused_or_skipped_permissions_do_not_reopen_the_window() {
        let cfg = test_cfg();
        let mut mem = SetupMemory::default();
        for status in [
            PermissionStatus::Denied,
            PermissionStatus::Restricted,
            PermissionStatus::Limited,
            PermissionStatus::WriteOnly,
        ] {
            assert!(!needed_with_probe_and_memory(&cfg, &mem, |_, _| status));
        }
        assert!(needed_with_probe_and_memory(&cfg, &mem, |_, _| {
            PermissionStatus::NotAsked
        }));
        for perm in &cfg.permissions {
            mem.mark_skipped(&crate::permissions::permission_key(perm));
        }
        assert!(!needed_with_probe_and_memory(&cfg, &mem, |_, _| {
            PermissionStatus::NotAsked
        }));
        assert!(!needed_with_memory(&cfg, &mem, false));
    }

    #[test]
    fn an_unanswered_permission_still_opens_without_a_skip() {
        let cfg = test_cfg();
        let mem = SetupMemory::default();
        assert!(needed_with_probe_and_memory(&cfg, &mem, |_, _| {
            PermissionStatus::Granted
        }) == false);
        assert!(needed_with_probe_and_memory(&cfg, &mem, |p, _| {
            if p == &Permission::Calendar {
                PermissionStatus::NotAsked
            } else {
                PermissionStatus::Granted
            }
        }));
    }

    #[test]
    fn exit_cleanup_records_refusals_and_leaves_grants_open() {
        let cfg = test_cfg();
        let mut mem = SetupMemory::default();
        let fd_key = crate::permissions::permission_key(&Permission::FullDisk);
        let cal_key = crate::permissions::permission_key(&Permission::Calendar);
        assert!(!remember_answer(&mut mem, &fd_key, PermissionStatus::Granted));
        assert!(remember_answer(&mut mem, &cal_key, PermissionStatus::Denied));
        assert!(!remember_answer(&mut mem, &cal_key, PermissionStatus::Denied));
        assert!(!needed_with_probe_and_memory(&cfg, &mem, |p, _| {
            if p == &Permission::Calendar {
                PermissionStatus::Denied
            } else {
                PermissionStatus::Granted
            }
        }));
        assert!(mem.is_skipped(&cal_key));
        assert!(!mem.is_skipped(&fd_key));
    }

    #[test]
    fn child_fulldisk_grant_is_counted_without_relaunch() {
        assert_eq!(
            permission_status(&Permission::FullDisk, &SetupMemory::default(), true),
            PermissionStatus::Granted
        );
        assert_eq!(
            permission_status(&Permission::FullDisk, &SetupMemory::default(), false),
            crate::permissions::status(&Permission::FullDisk)
        );
    }

    #[test]
    fn final_card_states_and_titles() {
        let on = LoginState::Enabled;
        assert_eq!(
            final_card(Some("Waiting for Full Disk Access."), true, true, 0, on),
            FinalCard::Finishing
        );
        assert_eq!(
            final_title(&final_card(Some("x"), true, true, 0, on)),
            "Finishing setup"
        );
        assert_eq!(
            final_card(Some("Waiting for Full Disk Access."), false, true, 0, on),
            FinalCard::Problem("Waiting for Full Disk Access.".to_string())
        );
        assert_eq!(
            final_title(&final_card(Some("x"), false, false, 0, on)),
            "Not ready yet"
        );
        let ready = final_card(None, true, false, 0, on);
        assert_eq!(final_title(&ready), "Everything is ready");
        assert!(!should_auto_close(&ready));
        let ready = final_card(None, true, true, 0, on);
        assert_eq!(
            final_title(&ready),
            "Everything is ready. This window closes by itself."
        );
        assert!(should_auto_close(&ready));
        assert_eq!(
            final_title(&final_card(None, true, false, 2, on)),
            "Ready, 2 skipped"
        );
        assert!(!should_auto_close(&final_card(Some("x"), true, true, 0, on)));
    }

    #[test]
    fn switched_off_card_never_closes_by_itself() {
        let off = final_card(None, true, true, 0, LoginState::Disabled);
        assert_eq!(off, FinalCard::SwitchedOff { system: false });
        assert_eq!(final_title(&off), "Switched off");
        assert!(!should_auto_close(&off));
        let system = final_card(None, true, true, 0, LoginState::RequiresApproval);
        assert_eq!(system, FinalCard::SwitchedOff { system: true });
        assert_eq!(final_title(&system), "Switched off in System Settings");
        assert!(!should_auto_close(&system));
    }

    #[test]
    fn login_launch_is_recognised_from_the_apple_event() {
        assert!(launched_at_login(KAE_OPEN_APPLICATION, Some(KAE_LAUNCHED_AS_LOGIN_ITEM)));
        assert!(!launched_at_login(KAE_OPEN_APPLICATION, None));
        assert!(!launched_at_login(0x61657674, Some(KAE_LAUNCHED_AS_LOGIN_ITEM)));
        assert!(!launched_at_login(
            KAE_OPEN_APPLICATION,
            Some(0x6f646f63)
        ));
    }

    #[test]
    fn login_start_needs_the_event_or_a_recent_console_login() {
        assert!(login_start_decision(Some(true), None));
        assert!(login_start_decision(Some(true), Some(LOGIN_ITEM_WINDOW_SECS + 1)));
        assert!(login_start_decision(None, Some(0)));
        assert!(login_start_decision(None, Some(LOGIN_ITEM_WINDOW_SECS)));
        assert!(login_start_decision(Some(false), Some(10)));
        assert!(!login_start_decision(None, Some(LOGIN_ITEM_WINDOW_SECS + 1)));
        assert!(!login_start_decision(Some(false), Some(LOGIN_ITEM_WINDOW_SECS + 1)));
        assert!(!login_start_decision(None, None));
    }

    #[test]
    fn switch_detail_has_a_clear_text_for_every_state() {
        let mut cfg = test_cfg();
        cfg.background_status = || LoginState::Enabled;
        let st = State::for_render(&cfg, false, 0);
        assert_eq!(background_detail_text(&st), ON_TEXT);

        cfg.background_status = || LoginState::Disabled;
        let st = State::for_render(&cfg, false, 0);
        assert_eq!(background_detail_text(&st), "Off");

        cfg.background_status = || LoginState::RequiresApproval;
        let st = State::for_render(&cfg, false, 0);
        assert_eq!(background_detail_text(&st), "Off");

        let mut st = State::for_render(&cfg, false, 0);
        st.background_busy = Some(true);
        assert_eq!(background_detail_text(&st), "Turning on...");
        st.background_busy = Some(false);
        assert_eq!(background_detail_text(&st), "Turning off...");

        cfg.on_text = Some("On: custom.");
        cfg.off_text = Some("Off: custom.");
        cfg.background_status = || LoginState::Enabled;
        let st = State::for_render(&cfg, false, 0);
        assert_eq!(background_detail_text(&st), "On: custom.");
    }

    #[test]
    fn neutral_texts_do_not_mention_login() {
        assert!(!NEUTRAL_READY_TEXT.to_lowercase().contains("login"));
        assert!(!ON_TEXT.to_lowercase().contains("login"));
        assert!(!OFF_TEXT.to_lowercase().contains("login"));
    }

    #[test]
    fn neutral_texts_when_program_gives_none() {
        let cfg = test_cfg();
        assert_eq!(permission_reason(&cfg, &Permission::FullDisk), NEUTRAL_FULLDISK_REASON);
        assert!(!NEUTRAL_FULLDISK_REASON.contains("iCloud"));
        assert!(!NEUTRAL_READY_TEXT.contains("index"));
        let mut custom = test_cfg();
        custom.fulldisk_reason = Some("Needed once, to add the index to iCloud's database.");
        custom.ready_text = Some("Keeps the index in place.");
        assert_eq!(permission_reason(&custom, &Permission::FullDisk), custom.fulldisk_reason.unwrap());
    }

    #[test]
    fn granted_cards_are_not_shown_when_advancing() {
        use PermissionStatus::*;
        let statuses = [Granted, Granted, Denied, NotAsked, Granted, Closed];
        assert_eq!(next_unanswered_card(0, &statuses, &[]), Some(3));
        assert_eq!(next_unanswered_card(3, &statuses, &[]), Some(3));
        assert_eq!(next_unanswered_card(4, &statuses, &[]), Some(5));
        assert_eq!(next_unanswered_card(4, &statuses, &[5]), None);
    }

    #[test]
    fn view_key_changes_only_on_visible_state() {
        let cfg = test_cfg();
        let st = State::for_render(&cfg, false, 0);
        let base = st.view_key();
        assert_eq!(base, st.view_key());
        let mut other = State::for_render(&cfg, true, 0);
        assert_ne!(base, other.view_key());
        other.skipped.push(1);
        assert_ne!(base, other.view_key());
    }
}
