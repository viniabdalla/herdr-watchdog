//! Entrega parada avisa o Vini, nao o pane (spec #66, "Entrega parada avisa o Vini, nao o pane"; porta de
//! `excerpt`, `stalled`, `announce` e `notice_of` de `pane_delivery.py`).
//!
//! Depois de dois minutos aguardando o compositor ou parada, a entrega aparece no Tasks e no Progress e
//! dispara UMA notificacao de desktop. A notificacao vai ao desktop, nunca a um pane.
use crate::job::*;
use serde_json::Value;
use std::path::Path;
use watchdog_base::git::notify_send;

/// Dois minutos aguardando ou parada.
pub const STALL_AFTER: f64 = 120.0;
const EXCERPT: usize = 60;

/// O comeco do texto: espacos recolhidos, no maximo 60 caracteres, depois reticencias.
pub fn excerpt(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= EXCERPT {
        return flat;
    }
    let head: String = flat.chars().take(EXCERPT).collect();
    format!("{}…", head.trim_end())
}

pub fn release_text(pane: &str) -> String {
    format!("esvazie o compositor ou aperte Enter no pane {pane}")
}

fn stamp(job: &Job, key: &str) -> Option<f64> {
    job.get(key).and_then(Value::as_f64).filter(|t| *t != 0.0)
}

/// Quando a entrega comecou a esperar (`waiting`) ou a ficar parada (`held`); outras fases nao estao paradas.
pub fn stalled_since(job: &Job) -> Option<f64> {
    match job.get("phase").and_then(Value::as_str) {
        Some("held") => stamp(job, "held_at").or_else(|| stamp(job, "last_progress_at")),
        Some("waiting") => stamp(job, "created_at").or_else(|| stamp(job, "last_progress_at")),
        _ => None,
    }
}

pub fn stalled(job: &Job) -> bool {
    stalled_since(job).is_some_and(|since| now() - since >= STALL_AFTER)
}

/// (titulo, corpo) da notificacao de uma entrega parada.
fn notice_of(job: &Job) -> Res<(String, String)> {
    let state = if job.get("phase").and_then(Value::as_str) == Some("held") {
        "parada"
    } else {
        "aguardando o compositor"
    };
    let pane = text_field(job, "pane")?;
    let text = text_field(job, "text")?;
    Ok((
        format!("Entrega {state} · {pane}"),
        format!("{} — {}", excerpt(&text), release_text(&pane)),
    ))
}

/// Uma notificacao de desktop por entrega parada, gravada antes da chamada para nunca se repetir. Um desktop
/// sem `notify-send` nao muda nada: a entrega segue e as linhas do Tasks e do Progress ficam.
pub(crate) fn announce(job: &mut Job, path: &Path) -> Res<()> {
    if truthy(job.get("notified_at")) || !stalled(job) {
        return Ok(());
    }
    set(job, "notified_at", number(now()));
    atomic_job(path, job)?;
    let (title, body) = notice_of(job)?;
    let _ = notify_send(&title, &body);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn job(value: Value) -> Job {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn the_excerpt_collapses_whitespace_and_cuts_at_sixty_characters() {
        // ticket #69, criterio 1: "the beginning of its text".
        assert_eq!(excerpt("a\n  b"), "a b");
        assert_eq!(excerpt(&"x".repeat(60)), "x".repeat(60));
        assert_eq!(
            excerpt(&format!("{} {}", "x".repeat(59), "yy")),
            format!("{}…", "x".repeat(59))
        );
    }

    #[test]
    fn only_waiting_or_held_for_two_minutes_is_stalled() {
        // spec #66: "Depois de dois minutos aguardando ou parada".
        let old = now() - 300.0;
        assert!(stalled(&job(
            json!({"phase": "waiting", "created_at": old})
        )));
        assert!(stalled(&job(json!({"phase": "held", "held_at": old}))));
        assert!(!stalled(&job(
            json!({"phase": "waiting", "created_at": now() - 5.0})
        )));
        assert!(!stalled(&job(json!({"phase": "sent", "created_at": old}))));
    }
}

/// Read-only panel view. A vanished or malformed record is skipped; no watcher or notification starts.
pub fn panel_lines(root: &Path) -> Vec<String> {
    use watchdog_base::disk::{read_regular, MAX_READ};
    let mut found = Vec::new();
    for path in watchdog_base::disk::directory_entries(root) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !(name.ends_with(".pending.json")
            || (name.contains(".queued.") && name.ends_with(".json")))
        {
            continue;
        }
        let Some(job) = read_regular(&path, MAX_READ)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v.as_object().cloned())
        else {
            continue;
        };
        if !stalled(&job) {
            continue;
        }
        let (Some(pane), Some(text)) = (
            job.get("pane").and_then(Value::as_str),
            job.get("text").and_then(Value::as_str),
        ) else {
            continue;
        };
        let phase = if job.get("phase").and_then(Value::as_str) == Some("held") {
            "parada"
        } else {
            "aguardando o compositor"
        };
        found.push((
            stalled_since(&job).unwrap_or_default(),
            format!("{pane} · {phase} · {}", excerpt(text)),
            format!("  libera: {}", release_text(pane)),
        ));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    if found.is_empty() {
        return vec![];
    }
    let mut lines = vec![format!("ENTREGAS PARADAS ({})", found.len())];
    for (_, title, release) in found {
        lines.extend([title, release]);
    }
    lines
}

/// Read-only panel projection. Never acquires a delivery lock: the watcher may
/// hold it while waiting for a human draft. Only Entrega interprets job phases.
#[derive(Clone)]
pub struct HeldDelivery {
    pub id: String,
    pub pane: String,
    pub session: Option<String>,
    pub line: String,
    pub since: f64,
}

pub fn panel_deliveries(entrega: &crate::Entrega) -> Vec<HeldDelivery> {
    let mut result = vec![];
    let Ok(entries) = std::fs::read_dir(entrega.locks.root()) else { return result };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name.ends_with(".pending.json") || (name.contains(".queued.") && name.ends_with(".json"))) { continue; }
        let Ok(job) = load_job(&path) else { continue };
        if !stalled(&job) { continue; }
        let Some(since) = stalled_since(&job) else { continue };
        let pane = job.get("pane").and_then(Value::as_str).unwrap_or("").to_string();
        let phase = if job.get("phase").and_then(Value::as_str) == Some("held") { "parada" } else { "aguardando o compositor" };
        let text = job.get("text").and_then(Value::as_str).unwrap_or("");
        let line = format!("Entrega {phase} · {pane} · {} · {}", excerpt(text), release_text(&pane));
        result.push(HeldDelivery { id: crate::recovery::delivery_id(&job, &path_str(&path)), pane,
            session: job.get("session").and_then(Value::as_str).map(str::to_string), line, since });
    }
    result.sort_by(|a, b| a.since.total_cmp(&b.since).then(a.id.cmp(&b.id)));
    result
}
