use crate::fix::{
    check_db, index_db, index_db_with_timeout, read_status_in, should_write_status,
    status_line_for, status_line_in, status_sentence, trim_log_content, trim_service_log,
    write_status_in, ExeStamp, Outcome, StatusRecord, LOG_KEEP_BYTES, LOG_LIMIT_BYTES,
    STATUS_INTERVAL_SECS,
};
use crate::sqlite::{Connection, OPEN_CREATE, OPEN_READWRITE, OPEN_URI};
use std::fs;
use std::fs::FileTimes;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const IDX: &str = "27.index_containerID_recordID";

fn test_root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test")
        .join(name);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(db: &Path) -> Connection {
    Connection::open(
        &db.display().to_string(),
        OPEN_READWRITE | OPEN_URI | OPEN_CREATE,
        Some(5000),
    )
    .unwrap()
}

fn setup(name: &str) -> (PathBuf, PathBuf) {
    let root = test_root(name);
    let db = root.join("db");
    let log_dir = root.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    fs::write(log_dir.join("index.log"), b"").unwrap();
    let conn = open(&db);
    conn.exec(&format!(
        "DROP INDEX IF EXISTS '{IDX}'; DROP INDEX IF EXISTS '28.index_containerID_recordID'; \
         DROP TABLE IF EXISTS '27'; DROP TABLE IF EXISTS '28'; \
         DROP TABLE IF EXISTS '24'; DROP TABLE IF EXISTS TOC; \
         CREATE TABLE TOC (dbTableName TEXT, logicalTableName TEXT); \
         INSERT INTO TOC VALUES ('27', 'RecordCache'); \
         CREATE TABLE '24' (containerIDKey INTEGER PRIMARY KEY); \
         CREATE TABLE '27' (containerID INTEGER, recordID TEXT, recordData BLOB, \
           FOREIGN KEY(containerID) REFERENCES '24'(containerIDKey));"
    ))
    .unwrap();
    (db, log_dir)
}

fn index_count(db: &Path, idx: &str) -> i64 {
    let conn = open(db);
    conn.query_int(&format!(
        "select count(*) from sqlite_master where type='index' and name='{idx}'"
    ))
    .unwrap()
    .unwrap()
}

fn log_text(log_dir: &Path) -> String {
    fs::read_to_string(log_dir.join("index.log")).unwrap_or_default()
}

struct PermGuard(PathBuf, u32);

impl Drop for PermGuard {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(self.1));
    }
}

#[test]
fn missing_db_is_no_database() {
    let root = test_root("missing-db");
    let db = root.join("absent");
    let log_dir = root.join("logs");
    assert_eq!(index_db(&db, &log_dir), Outcome::NoDatabase);
    assert_eq!(log_text(&log_dir), "");
    assert!(check_db(&db)
        .unwrap()
        .contains(&format!("No cloudd cache database ({})", db.display())));
}

#[test]
fn created_present_and_logged_once() {
    let (db, log_dir) = setup("create-index");
    assert!(check_db(&db).unwrap().contains("Index on (containerID, recordID): MISSING"));
    assert!(check_db(&db).unwrap().contains("RecordCache = table '27'"));

    assert_eq!(index_db(&db, &log_dir), Outcome::Created("27".into()));
    assert_eq!(index_count(&db, IDX), 1);
    let log = log_text(&log_dir);
    assert_eq!(log.lines().count(), 1);
    assert!(log.contains(&format!("created {IDX} on {}", db.display())));
    assert!(check_db(&db).unwrap().contains("Index on (containerID, recordID): present"));

    assert_eq!(index_db(&db, &log_dir), Outcome::Present("27".into()));
    assert_eq!(index_count(&db, IDX), 1);
    assert_eq!(log_text(&log_dir), log);
}

#[test]
fn no_access_when_plain_open_refused() {
    let (db, log_dir) = setup("no-access");
    let mode = fs::metadata(&db).unwrap().permissions().mode() & 0o7777;
    let _guard = PermGuard(db.clone(), mode);
    fs::set_permissions(&db, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(index_db(&db, &log_dir), Outcome::NoAccess);
    assert!(check_db(&db).unwrap().contains("Full Disk Access is needed"));
    assert_eq!(log_text(&log_dir), "");
    fs::set_permissions(&db, fs::Permissions::from_mode(mode)).unwrap();
    assert_eq!(index_count(&db, IDX), 0);
}

#[test]
fn no_table_when_toc_invalid() {
    let (db, log_dir) = setup("toc-invalid");
    let conn = open(&db);
    conn.exec("UPDATE TOC SET dbTableName='27; DROP TABLE TOC' WHERE logicalTableName='RecordCache';")
        .unwrap();
    assert_eq!(index_db(&db, &log_dir), Outcome::NoTable);
    assert_eq!(index_count(&db, IDX), 0);
    assert_eq!(log_text(&log_dir), "");
    assert!(check_db(&db).unwrap().contains("RecordCache table not found (schema changed?)"));

    conn.exec("DELETE FROM TOC;").unwrap();
    assert_eq!(index_db(&db, &log_dir), Outcome::NoTable);
    assert_eq!(log_text(&log_dir), "");
    assert!(check_db(&db).unwrap().contains("RecordCache table not found (schema changed?)"));
}

#[test]
fn busy_when_writer_holds_lock() {
    let (db, log_dir) = setup("busy");
    let writer = open(&db);
    writer
        .exec("PRAGMA journal_mode=EXCLUSIVE; BEGIN EXCLUSIVE; INSERT INTO '27' VALUES (1,'a',x'00');")
        .unwrap();
    assert_eq!(index_db_with_timeout(&db, &log_dir, 50), Outcome::Busy);
    drop(writer);
    assert_eq!(index_db_with_timeout(&db, &log_dir, 5000), Outcome::Created("27".into()));
    assert_eq!(index_count(&db, IDX), 1);
}

#[test]
fn error_on_corrupt_database() {
    let root = test_root("corrupt");
    let db = root.join("db");
    let log_dir = root.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    fs::write(&db, vec![b'x'; 4096]).unwrap();
    match index_db(&db, &log_dir) {
        Outcome::Error(text) => assert!(!text.is_empty()),
        other => panic!("expected Error, got {other:?}"),
    }
    assert_eq!(log_text(&log_dir), "");
}

#[test]
fn rebuilt_table_with_another_number_is_indexed() {
    let (db, log_dir) = setup("rebuild");
    assert_eq!(index_db(&db, &log_dir), Outcome::Created("27".into()));
    let idx28 = "28.index_containerID_recordID";
    let conn = open(&db);
    conn.exec(&format!(
        "UPDATE TOC SET dbTableName='28' WHERE logicalTableName='RecordCache'; \
         DROP TABLE '27'; \
         CREATE TABLE '28' (containerID INTEGER, recordID TEXT, recordData BLOB, \
           FOREIGN KEY(containerID) REFERENCES '24'(containerIDKey));"
    ))
    .unwrap();
    drop(conn);
    assert_eq!(index_db(&db, &log_dir), Outcome::Created("28".into()));
    assert_eq!(index_count(&db, idx28), 1);
    assert_eq!(index_db(&db, &log_dir), Outcome::Present("28".into()));
    assert!(check_db(&db).unwrap().contains("RecordCache = table '28'"));
    assert!(check_db(&db).unwrap().contains("Index on (containerID, recordID): present"));
    assert_eq!(log_text(&log_dir).lines().count(), 2);
}

#[test]
fn status_text_and_file_rules() {
    assert_eq!(status_line_for(&Outcome::Created("27".into())), "The index is in place.");
    assert_eq!(status_line_for(&Outcome::Present("27".into())), "The index is in place.");
    assert_eq!(status_line_for(&Outcome::NoAccess), "Waiting for Full Disk Access.");
    assert_eq!(status_line_for(&Outcome::NoDatabase), "iCloud has no database here yet.");
    assert_eq!(status_line_for(&Outcome::NoTable), "Waiting for iCloud's RecordCache table.");
    assert_eq!(status_line_for(&Outcome::Busy), "The database is busy; trying again.");
    assert!(status_line_for(&Outcome::Error("disk full".into())).contains("disk full"));
    assert_eq!(status_sentence(None, ""), "Checking the index.");

    let rec = StatusRecord::parse("1000 no_access").unwrap();
    assert_eq!(rec.time, 1000);
    assert_eq!(rec.code, "no_access");
    assert_eq!(rec.detail, "");
    assert_eq!(rec.to_line(), "1000 no_access");
    assert_eq!(StatusRecord::parse("1000 error some\n detail"), None);
    assert!(!should_write_status(Some(&rec), &Outcome::NoAccess, 1000 + STATUS_INTERVAL_SECS - 1));
    assert!(should_write_status(Some(&rec), &Outcome::NoAccess, 1000 + STATUS_INTERVAL_SECS));
    assert!(should_write_status(Some(&rec), &Outcome::Present("27".into()), 1001));

    let dir = test_root("status");
    assert!(write_status_in(&dir, &Outcome::NoAccess, 1000));
    assert_eq!(fs::read_to_string(dir.join("status")).unwrap().trim(), "1000 no_access");
    assert_eq!(status_line_in(&dir), "Waiting for Full Disk Access.");
    assert!(!write_status_in(&dir, &Outcome::NoAccess, 1500));
    assert!(write_status_in(&dir, &Outcome::NoAccess, 1000 + STATUS_INTERVAL_SECS));
    assert!(write_status_in(&dir, &Outcome::Present("27".into()), 1700));
    assert_eq!(
        read_status_in(&dir),
        Some(StatusRecord {
            time: 1700,
            code: "present".into(),
            detail: "27".into(),
        })
    );
    assert_eq!(status_line_in(&dir), "The index is in place.");
}

#[test]
fn executable_stamp_decides_update() {
    let dir = test_root("exe-stamp");
    let exe = dir.join("program");
    fs::write(&exe, b"version 1").unwrap();
    let stamp = ExeStamp::capture(&exe).unwrap();
    assert!(!stamp.changed(&exe));
    assert!(!stamp.changed(&dir.join("missing")));
    assert_eq!(ExeStamp::capture(&dir.join("missing")), None);

    fs::write(&exe, b"version 2").unwrap();
    let later = SystemTime::now() + Duration::from_secs(2);
    let file = fs::File::options().write(true).open(&exe).unwrap();
    file.set_times(FileTimes::new().set_modified(later)).unwrap();
    drop(file);
    assert!(stamp.changed(&exe));
    let second = ExeStamp::capture(&exe).unwrap();
    assert!(!second.changed(&exe));
}

#[test]
fn log_is_cut_at_limit() {
    assert_eq!(trim_log_content(&vec![b'a'; LOG_LIMIT_BYTES]), None);
    let small = trim_log_content(&vec![b'a'; LOG_LIMIT_BYTES + 1]).unwrap();
    assert!(small.len() <= LOG_KEEP_BYTES);

    let mut content = Vec::new();
    for i in 0..4000 {
        content.extend_from_slice(format!("{i:0>99}\n").as_bytes());
    }
    assert!(content.len() > LOG_LIMIT_BYTES);
    let kept = trim_log_content(&content).unwrap();
    assert!(kept.len() <= LOG_KEEP_BYTES);
    assert!(kept.ends_with(b"\n"));
    assert!(content.ends_with(&kept));

    let dir = test_root("log-cut");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("service.log"), &content).unwrap();
    assert!(trim_service_log(&dir));
    assert_eq!(fs::read(dir.join("service.log")).unwrap(), kept);
    assert!(!trim_service_log(&dir));
}
