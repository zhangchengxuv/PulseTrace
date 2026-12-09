//! Safe statement/connection ownership around the existing pinned SQLite C API.
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    rc::Rc,
};
#[repr(C)]
pub struct RawDb {
    _private: [u8; 0],
}
#[repr(C)]
pub struct RawStatement {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Context {
    _private: [u8; 0],
}
#[repr(C)]
pub struct SqlValue {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Backup {
    _private: [u8; 0],
}
pub type Function = unsafe extern "C" fn(*mut Context, i32, *mut *mut SqlValue);
pub type Destroy = unsafe extern "C" fn(*mut c_void);
unsafe extern "C" {
    pub fn sqlite3_open_v2(
        name: *const c_char,
        out: *mut *mut RawDb,
        flags: i32,
        vfs: *const c_char,
    ) -> i32;
    pub fn sqlite3_close(db: *mut RawDb) -> i32;
    pub fn sqlite3_extended_result_codes(db: *mut RawDb, on: i32) -> i32;
    pub fn sqlite3_busy_timeout(db: *mut RawDb, millis: i32) -> i32;
    pub fn sqlite3_extended_errcode(db: *mut RawDb) -> i32;
    pub fn sqlite3_db_filename(db: *mut RawDb, name: *const c_char) -> *const c_char;
    pub fn sqlite3_errmsg(db: *mut RawDb) -> *const c_char;
    pub fn sqlite3_exec(
        db: *mut RawDb,
        sql: *const c_char,
        callback: Option<
            unsafe extern "C" fn(*mut c_void, i32, *mut *mut c_char, *mut *mut c_char) -> i32,
        >,
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> i32;
    pub fn sqlite3_free(p: *mut c_void);
    pub fn sqlite3_prepare_v2(
        db: *mut RawDb,
        sql: *const c_char,
        length: i32,
        out: *mut *mut RawStatement,
        tail: *mut *const c_char,
    ) -> i32;
    pub fn sqlite3_finalize(stmt: *mut RawStatement) -> i32;
    pub fn sqlite3_step(stmt: *mut RawStatement) -> i32;
    pub fn sqlite3_reset(stmt: *mut RawStatement) -> i32;
    pub fn sqlite3_clear_bindings(stmt: *mut RawStatement) -> i32;
    pub fn sqlite3_bind_text(
        stmt: *mut RawStatement,
        index: i32,
        bytes: *const c_char,
        length: i32,
        destructor: isize,
    ) -> i32;
    pub fn sqlite3_bind_int64(stmt: *mut RawStatement, index: i32, value: i64) -> i32;
    pub fn sqlite3_bind_double(stmt: *mut RawStatement, index: i32, value: f64) -> i32;
    pub fn sqlite3_bind_null(stmt: *mut RawStatement, index: i32) -> i32;
    pub fn sqlite3_bind_parameter_index(stmt: *mut RawStatement, name: *const c_char) -> i32;
    pub fn sqlite3_column_count(stmt: *mut RawStatement) -> i32;
    pub fn sqlite3_column_type(stmt: *mut RawStatement, column: i32) -> i32;
    pub fn sqlite3_column_int64(stmt: *mut RawStatement, column: i32) -> i64;
    pub fn sqlite3_column_double(stmt: *mut RawStatement, column: i32) -> f64;
    pub fn sqlite3_column_text(stmt: *mut RawStatement, column: i32) -> *const u8;
    pub fn sqlite3_create_function_v2(
        db: *mut RawDb,
        name: *const c_char,
        args: i32,
        flags: i32,
        data: *mut c_void,
        function: Option<Function>,
        step: Option<Function>,
        finalize: Option<unsafe extern "C" fn(*mut Context)>,
        destroy: Option<Destroy>,
    ) -> i32;
    pub fn sqlite3_value_int64(value: *mut SqlValue) -> i64;
    pub fn sqlite3_value_int(value: *mut SqlValue) -> i32;
    pub fn sqlite3_get_auxdata(context: *mut Context, index: i32) -> *mut c_void;
    pub fn sqlite3_set_auxdata(
        context: *mut Context,
        index: i32,
        data: *mut c_void,
        destroy: Option<Destroy>,
    );
    pub fn sqlite3_result_int64(context: *mut Context, value: i64);
    pub fn sqlite3_result_error(context: *mut Context, message: *const c_char, length: i32);
    pub fn sqlite3_backup_init(
        to: *mut RawDb,
        to_name: *const c_char,
        from: *mut RawDb,
        from_name: *const c_char,
    ) -> *mut Backup;
    pub fn sqlite3_backup_step(backup: *mut Backup, pages: i32) -> i32;
    pub fn sqlite3_backup_finish(backup: *mut Backup) -> i32;
}
pub struct Connection {
    pub raw: *mut RawDb,
}
impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: Rc ownership keeps the connection alive until every statement has
        // finalized. The final owner closes the unique SQLite handle exactly once.
        unsafe {
            sqlite3_close(self.raw);
        }
    }
}
pub fn error(db: *mut RawDb, phase: &str, sql: &str, path: &str) -> String {
    // SAFETY: a nonnull handle is owned by a live Connection (or a failed open
    // pending cleanup). SQLite owns each returned, terminated diagnostic string.
    unsafe {
        let code = if db.is_null() {
            14
        } else {
            sqlite3_extended_errcode(db)
        };
        let filename = if db.is_null() {
            std::ptr::null()
        } else {
            sqlite3_db_filename(db, c"main".as_ptr())
        };
        let filename = if filename.is_null() {
            String::new()
        } else {
            CStr::from_ptr(filename).to_string_lossy().into_owned()
        };
        let message = if db.is_null() {
            "SQLite connection unavailable".into()
        } else {
            CStr::from_ptr(sqlite3_errmsg(db))
                .to_string_lossy()
                .into_owned()
        };
        format!(
            "SQLite {}",
            json!({"path":if path.is_empty(){&filename}else{path},"code":code&255,"extended_code":code,"phase":phase,"sql":sql,"message":message})
        )
    }
}
impl Connection {
    pub fn open(path: &str, flags: i32) -> Result<Rc<Self>, String> {
        let name = CString::new(path).map_err(|_| "Invalid SQLite path")?;
        let mut raw = std::ptr::null_mut();
        // SAFETY: open initializes raw; the terminated name lives through the
        // call. Failed handles are diagnosed before they are closed.
        unsafe {
            if sqlite3_open_v2(name.as_ptr(), &mut raw, flags, std::ptr::null()) != 0 {
                let failure = error(raw, "open", "", path);
                if !raw.is_null() {
                    sqlite3_close(raw);
                }
                return Err(failure);
            }
            sqlite3_extended_result_codes(raw, 1);
            sqlite3_busy_timeout(raw, 2000);
        }
        Ok(Rc::new(Self { raw }))
    }
    pub fn exec(&self, sql: &str) -> Result<(), String> {
        let bytes = CString::new(sql).map_err(|_| "Invalid SQLite SQL")?;
        let mut message = std::ptr::null_mut();
        // SAFETY: the connection and SQL remain live; no callback borrows user
        // state. SQLite's allocated message is freed with its own allocator.
        unsafe {
            if sqlite3_exec(
                self.raw,
                bytes.as_ptr(),
                None,
                std::ptr::null_mut(),
                &mut message,
            ) != 0
            {
                let phase = if sql.starts_with("BEGIN") {
                    "begin"
                } else if sql.starts_with("COMMIT") {
                    "commit"
                } else if sql.starts_with("ROLLBACK") {
                    "rollback"
                } else {
                    "exec"
                };
                let failure = error(self.raw, phase, sql, "");
                sqlite3_free(message.cast());
                return Err(failure);
            }
        }
        Ok(())
    }
    pub fn prepare(self: &Rc<Self>, sql: &str) -> Result<Statement, String> {
        let bytes = CString::new(sql).map_err(|_| "Invalid SQLite SQL")?;
        let mut raw = std::ptr::null_mut();
        // SAFETY: SQLite prepares a statement tied to this live Rc connection;
        // the new Statement retains its own owner and finalizes before close.
        unsafe {
            if sqlite3_prepare_v2(self.raw, bytes.as_ptr(), -1, &mut raw, std::ptr::null_mut()) != 0
            {
                return Err(error(self.raw, "prepare", sql, ""));
            }
        }
        Ok(Statement {
            connection: self.clone(),
            raw,
            sql: sql.into(),
        })
    }
}
pub struct Statement {
    pub connection: Rc<Connection>,
    pub raw: *mut RawStatement,
    pub sql: String,
}
impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner of raw; connection remains live during drop.
        unsafe {
            sqlite3_finalize(self.raw);
        }
    }
}
impl Statement {
    pub fn bind(&self, index: i32, value: &Value) -> Result<(), String> {
        // SAFETY: index/value are passed to SQLite's checked bind API. Text uses
        // SQLITE_TRANSIENT (-1), so SQLite copies bytes before this call returns.
        let rc = unsafe {
            match value {
                Value::Null => sqlite3_bind_null(self.raw, index),
                Value::Bool(v) => sqlite3_bind_int64(self.raw, index, i64::from(*v)),
                Value::Number(v) => {
                    if let Some(n) = v.as_i64() {
                        sqlite3_bind_int64(self.raw, index, n)
                    } else if let Some(n) = v.as_u64() {
                        sqlite3_bind_int64(self.raw, index, n as i64)
                    } else {
                        sqlite3_bind_double(
                            self.raw,
                            index,
                            v.as_f64().ok_or("Invalid SQLite number")?,
                        )
                    }
                }
                Value::String(v) => sqlite3_bind_text(
                    self.raw,
                    index,
                    v.as_ptr().cast(),
                    v.len().try_into().map_err(|_| "SQLite text too large")?,
                    -1,
                ),
                _ => return Err("Invalid SQLite binding".into()),
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(error(self.connection.raw, "bind", &self.sql, ""))
        }
    }
    pub fn bind_all(&self, values: &[Value]) -> Result<(), String> {
        for (i, v) in values.iter().enumerate() {
            self.bind(i as i32 + 1, v)?;
        }
        Ok(())
    }
    pub fn named(&self, name: &str, value: &Value) -> Result<(), String> {
        let name = CString::new(name).map_err(|_| "Invalid parameter name")?;
        // SAFETY: the statement is live and name is a terminated immutable string.
        let index = unsafe { sqlite3_bind_parameter_index(self.raw, name.as_ptr()) };
        self.bind(index, value)
    }
    pub fn step(&self) -> Result<bool, String> {
        // SAFETY: this live statement remains exclusively used by the input call.
        match unsafe { sqlite3_step(self.raw) } {
            100 => Ok(true),
            101 => Ok(false),
            _ => Err(error(self.connection.raw, "step", &self.sql, "")),
        }
    }
    pub fn reset(&self) {
        // SAFETY: no borrowed SQLite column text survives this call; all columns
        // are copied into Rust Values before reset or finalization.
        unsafe {
            sqlite3_reset(self.raw);
            sqlite3_clear_bindings(self.raw);
        }
    }
    pub fn row(&self) -> Result<Vec<Value>, String> {
        // SAFETY: called only after step returned SQLITE_ROW. SQLite owns valid
        // column buffers until the next step/reset; copy them synchronously.
        unsafe {
            let count = sqlite3_column_count(self.raw);
            let mut row = Vec::with_capacity(count as usize);
            for column in 0..count {
                row.push(match sqlite3_column_type(self.raw, column) {
                    1 => json!(sqlite3_column_int64(self.raw, column)),
                    2 => json!(sqlite3_column_double(self.raw, column)),
                    3 => {
                        let text = sqlite3_column_text(self.raw, column);
                        if text.is_null() {
                            return Err("SQLite text unavailable".into());
                        }
                        json!(
                            CStr::from_ptr(text.cast())
                                .to_str()
                                .map_err(|_| "Invalid SQLite UTF-8")?
                        )
                    }
                    5 => Value::Null,
                    _ => return Err("Unsupported SQLite column type".into()),
                });
            }
            Ok(row)
        }
    }
    pub fn rows(&self, limit: usize, capacity_error: &str) -> Result<Vec<Vec<Value>>, String> {
        let mut rows = Vec::new();
        while self.step()? {
            if rows.len() >= limit {
                return Err(capacity_error.into());
            }
            rows.push(self.row()?);
        }
        Ok(rows)
    }
}
