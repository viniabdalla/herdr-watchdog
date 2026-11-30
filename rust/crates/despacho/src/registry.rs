//! Marca do aviso no registro de executores (`leader_kit.mark_notice`).
//!
//! Spec #21 L33: BLOQUEIO marca o executor bloqueado; `pronto` limpa a marca. Sobe da pasta do
//! executor ate o registro do projeto. Nunca falha: o aviso ao lider e o que importa.
use serde_json::{json, Value};
use std::path::Path;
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
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn mark_in(locks: &PaneLocks, folder: &Path, target: &Path, pane: &str, ticket: &str, event: Event, detail: &str) -> Result<Step, String> {
    let _held = locks.hold(&format!("kit:{}", py_path_str(folder)), None, None).map_err(|_| "trava".to_string())?;
    let raw = watchdog_base::disk::read_regular(target, MAX_READ).map_err(|e| e.to_string())?;
    let mut data: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let version_ok = data.get("version").and_then(Value::as_f64) == Some(1.0);
    if !version_ok || data.get("project").and_then(Value::as_str) != Some(py_path_str(folder).as_str()) {
        return Err("Registro de executores pertence a outro projeto ou versão".into());
    }
    let executors = data.get_mut("executors").and_then(Value::as_array_mut).ok_or("executors")?;
    let positions: Vec<usize> = executors
        .iter()
        .enumerate()
        .filter(|(_, r)| r.get("pane").and_then(Value::as_str) == Some(pane) && r.get("ticket").and_then(Value::as_str) == Some(ticket))
        .map(|(i, _)| i)
        .collect();
    if positions.len() != 1 {
        return Ok(Step::NoMatch);
    }
    let record = executors[positions[0]].as_object_mut().ok_or("registro")?;
    let at = serde_json::Number::from_f64(now()).map(Value::Number).unwrap_or(Value::Null);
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

pub fn mark_notice(locks: &PaneLocks, start: &Path, pane: &str, ticket: &str, event: Event, detail: &str) -> bool {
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
