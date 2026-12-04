//! Executor status and Unblock requests. Progress delegates registry rules here, and delivery to Entrega.
use serde_json::Value;
use std::path::Path;
use watchdog_base::{disk::py_path_str, herdr::Herdr};
use watchdog_todo::{dispatch_preview::Classified, snapshot::Task};

pub const RULE: &str = "Se a decisão não muda o desenho, decida você e me conte depois o que fez. Só me pergunte se for imperativo (desenho, escopo, push, deploy, envio externo, perda de dados, merge na main); nesse caso, traga sua sugestão de desbloqueio e adiante o que puder.";
pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Herdr failures can be JSON envelopes or historical Python dict representations (#93 L27).
pub fn error_text(raw: &str) -> String {
    if let Some(start) = raw.find('{') {
        if let Ok(mut value) = serde_json::from_str::<Value>(&raw[start..]) {
            while value.is_object() {
                value = value.get("message").or_else(|| value.get("error")).cloned().unwrap_or(Value::Null);
            }
            if let Some(message) = value.as_str().filter(|s| !s.is_empty()) { return message.into(); }
        }
        // Old Python records used str(error_dict), with single-quoted keys and strings.
        if let Some((_, tail)) = raw[start..].split_once("'message'") {
            if let Some((_, tail)) = tail.split_once(':') {
                let mut chars = tail.trim_start().chars();
                if let Some(quote @ ('\'' | '"')) = chars.next() {
                    let mut message = String::new();
                    let mut escaped = false;
                    for c in chars {
                        if escaped {
                            message.push(match c { 'n' => '\n', 'r' => '\r', 't' => '\t', c => c });
                            escaped = false;
                        } else if c == '\\' { escaped = true; }
                        else if c == quote { return message; }
                        else { message.push(c); }
                    }
                }
            }
        }
    }
    raw.into()
}

pub fn pane_is_live(record: &Value, pane: Option<&Value>) -> bool {
    pane.is_some_and(|p| p["terminal_id"] == record["terminal"])
}
pub fn short_tab(tab: &str) -> &str {
    if tab.is_empty() {
        "—"
    } else {
        tab.rsplit(':').next().unwrap_or(tab)
    }
}
pub fn rule(pane: &str) -> String {
    format!("Desbloqueie e responda a ele no pane {pane}. {RULE}")
}
pub fn prompt(root: &Path, repo: &Path, record: &Value, reason: &str) -> String {
    let pane = text(record, "pane");
    let pane = if pane.is_empty() { "—" } else { pane };
    let contract = text(record, "contract");
    let contract = if contract.is_empty() {
        "indisponível"
    } else {
        contract
    };
    let project = text(record, "project");
    let project = if project.is_empty() {
        py_path_str(repo)
    } else {
        project.into()
    };
    let command = format!(
        "{} kit desbloquear --repo {} --grupo {} --ticket {}",
        root.join("watchdog").display(),
        crate::kit::quote(&project),
        text(record, "group"),
        text(record, "ticket")
    );
    format!("[Unblock · {}] O executor em {pane} (aba {}) está bloqueado: \"{reason}\". Contrato: {contract}. {} Depois de responder, limpe o bloqueio: {command}", text(record,"ticket"), short_tab(text(record,"tab")), rule(pane))
}
pub fn queue_prompt(repo: &Path, entry: &Classified) -> (String, String) {
    let note = if entry.label == "livre" {
        "aguardando executor"
    } else {
        entry.label
    };
    let detail = if entry.details.is_empty() {
        String::new()
    } else {
        format!(" · {}", entry.details.join("; "))
    };
    let reason = format!("{note}{detail}");
    (format!("{} · na fila · {reason}",entry.title), format!("[Unblock · {}] A tarefa está na fila: \"{reason}\". TODO: {}. Veja se ela pode começar agora ou o que falta. {}",entry.title,repo.join("TODO.md").display(),rule("do executor, quando houver")))
}
/// A closed/replaced pane is history after arrival; an unconfirmed failure remains visible.
pub fn state(record: &Value, pane: Option<&Value>, task: Option<&Task>) -> Option<&'static str> {
    let same = pane_is_live(record, pane);
    let ready = record["ready"].as_object().is_some_and(|v| !v.is_empty());
    if !same {
        return (record["state"] == "failed" && !ready).then_some("blocked");
    }
    let pane = pane.unwrap();
    let status = text(pane, "agent_status");
    let now = watchdog_base::clock::epoch_seconds();
    let block = record
        .get("blocked")
        .filter(|v| v.is_object() && !v.as_object().unwrap().is_empty());
    let at = record["blocked"]["at"].as_f64().unwrap_or(0.0);
    let answered = status == "working" && now - at > 60.0;
    Some(
        if status == "blocked" || (record["state"] == "failed" && !ready) || (block.is_some() && !answered) {
            "blocked"
        } else if status == "working" {
            "working"
        } else if task.is_some_and(|t| t.done)
            || record["ready"]["at"].as_f64().is_some_and(|r| r >= at)
        {
            "done"
        } else {
            "idle"
        },
    )
}
pub fn close(api: &Herdr, pane: &str, terminal: &str, ticket: &str) -> Result<String, String> {
    let p = api.pane_get(pane).map_err(|e| e.to_string())?;
    if text(&p["pane"], "terminal_id") != terminal {
        return Err(format!("O pane {pane} mudou; nada foi fechado"));
    }
    if !["idle", "done"].contains(&text(&p["pane"], "agent_status")) {
        return Err(format!("{ticket} voltou a trabalhar; nada foi fechado"));
    }
    api.pane_close(pane).map_err(|e| e.to_string())?;
    Ok(format!("{ticket} fechado ({pane})"))
}
