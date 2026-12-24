//! Single source of truth for program names and identifiers.

/// Build stamp set only in the lab, so two lab builds have different code hashes.
#[used]
pub static BUILD_STAMP: &str = match option_env!("LAB_BUILD") {
    Some(build) => build,
    None => "",
};

/// Display name of the app and of its log and support folders.
pub const NAME: &str = match option_env!("LAB_NAME") {
    Some(name) => name,
    None => "iCloud Base Index Fix",
};
/// Bundle identifier.
pub const ID: &str = match option_env!("LAB_ID") {
    Some(id) => id,
    None => "us.tolok.icloud-base-index-fix",
};
/// LaunchAgent label, separate from the bundle identifier.
pub const SERVICE: &str = match option_env!("LAB_SERVICE") {
    Some(service) => service,
    None => "us.tolok.icloud-base-index-fix.background",
};
/// Name of the LaunchAgent plist inside the app bundle.
pub const PLIST: &str = match option_env!("LAB_PLIST") {
    Some(plist) => plist,
    None => "us.tolok.icloud-base-index-fix.background.plist",
};
/// Absolute path of the installed app bundle.
pub const INSTALL_PATH: &str = match option_env!("LAB_INSTALL_PATH") {
    Some(path) => path,
    None => "/Applications/iCloud Base Index Fix.app",
};
/// One plain sentence shown in the setup window.
pub const TAGLINE: &str = "Adds the missing index to iCloud's database, so sync no longer stalls.";
