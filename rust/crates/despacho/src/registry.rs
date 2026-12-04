//! Marca do aviso no registro de executores (`leader_kit.mark_notice`).
//!
//! Spec #21 L33: BLOQUEIO marca o executor bloqueado; `pronto` limpa a marca. Sobe da pasta do
//! executor ate o registro do projeto. Nunca falha: o aviso ao lider e o que importa.
use serde_json::{json, Value};
use std::path::Path;
use std::ffi::OsStr;
use watchdog_base::disk::{py_path_str, resolve, write_atomic_at, MAX_READ};
use watchdog_base::panelock::PaneLocks;
use watchdog_base::pyjson::{dumps, STATE};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Pronto,
    Bloqueio,
}

enum Step {
    Marked,
    NoMatch,
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub(crate) fn arrived(record: &mut serde_json::Map<String, Value>) {
    if let Some(error) = record.shift_remove("error").filter(|v| !v.is_null() && v != "") {
        record.entry("error_history").or_insert_with(|| json!([]))
            .as_array_mut().unwrap().push(error);
    }
    record.insert("state".into(), json!("ready"));
    record.insert("operation".into(), Value::Null);
    record.shift_remove("delivery_status");
}

fn needs_recovery(record: &Value) -> bool {
    let notice = record["ready"].as_object().is_some_and(|v| !v.is_empty());
    let receipt = record["contract_receipt"].as_str().is_some_and(|path| {
        watchdog_base::disk::read_regular(Path::new(path), MAX_READ).ok()
            .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok()) == Some(json!(true))
    });
    (notice || receipt) && (record["state"] != "ready"
        || record.get("error").is_some_and(|v| !v.is_null() && v != "")
        || record["session"].as_str().is_none_or(str::is_empty))
}

/// Positive delivery receipts are merged under the registry lock, preserving concurrent notices/checks.
pub(crate) fn recover(locks: &PaneLocks, herdr_bin: &OsStr, repo: &Path, data: Value) -> Result<Value, String> {
    if !data["executors"].as_array().is_some_and(|rows| rows.iter().any(needs_recovery)) {
        return Ok(data);
    }
    let _held = locks.hold(&format!("kit:{}", py_path_str(repo)), None, None)
        .map_err(|_| "trava".to_string())?;
    let target = repo.join(".watchdog/executors.json");
    let raw = watchdog_base::disk::read_regular(&target, MAX_READ).map_err(|e| e.to_string())?;
    let mut data: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let version_ok = data["version"].as_f64() == Some(1.0) || data["version"] == Value::Bool(true);
    if !version_ok || data["project"].as_str() != Some(py_path_str(repo).as_str()) {
        return Err("Registro de executores pertence a outro projeto ou versão".into());
    }
    let mut changed = false;
    for record in data["executors"].as_array_mut().ok_or("executors")? {
        if !needs_recovery(record) { continue; }
        let before = record.clone();
        arrived(record.as_object_mut().ok_or("registro")?);
        if record["session"].as_str().is_none_or(str::is_empty) {
            let api = watchdog_base::herdr::Herdr::new(herdr_bin, record["herdr_session"].as_str().map(String::from));
            if let Some(pane) = record["pane"].as_str() {
                if let Ok(live) = api.pane_get(pane) {
                    let live = &live["pane"];
                    if live["terminal_id"] == record["terminal"]
                        && live["agent"].as_str() == Some(record["harness"].as_str().unwrap_or("codex"))
                        && live["agent_session"]["kind"] == "id" {
                        record["session"] = live["agent_session"]["value"].clone();
                    }
                }
            }
        }
        changed |= *record != before;
    }
    if changed { write_atomic_at(&target, dumps(&data, STATE).as_bytes()).map_err(|e| e.to_string())?; }
    Ok(data)
}

fn mark_in(
    locks: &PaneLocks,
    folder: &Path,
    target: &Path,
    pane: &str,
    ticket: &str,
    event: Event,
    detail: &str,
) -> Result<Step, String> {
    let _held = locks
        .hold(&format!("kit:{}", py_path_str(folder)), None, None)
        .map_err(|_| "trava".to_string())?;
    let raw = watchdog_base::disk::read_regular(target, MAX_READ).map_err(|e| e.to_string())?;
    let mut data: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let version_ok = data.get("version").and_then(Value::as_f64) == Some(1.0);
    if !version_ok
        || data.get("project").and_then(Value::as_str) != Some(py_path_str(folder).as_str())
    {
        return Err("Registro de executores pertence a outro projeto ou versão".into());
    }
    let executors = data
        .get_mut("executors")
        .and_then(Value::as_array_mut)
        .ok_or("executors")?;
    let positions: Vec<usize> = executors
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.get("pane").and_then(Value::as_str) == Some(pane)
                && r.get("ticket").and_then(Value::as_str) == Some(ticket)
        })
        .map(|(i, _)| i)
        .collect();
    if positions.len() != 1 {
        return Ok(Step::NoMatch);
    }
    let record = executors[positions[0]].as_object_mut().ok_or("registro")?;
    arrived(record);
    let at = serde_json::Number::from_f64(now())
        .map(Value::Number)
        .unwrap_or(Value::Null);
    match event {
        Event::Bloqueio => {
            record.insert("blocked".into(), json!({"reason": detail, "at": at}));
        }
        Event::Pronto => {
            record.shift_remove("blocked");
            record.insert("ready".into(), json!({"commit": detail, "at": at}));
        }
    }
    write_atomic_at(target, dumps(&data, STATE).as_bytes()).map_err(|e| e.to_string())?;
    Ok(Step::Marked)
}

pub fn mark_notice(
    locks: &PaneLocks,
    start: &Path,
    pane: &str,
    ticket: &str,
    event: Event,
    detail: &str,
) -> bool {
    let start = resolve(start);
    for folder in start.ancestors() {
        let target = folder.join(".watchdog/executors.json");
        if !target.is_file() {
            continue;
        }
        return match mark_in(locks, folder, &target, pane, ticket, event, detail) {
            Ok(Step::Marked) => true,
            Ok(Step::NoMatch) => continue,
            Err(_) => false,
        };
    }
    false
}

/// Progress reads the panel checkout and its explicitly declared integration checkout, once per id.
/// Only positive arrival evidence is reconciled under lock; panes are never mutated.
pub fn panel_records(repo: &Path, locks: &PaneLocks, herdr_bin: &OsStr) -> (Vec<Value>, Vec<String>) {
    let repo = resolve(repo);
    let mut sources = vec![repo.clone()];
    if let Ok(raw) = watchdog_base::disk::read_regular(&repo.join("AGENTS.md"), MAX_READ) {
        let text = String::from_utf8_lossy(&raw);
        let mut dispatch = false;
        for line in text.lines() {
            if line.starts_with("## ") {
                dispatch = line.trim() == "## Dispatch";
            }
            if dispatch {
                if let Some(path) = line.strip_prefix("Checkout de integração:") {
                    let path = resolve(&repo.join(path.trim().trim_matches('`')));
                    if path.is_dir() && !sources.contains(&path) {
                        sources.push(path);
                    }
                    break;
                }
            }
        }
    }
    let (mut records, mut errors, mut seen) = (vec![], vec![], std::collections::HashSet::new());
    for source in sources {
        let target = source.join(".watchdog/executors.json");
        if !target.exists() {
            continue;
        }
        let read = || -> Result<Value, String> {
            let raw =
                watchdog_base::disk::read_regular(&target, MAX_READ).map_err(|e| e.to_string())?;
            let data: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
            if data["version"].as_f64() != Some(1.0)
                || data["project"].as_str() != Some(py_path_str(&source).as_str())
            {
                return Err("Registro de executores pertence a outro projeto ou versão".into());
            }
            if !data["executors"].is_array() {
                return Err("executors não é uma lista".into());
            }
            recover(locks, herdr_bin, &source, data)
        };
        match read() {
            Ok(data) => {
                for record in data["executors"].as_array().unwrap() {
                    if let Some(id) = record.get("id").filter(|id| !id.is_null()) {
                        if !seen.insert(id.to_string()) {
                            continue;
                        }
                    }
                    records.push(record.clone());
                }
            }
            Err(error) => errors.push(format!(
                "Registro de agentes · {} · {error}",
                source.display()
            )),
        }
    }
    (records, errors)
}
