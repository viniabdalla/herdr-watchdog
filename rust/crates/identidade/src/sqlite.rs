//! Leitura do banco do Left Undone, SOMENTE LEITURA (ficha da Identidade:
//! nunca grava no estado do Left Undone). O banco e aberto com
//! `SQLITE_OPEN_READONLY`: o SQLite recusa qualquer escrita por esta conexao.
//! Liga com a `libsqlite3` do sistema, sem dependencia nova de crate.
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;
use std::ptr;

#[link(name = "sqlite3")]
extern "C" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, n: c_int, stmt: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_bind_text(stmt: *mut c_void, index: c_int, text: *const c_char, n: c_int, destructor: isize) -> c_int;
    fn sqlite3_step(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_finalize(stmt: *mut c_void) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}

const OPEN_READONLY: c_int = 0x1;
const ROW: c_int = 100;
const TRANSIENT: isize = -1;

/// `SELECT <coluna> FROM ... WHERE ...=?` com um parametro de texto; primeira
/// linha, primeira coluna. `None` para erro, tabela ausente, nenhuma linha ou NULL.
pub fn query_text(db_file: &Path, sql: &str, parameter: &str) -> Option<String> {
    let file = CString::new(db_file.to_str()?).ok()?;
    let sql = CString::new(sql).ok()?;
    let parameter = CString::new(parameter).ok()?;
    let mut db = ptr::null_mut();
    let mut stmt = ptr::null_mut();
    let mut answer = None;
    unsafe {
        if sqlite3_open_v2(file.as_ptr(), &mut db, OPEN_READONLY, ptr::null()) == 0 {
            sqlite3_busy_timeout(db, 2000);
            if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, ptr::null_mut()) == 0
                && sqlite3_bind_text(stmt, 1, parameter.as_ptr(), -1, TRANSIENT) == 0
                && sqlite3_step(stmt) == ROW
            {
                let text = sqlite3_column_text(stmt, 0);
                if !text.is_null() {
                    let bytes = std::slice::from_raw_parts(text, sqlite3_column_bytes(stmt, 0) as usize);
                    answer = Some(String::from_utf8_lossy(bytes).into_owned());
                }
            }
        }
        if !stmt.is_null() {
            sqlite3_finalize(stmt);
        }
        if !db.is_null() {
            sqlite3_close(db);
        }
    }
    answer
}
