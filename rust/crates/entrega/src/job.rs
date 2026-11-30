//! O registro de uma entrega: o mesmo objeto JSON do Python, na mesma ordem de campos.
use serde_json::{Map, Value};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use watchdog_base::disk::{self, MAX_READ};
use watchdog_base::pyjson::{dumps, Options, STATE};

pub type Job = Map<String, Value>;

/// Falha de qualquer categoria do Python (`RuntimeError`, `OSError`, `KeyError`...), so com a mensagem.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// `DeliveryPending`: guardada, nao e confirmacao nem falha.
    Pending(String),
    Error(String),
}

pub type Res<T> = Result<T, Failure>;

impl Failure {
    pub fn message(&self) -> &str {
        match self {
            Failure::Pending(m) | Failure::Error(m) => m,
        }
    }
}

pub fn err<T>(message: impl Into<String>) -> Res<T> {
    Err(Failure::Error(message.into()))
}

pub fn io(error: std::io::Error, path: &Path) -> Failure {
    Failure::Error(disk::os_error_message(&error, Some(path)))
}

/// `time.time()`.
pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn number(value: f64) -> Value {
    serde_json::Number::from_f64(value).map(Value::Number).unwrap_or(Value::Null)
}

/// `store.atomic(path, value)`.
pub fn atomic(path: &Path, value: &Value) -> Res<()> {
    disk::write_atomic_at(path, dumps(value, STATE).as_bytes()).map_err(|e| io(e, path))
}

pub fn atomic_job(path: &Path, job: &Job) -> Res<()> {
    atomic(path, &Value::Object(job.clone()))
}

pub fn read_text(path: &Path) -> Res<String> {
    let raw = disk::read_regular(path, MAX_READ).map_err(|e| io(e, path))?;
    String::from_utf8(raw).map_err(|e| Failure::Error(format!("'utf-8' codec can't decode: {e}")))
}

/// `json.loads(path.read_text())`.
pub fn load(path: &Path) -> Res<Value> {
    serde_json::from_str(&read_text(path)?).map_err(|e| Failure::Error(e.to_string()))
}

pub fn load_job(path: &Path) -> Res<Job> {
    match load(path)? {
        Value::Object(map) => Ok(map),
        _ => err("registro de entrega invalido"),
    }
}

/// `job['x']` com o `KeyError` do Python.
pub fn field<'a>(map: &'a Map<String, Value>, key: &str) -> Res<&'a Value> {
    map.get(key).ok_or_else(|| Failure::Error(format!("'{key}'")))
}

pub fn text_field(map: &Map<String, Value>, key: &str) -> Res<String> {
    Ok(field(map, key)?.as_str().unwrap_or_default().to_string())
}

/// `bool(value)` do Python.
pub fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

pub fn set(map: &mut Job, key: &str, value: Value) {
    map.insert(key.to_string(), value);
}

pub fn pop(map: &mut Job, key: &str) {
    map.shift_remove(key);
}

pub fn keys_len(job: &Job) -> usize {
    job.get("keys").and_then(Value::as_array).map(Vec::len).unwrap_or(0)
}

/// `json.dumps(value, sort_keys=True)` com os separadores do Python.
pub const SORTED: Options = Options { indent: None, ensure_ascii: true, sort_keys: true };

pub fn s(value: &str) -> Value {
    Value::String(value.to_string())
}

pub fn path_str(path: &Path) -> String {
    disk::py_path_str(path)
}
