//! Index creation, service state and read-only diagnostics for the cloudd RecordCache database.

use crate::names::{NAME, SERVICE};
use crate::sqlite::{self, Connection, SqlError, OPEN_READONLY, OPEN_READWRITE, OPEN_URI};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const BUSY_TIMEOUT_MS: i32 = 15000;
pub const STATUS_INTERVAL_SECS: u64 = 600;
pub const LOG_LIMIT_BYTES: usize = 256 * 1024;
pub const LOG_KEEP_BYTES: usize = 64 * 1024;

/// Result of one index pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Created(String),
    Present(String),
    NoDatabase,
    NoAccess,
    NoTable,
    Busy,
    Error(String),
}

impl Outcome {
    /// Short ASCII code stored in the status file.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Created(_) => "created",
            Self::Present(_) => "present",
            Self::NoDatabase => "no_database",
            Self::NoAccess => "no_access",
            Self::NoTable => "no_table",
            Self::Busy => "busy",
            Self::Error(_) => "error",
        }
    }

    /// Single-line detail stored in the status file.
    pub fn detail(&self) -> String {
        match self {
            Self::Created(table) | Self::Present(table) => table.clone(),
            Self::Error(text) => single_line(text),
            _ => String::new(),
        }
    }

    pub fn is_created(&self) -> bool {
        matches!(self, Self::Created(_))
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Created(table) => write!(f, "created index on table '{table}'"),
            Self::Present(table) => write!(f, "index present on table '{table}'"),
            Self::NoDatabase => write!(f, "no cloudd database"),
            Self::NoAccess => write!(f, "no Full Disk Access"),
            Self::NoTable => write!(f, "RecordCache table not found"),
            Self::Busy => write!(f, "database busy"),
            Self::Error(text) => write!(f, "error: {}", single_line(text)),
        }
    }
}

/// One line of `~/Library/Application Support/<NAME>/status`: unix time, code, detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusRecord {
    pub time: u64,
    pub code: String,
    pub detail: String,
}

impl StatusRecord {
    pub fn parse(line: &str) -> Option<Self> {
        if line.chars().any(|c| c.is_control()) {
            return None;
        }
        let mut parts = line.trim().splitn(3, ' ');
        let time = parts.next()?.parse::<u64>().ok()?;
        let code = parts.next()?.to_string();
        let detail = parts.next().unwrap_or("").trim().to_string();
        if code.is_empty() {
            return None;
        }
        Some(Self { time, code, detail })
    }

    pub fn to_line(&self) -> String {
        if self.detail.is_empty() {
            format!("{} {}", self.time, self.code)
        } else {
            format!("{} {} {}", self.time, self.code, self.detail)
        }
    }
}

/// Identity of our own executable, remembered to detect an update on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExeStamp {
    pub path: PathBuf,
    pub device: u64,
    pub inode: u64,
    pub mtime: i64,
    pub mtime_nsec: i64,
}

impl ExeStamp {
    pub fn capture(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        Some(Self {
            path: path.to_path_buf(),
            device: meta.dev(),
            inode: meta.ino(),
            mtime: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
        })
    }

    /// True when the file at `path` exists and differs; a missing file is false.
    pub fn changed(&self, path: &Path) -> bool {
        let Some(now) = Self::capture(path) else { return false };
        now.device != self.device
            || now.inode != self.inode
            || now.mtime != self.mtime
            || now.mtime_nsec != self.mtime_nsec
    }
}

/// Resolve `CLOUDD_DB` or the default per-user cloudd cache path.
pub fn default_db() -> PathBuf {
    if let Ok(db) = std::env::var("CLOUDD_DB") {
        return PathBuf::from(db);
    }
    home().join("Library/Caches/CloudKit/cloudd_db/db")
}

/// Default per-user log directory (same one `AppSpec::log` uses).
pub fn default_log_dir() -> PathBuf {
    home().join("Library/Logs").join(NAME)
}

/// Directory holding the last service outcome.
pub fn status_dir() -> PathBuf {
    home().join("Library/Application Support").join(NAME)
}

pub fn status_file() -> PathBuf {
    status_dir().join("status")
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// One plain sentence describing the current state, for the setup window.
pub fn status_line() -> String {
    status_line_in(&status_dir())
}

/// Same sentence, reading the status file in `dir`.
pub fn status_line_in(dir: &Path) -> String {
    let record = read_status_in(dir);
    status_sentence(
        record.as_ref().map(|r| r.code.as_str()),
        record.as_ref().map(|r| r.detail.as_str()).unwrap_or(""),
    )
}

/// Plain sentence for a specific outcome.
pub fn status_line_for(outcome: &Outcome) -> String {
    status_sentence(Some(outcome.code()), &outcome.detail())
}

pub fn status_sentence(code: Option<&str>, detail: &str) -> String {
    match code {
        Some("created") | Some("present") => "The index is in place.".to_string(),
        Some("no_access") => "Waiting for Full Disk Access.".to_string(),
        Some("no_database") => "iCloud has no database here yet.".to_string(),
        Some("no_table") => "Waiting for iCloud's RecordCache table.".to_string(),
        Some("busy") => "The database is busy; trying again.".to_string(),
        Some("error") => format!("Could not check the index: {detail}."),
        _ => "Checking the index.".to_string(),
    }
}

/// Read the last recorded outcome, used to avoid repeating a log line after re-exec.
pub fn read_status_in(dir: &Path) -> Option<StatusRecord> {
    let text = fs::read_to_string(dir.join("status")).ok()?;
    text.lines().next().and_then(StatusRecord::parse)
}

/// Rewrite the status file only when the outcome changes or ten minutes have passed.
pub fn write_status_in(dir: &Path, outcome: &Outcome, now: u64) -> bool {
    let last = read_status_in(dir);
    if !should_write_status(last.as_ref(), outcome, now) {
        return false;
    }
    let record = StatusRecord {
        time: now,
        code: outcome.code().to_string(),
        detail: outcome.detail(),
    };
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let tmp = dir.join(format!("status.tmp-{}", std::process::id()));
    let mut file = match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&tmp)
    {
        Ok(f) => f,
        Err(_) => return false,
    };
    if writeln!(file, "{}", record.to_line()).is_err() || file.flush().is_err() {
        return false;
    }
    fs::rename(&tmp, dir.join("status")).is_ok()
}

pub fn should_write_status(last: Option<&StatusRecord>, outcome: &Outcome, now: u64) -> bool {
    match last {
        None => true,
        Some(prev) => {
            prev.code != outcome.code()
                || prev.detail != outcome.detail()
                || now.saturating_sub(prev.time) >= STATUS_INTERVAL_SECS
        }
    }
}

/// Return the last 64 KB at a line boundary when `service.log` exceeds 256 KB.
pub fn trim_log_content(content: &[u8]) -> Option<Vec<u8>> {
    if content.len() <= LOG_LIMIT_BYTES {
        return None;
    }
    let start = content.len() - LOG_KEEP_BYTES;
    match content[start..].iter().position(|&b| b == b'\n') {
        Some(off) => Some(content[start + off + 1..].to_vec()),
        None => Some(content[start..].to_vec()),
    }
}

/// Cut `<log_dir>/service.log` down to its last 64 KB when it is too large.
pub fn trim_service_log(log_dir: &Path) -> bool {
    let path = log_dir.join("service.log");
    let Ok(content) = fs::read(&path) else { return false };
    let Some(kept) = trim_log_content(&content) else { return false };
    let tmp = log_dir.join(format!("service.log.tmp-{}", std::process::id()));
    let Ok(mut file) = OpenOptions::new().create(true).write(true).truncate(true).open(&tmp) else {
        return false;
    };
    if file.write_all(&kept).is_err() || file.flush().is_err() {
        return false;
    }
    fs::rename(tmp, path).is_ok()
}

/// Full `index` command: create the missing index and report the outcome.
pub fn index() -> Outcome {
    let outcome = index_db(&default_db(), &default_log_dir());
    println!("{}", status_line_for(&outcome));
    outcome
}

/// Create the missing index on synthetic or real `db`, returning what happened.
pub fn index_db(db: &Path, log_dir: &Path) -> Outcome {
    index_db_with_timeout(db, log_dir, BUSY_TIMEOUT_MS)
}

/// Same pass with an explicit busy timeout, used by short-timeout tests.
pub fn index_db_with_timeout(db: &Path, log_dir: &Path, busy_timeout_ms: i32) -> Outcome {
    if let Err(outcome) = check_accessible(db) {
        return outcome;
    }
    let ro = match ro_connection(db, busy_timeout_ms) {
        Ok(conn) => conn,
        Err(outcome) => return outcome,
    };
    let table = match record_cache_table(&ro) {
        Ok(Some(table)) => table,
        Ok(None) => return Outcome::NoTable,
        Err(outcome) => return outcome,
    };
    let idx = index_name(&table);
    let count_sql = format!("select count(*) from sqlite_master where type='index' and name='{idx}'");
    match ro.query_int(&count_sql) {
        Ok(Some(1)) => return Outcome::Present(table),
        Ok(Some(_)) => {}
        Ok(None) => return Outcome::Error("index lookup returned no row".into()),
        Err(e) => return map_sql_error(&e),
    }
    if !db.is_file() {
        return Outcome::NoDatabase;
    }
    let rw = match Connection::open(
        &db.display().to_string(),
        OPEN_READWRITE,
        Some(busy_timeout_ms),
    ) {
        Ok(conn) => conn,
        Err(e) => return map_sql_error(&e),
    };
    let create = format!("CREATE INDEX IF NOT EXISTS '{idx}' ON '{table}' (containerID, recordID);");
    if let Err(e) = rw.exec(&create) {
        return map_sql_error(&e);
    }
    append_index_log(log_dir, &idx, db);
    Outcome::Created(table)
}

/// Full `check` command: diagnostics, cache state and LaunchAgent state.
pub fn check() -> String {
    let mut out = format!("{}\n{}\n", system_line(), cloudd_line());
    if let Some(db_out) = check_db(&default_db()) {
        out.push_str(&db_out);
    }
    out.push_str(&launchagent_line());
    out
}

/// Cache-only diagnostics for `db`. Returns `None` when the agent would do nothing.
pub fn check_db(db: &Path) -> Option<String> {
    if let Err(outcome) = check_accessible(db) {
        return Some(match outcome {
            Outcome::NoDatabase => format!(
                "No cloudd cache database ({}). Nothing to fix for this user.\n",
                db.display()
            ),
            Outcome::NoAccess => format!(
                "Full Disk Access is needed to read {}.\n",
                db.display()
            ),
            other => format!("{other}\n"),
        });
    }
    let ro = match ro_connection(db, BUSY_TIMEOUT_MS) {
        Ok(conn) => conn,
        Err(outcome) => return Some(format!("{outcome}\n")),
    };
    let table = match record_cache_table(&ro) {
        Ok(Some(table)) => table,
        Ok(None) => {
            return Some(
                "RecordCache table not found (schema changed?). The agent does nothing in this case.\n"
                    .to_string(),
            )
        }
        Err(outcome) => return Some(format!("{outcome}\n")),
    };
    let rows = ro
        .query_int(&format!("select count(*) from '{table}'"))
        .ok()
        .flatten()
        .unwrap_or(0);
    let fk = ro
        .query_text(&format!("select sql from sqlite_master where name='{table}'"))
        .ok()
        .flatten()
        .and_then(|sql| extract_fk(&sql))
        .unwrap_or_else(|| "no foreign key found".to_string());
    let idx = index_name(&table);
    let present = ro
        .query_int(&format!(
            "select count(*) from sqlite_master where type='index' and name='{idx}'"
        ))
        .ok()
        .flatten()
        == Some(1);
    Some(format!(
        "RecordCache = table '{table}', {rows} rows, {fk}\nIndex on (containerID, recordID): {}\n",
        if present { "present" } else { "MISSING" }
    ))
}

fn home() -> PathBuf {
    std::env::var("HOME").map(PathBuf::from).unwrap_or_default()
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn io_no_access(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(libc::EPERM) | Some(libc::EACCES))
}

fn check_accessible(db: &Path) -> Result<(), Outcome> {
    match fs::metadata(db) {
        Ok(meta) if !meta.is_file() => return Err(Outcome::NoDatabase),
        Err(e) if io_no_access(&e) => return Err(Outcome::NoAccess),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Outcome::NoDatabase),
        Err(e) => return Err(Outcome::Error(format!("cannot stat {}: {e}", db.display()))),
        Ok(_) => {}
    }
    match File::open(db) {
        Ok(_) => Ok(()),
        Err(e) if io_no_access(&e) => Err(Outcome::NoAccess),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Outcome::NoDatabase),
        Err(e) => Err(Outcome::Error(format!("cannot open {}: {e}", db.display()))),
    }
}

fn map_sql_error(err: &SqlError) -> Outcome {
    if sqlite::is_no_access(err.code) {
        Outcome::NoAccess
    } else if sqlite::is_busy(err.code) {
        Outcome::Busy
    } else {
        Outcome::Error(err.to_string())
    }
}

fn ro_connection(db: &Path, busy_timeout_ms: i32) -> Result<Connection, Outcome> {
    let uri = format!("file:{}?mode=ro", db.display());
    Connection::open(&uri, OPEN_READONLY | OPEN_URI, Some(busy_timeout_ms))
        .map_err(|e| map_sql_error(&e))
}

fn index_name(table: &str) -> String {
    format!("{table}.index_containerID_recordID")
}

fn record_cache_table(conn: &Connection) -> Result<Option<String>, Outcome> {
    let table = conn
        .query_text("select dbTableName from TOC where logicalTableName='RecordCache' limit 1")
        .map_err(|e| map_sql_error(&e))?;
    match table {
        Some(t) if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) => Ok(Some(t)),
        _ => Ok(None),
    }
}

fn append_index_log(log_dir: &Path, idx: &str, db: &Path) {
    let stamp = unix_now();
    if fs::create_dir_all(log_dir).is_err() {
        return;
    }
    let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_dir.join("index.log"))
    else {
        return;
    };
    let _ = writeln!(file, "{stamp} created {idx} on {}", db.display());
}

fn extract_fk(sql: &str) -> Option<String> {
    let bytes = sql.as_bytes();
    let marker = b"FOREIGN KEY(";
    let tail = b") REFERENCES '";
    let mut i = 0;
    while i + marker.len() <= bytes.len() {
        if &bytes[i..i + marker.len()] == marker {
            let col_start = i + marker.len();
            let mut j = col_start;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > col_start && bytes[j..].starts_with(tail) {
                let digits_start = j + tail.len();
                let mut k = digits_start;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > digits_start && k < bytes.len() && bytes[k] == b'\'' {
                    return Some(format!(
                        "FOREIGN KEY({}) REFERENCES '{}'",
                        &sql[col_start..j],
                        &sql[digits_start..k]
                    ));
                }
            }
        }
        i += 1;
    }
    None
}

fn system_line() -> String {
    let version = command_output("/usr/bin/sw_vers", &["-productVersion"]).unwrap_or_default();
    let build = command_output("/usr/bin/sw_vers", &["-buildVersion"]).unwrap_or_default();
    let user = command_output("/usr/bin/whoami", &[]).unwrap_or_default();
    format!("macOS {version} ({build}), user {user}")
}

fn cloudd_line() -> String {
    let uid = unsafe { libc::getuid() }.to_string();
    let pid = command_output("/usr/bin/pgrep", &["-u", &uid, "-x", "cloudd"])
        .and_then(|out| out.lines().next().map(|s| s.trim().to_string()))
        .unwrap_or_default();
    if pid.is_empty() {
        return "cloudd is not running for this user".to_string();
    }
    let cpu = command_output("/bin/ps", &["-o", "%cpu=", "-p", &pid]).unwrap_or_default();
    format!("cloudd pid {pid}, CPU {cpu}%")
}

fn launchagent_line() -> String {
    let target = format!("gui/{}/{}", unsafe { libc::getuid() }, SERVICE);
    let Ok(out) = Command::new("/bin/launchctl").args(["print", &target]).output() else {
        return "LaunchAgent: not installed\n".to_string();
    };
    if !out.status.success() {
        return "LaunchAgent: not installed\n".to_string();
    }
    let mut summary = String::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if line.contains("runs =") || line.contains("last exit code") {
            let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
            summary.push_str(&collapsed);
            summary.push(';');
        }
    }
    format!("LaunchAgent: loaded ({summary})\n")
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests;
