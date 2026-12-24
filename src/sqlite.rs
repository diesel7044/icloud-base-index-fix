//! Minimal safe wrapper around the system libsqlite3.dylib.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::fmt;
use std::ptr;
use std::time::{Duration, Instant};

pub const SQLITE_OK: c_int = 0;
pub const SQLITE_ERROR: c_int = 1;
pub const SQLITE_PERM: c_int = 3;
pub const SQLITE_BUSY: c_int = 5;
pub const SQLITE_LOCKED: c_int = 6;
pub const SQLITE_READONLY: c_int = 8;
pub const SQLITE_CANTOPEN: c_int = 14;
pub const SQLITE_AUTH: c_int = 23;
pub const SQLITE_ROW: c_int = 100;
pub const SQLITE_DONE: c_int = 101;
pub const SQLITE_INTEGER: c_int = 1;
pub const SQLITE_FLOAT: c_int = 2;
pub const SQLITE_TEXT: c_int = 3;
pub const SQLITE_NULL: c_int = 5;

/// Open the database read-only and interpret the filename as a SQLite URI.
pub const OPEN_READONLY: c_int = 0x0000_0001;
/// Open the database read-write.
pub const OPEN_READWRITE: c_int = 0x0000_0002;
/// Create the database file if it does not exist.
pub const OPEN_CREATE: c_int = 0x0000_0004;
/// Enable URI filenames in `open`.
pub const OPEN_URI: c_int = 0x0000_0040;

#[link(name = "sqlite3")]
extern "C" {
    fn sqlite3_open_v2(
        filename: *const c_char,
        pp_db: *mut *mut c_void,
        flags: c_int,
        z_vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close_v2(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        z_sql: *const c_char,
        n_byte: c_int,
        pp_stmt: *mut *mut c_void,
        pz_tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(stmt: *mut c_void) -> c_int;
    fn sqlite3_finalize(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_type(stmt: *mut c_void, i_col: c_int) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, i_col: c_int) -> *const u8;
    fn sqlite3_column_int64(stmt: *mut c_void, i_col: c_int) -> i64;
    fn sqlite3_column_double(stmt: *mut c_void, i_col: c_int) -> f64;
    fn sqlite3_errcode(db: *mut c_void) -> c_int;
    fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
}

/// Primary SQLite result code stripped of the extended-code bits.
pub fn primary_code(code: c_int) -> c_int {
    code & 0xff
}

pub fn is_busy(code: c_int) -> bool {
    let code = primary_code(code);
    code == SQLITE_BUSY || code == SQLITE_LOCKED
}

pub fn is_no_access(code: c_int) -> bool {
    let code = primary_code(code);
    code == SQLITE_AUTH || code == SQLITE_CANTOPEN || code == SQLITE_PERM
}

/// SQLite failure carrying its primary result code and message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlError {
    pub code: c_int,
    pub message: String,
}

impl fmt::Display for SqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sqlite error {}: {}", self.code, self.message)
    }
}

impl std::error::Error for SqlError {}

/// An open SQLite database connection backed by the system library.
pub struct Connection {
    db: *mut c_void,
    busy_timeout_ms: c_int,
}

// System SQLite is serialized: a connection may be moved between threads.
unsafe impl Send for Connection {}

impl Connection {
    /// Open `path` with the given `SQLITE_OPEN_*` flags and optional busy timeout in ms.
    pub fn open(path: &str, flags: c_int, busy_timeout_ms: Option<c_int>) -> Result<Self, SqlError> {
        let c_path = CString::new(path)
            .map_err(|_| SqlError { code: SQLITE_ERROR, message: "path contains a NUL byte".into() })?;
        let mut db: *mut c_void = ptr::null_mut();
        let rc = unsafe { sqlite3_open_v2(c_path.as_ptr(), &mut db, flags, ptr::null()) };
        if db.is_null() {
            return Err(SqlError {
                code: primary_code(rc),
                message: "sqlite3_open_v2 failed".into(),
            });
        }
        let ms = busy_timeout_ms.unwrap_or(0).max(0);
        let conn = Self { db, busy_timeout_ms: ms };
        if rc != SQLITE_OK {
            return Err(conn.error());
        }
        if ms > 0 {
            unsafe { sqlite3_busy_timeout(conn.db, ms) };
        }
        Ok(conn)
    }

    /// Primary result code of the last SQLite call on this connection.
    pub fn last_code(&self) -> c_int {
        primary_code(unsafe { sqlite3_errcode(self.db) })
    }

    /// Return the first column of the first row as text, or `None` when there is no row.
    pub fn query_text(&self, sql: &str) -> Result<Option<String>, SqlError> {
        let mut stmt: *mut c_void = ptr::null_mut();
        self.prepare(sql, &mut stmt)?;
        let result = match unsafe { sqlite3_step(stmt) } {
            SQLITE_ROW => Ok(Some(column_text(stmt, 0))),
            SQLITE_DONE => Ok(None),
            other => Err(self.step_error(other)),
        };
        unsafe { sqlite3_finalize(stmt) };
        result
    }

    /// Return the first column of the first row as an integer, or `None` for NULL.
    pub fn query_int(&self, sql: &str) -> Result<Option<i64>, SqlError> {
        let mut stmt: *mut c_void = ptr::null_mut();
        self.prepare(sql, &mut stmt)?;
        let result = match unsafe { sqlite3_step(stmt) } {
            SQLITE_ROW => match unsafe { sqlite3_column_type(stmt, 0) } {
                SQLITE_INTEGER => Ok(Some(unsafe { sqlite3_column_int64(stmt, 0) })),
                SQLITE_NULL => Ok(None),
                SQLITE_TEXT => {
                    let text = column_text(stmt, 0);
                    match text.parse::<i64>() {
                        Ok(v) => Ok(Some(v)),
                        Err(_) => Err(SqlError {
                            code: SQLITE_ERROR,
                            message: format!("expected an integer column, found '{text}'"),
                        }),
                    }
                }
                other => Err(SqlError {
                    code: SQLITE_ERROR,
                    message: format!("expected an integer column, found type {other}"),
                }),
            },
            SQLITE_DONE => Ok(None),
            other => Err(self.step_error(other)),
        };
        unsafe { sqlite3_finalize(stmt) };
        result
    }

    /// Execute one or more semicolon-separated statements that return no rows.
    pub fn exec(&self, sql: &str) -> Result<(), SqlError> {
        let c_sql = CString::new(sql)
            .map_err(|_| SqlError { code: SQLITE_ERROR, message: "SQL contains a NUL byte".into() })?;
        let mut tail: *const c_char = c_sql.as_ptr();
        let end = unsafe { c_sql.as_ptr().add(c_sql.as_bytes().len()) };
        while tail < end && unsafe { *tail } != 0 {
            let mut stmt: *mut c_void = ptr::null_mut();
            self.prepare_tail(tail, &mut tail, &mut stmt)?;
            if stmt.is_null() {
                continue;
            }
            let mut result = Ok(());
            loop {
                match unsafe { sqlite3_step(stmt) } {
                    SQLITE_DONE => break,
                    SQLITE_ROW => continue,
                    other => {
                        result = Err(self.step_error(other));
                        break;
                    }
                }
            }
            unsafe { sqlite3_finalize(stmt) };
            result?;
        }
        Ok(())
    }

    fn prepare(&self, sql: &str, stmt: &mut *mut c_void) -> Result<(), SqlError> {
        let c_sql = CString::new(sql)
            .map_err(|_| SqlError { code: SQLITE_ERROR, message: "SQL contains a NUL byte".into() })?;
        let mut tail: *const c_char = ptr::null();
        self.prepare_tail(c_sql.as_ptr(), &mut tail, stmt)
    }

    fn prepare_tail(
        &self,
        sql: *const c_char,
        tail: *mut *const c_char,
        stmt: *mut *mut c_void,
    ) -> Result<(), SqlError> {
        let deadline = Instant::now() + Duration::from_millis(self.busy_timeout_ms.max(0) as u64);
        loop {
            unsafe { *stmt = ptr::null_mut() };
            let rc = unsafe { sqlite3_prepare_v2(self.db, sql, -1, stmt, tail) };
            let code = primary_code(rc);
            if code == SQLITE_OK {
                if stmt.is_null() {
                    return Err(SqlError {
                        code: SQLITE_ERROR,
                        message: "empty SQL statement".into(),
                    });
                }
                return Ok(());
            }
            if !stmt.is_null() {
                unsafe { sqlite3_finalize(*stmt); *stmt = ptr::null_mut() };
            }
            if is_busy(code) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            return Err(self.error_code(code));
        }
    }

    fn step_error(&self, rc: c_int) -> SqlError {
        self.error_code(primary_code(rc))
    }

    fn error(&self) -> SqlError {
        self.error_code(self.last_code())
    }

    fn error_code(&self, code: c_int) -> SqlError {
        let ptr = unsafe { sqlite3_errmsg(self.db) };
        let message = if ptr.is_null() {
            "unknown SQLite error".to_string()
        } else {
            unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
        };
        SqlError { code, message }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        unsafe { sqlite3_close_v2(self.db) };
    }
}

fn column_text(stmt: *mut c_void, col: c_int) -> String {
    match unsafe { sqlite3_column_type(stmt, col) } {
        SQLITE_TEXT => {
            let ptr = unsafe { sqlite3_column_text(stmt, col) };
            if ptr.is_null() {
                String::new()
            } else {
                unsafe { CStr::from_ptr(ptr as *const c_char) }
                    .to_string_lossy()
                    .into_owned()
            }
        }
        SQLITE_INTEGER => unsafe { sqlite3_column_int64(stmt, col) }.to_string(),
        SQLITE_FLOAT => unsafe { sqlite3_column_double(stmt, col) }.to_string(),
        SQLITE_NULL | _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn test_dir() -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tmp/test/sqlite");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn query_and_exec_on_system_sqlite() {
        let db = test_dir().join("unit.db");
        let conn = Connection::open(
            &db.display().to_string(),
            OPEN_READWRITE | OPEN_URI | OPEN_CREATE,
            Some(15000),
        )
        .unwrap();
        conn.exec("DROP TABLE IF EXISTS T; CREATE TABLE T (k INTEGER, v TEXT); INSERT INTO T VALUES (7, 'seven');")
            .unwrap();
        assert_eq!(conn.query_int("select k from T").unwrap(), Some(7));
        assert_eq!(conn.query_text("select v from T").unwrap(), Some("seven".to_string()));
        assert_eq!(conn.query_int("select k from T where k=99").unwrap(), None);
        assert_eq!(conn.query_int("select null from T").unwrap(), None);
        assert!(conn.query_int("select v from T").is_err());
        assert_eq!(conn.query_int("select no_such_column from T").unwrap_err().code, SQLITE_ERROR);
        assert!(conn.exec("select 1;").is_ok());
    }

    #[test]
    fn prepare_busy_retries_until_writer_commits() {
        let db = test_dir().join("busy-prepare.db");
        let writer = Connection::open(
            &db.display().to_string(),
            OPEN_READWRITE | OPEN_URI | OPEN_CREATE,
            Some(5000),
        )
        .unwrap();
        writer.exec("PRAGMA journal_mode=EXCLUSIVE; CREATE TABLE IF NOT EXISTS T (k INTEGER);")
            .unwrap();
        writer.exec("BEGIN EXCLUSIVE; INSERT INTO T VALUES (1);").unwrap();
        let reader = Connection::open(&db.display().to_string(), OPEN_READONLY, Some(1000)).unwrap();
        let committer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            writer.exec("COMMIT;").unwrap();
        });
        let result = reader.query_int("select k from T");
        committer.join().unwrap();
        assert_eq!(result.unwrap(), Some(1));
    }
}
