//! Bounded, read-only native activity for the conversation currently in a pane.
//! A different session never inherits usage or a successful checklist from the previous one.
use crate::{engine::Engine, link, transcripts::Reader, Binding};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Default)]
pub struct View {
    pub current: String,
    pub steps: Vec<(String, String)>,
    pub context: Option<f64>,
    pub window: Option<f64>,
}
#[derive(Default)]
pub struct Progress {
    source: Option<(String, String, String)>,
    reader: Option<Reader>,
    view: View,
    pending: HashMap<String, (String, Option<Vec<(String, String)>>)>,
    applied: HashSet<String>,
    turn: String,
    wrong_source: bool,
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
impl Progress {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    fn turn(&mut self, id: &str) {
        if self.turn != id {
            self.turn = id.into();
            self.view.steps.clear();
            self.pending.clear();
        }
    }
    fn call(&mut self, id: &str, name: &str, data: &Value) {
        if id.is_empty() || id.len() > 256 || self.applied.contains(id) {
            return;
        }
        let key = if name == "update_plan" {
            "plan"
        } else {
            "todos"
        };
        let steps = data[key]
            .as_array()
            .filter(|a| a.len() <= 256)
            .and_then(|a| {
                let mut total = 0;
                a.iter()
                    .map(|v| {
                        let text = v[if name == "update_plan" {
                            "step"
                        } else {
                            "content"
                        }]
                        .as_str()?;
                        let status = v["status"].as_str()?;
                        total += text.len();
                        if text.trim().is_empty()
                            || text.chars().count() > 2000
                            || total > 32768
                            || !["pending", "in_progress", "completed"].contains(&status)
                        {
                            return None;
                        }
                        Some((text.into(), status.into()))
                    })
                    .collect::<Option<Vec<_>>>()
            });
        if self.pending.len() >= 128 {
            self.pending.clear();
        }
        self.pending.insert(id.into(), (name.into(), steps));
    }
    fn result(&mut self, id: &str, output: &Value, error: bool) {
        let Some((name, steps)) = self.pending.remove(id) else {
            return;
        };
        let text = output.as_str().unwrap_or("");
        let success = if name == "update_plan" {
            text.trim() == "Plan updated"
        } else {
            text.starts_with("Todos have been modified successfully.")
        };
        if error || !success {
            return;
        }
        if self.applied.len() >= 4096 {
            self.applied.clear();
        }
        self.applied.insert(id.into());
        self.view.steps = steps.unwrap_or_default();
    }
    fn feed(&mut self, row: &Value, binding: &Binding) {
        if row["isSidechain"] == true || row.get("agentId").is_some_and(|v| !v.is_null()) {
            return;
        }
        let source = s(row, "sessionId");
        let source = if source.is_empty() {
            s(row, "session_id")
        } else {
            source
        };
        if !source.is_empty() && source != binding.session {
            return;
        }
        if binding.kind == "codex" {
            let p = &row["payload"];
            if s(row, "type") == "session_meta" && s(p, "id") != binding.session {
                self.wrong_source = true;
                self.view = View::default();
                self.pending.clear();
            }
            if self.wrong_source {
                return;
            }
            match (s(row, "type"), s(p, "type")) {
                ("turn_context", _) | ("event_msg", "task_started")
                    if !s(p, "turn_id").is_empty() =>
                {
                    self.turn(s(p, "turn_id"))
                }
                ("event_msg", "user_message") => self.turn(&if s(p, "turn_id").is_empty() {
                    row.to_string()
                } else {
                    s(p, "turn_id").into()
                }),
                ("event_msg", "token_count") => {
                    self.view.context = p["info"]["last_token_usage"]["total_tokens"]
                        .as_f64()
                        .or(self.view.context);
                    self.view.window = p["info"]["model_context_window"]
                        .as_f64()
                        .or(self.view.window);
                }
                ("response_item", "function_call")
                    if ["update_plan", "functions.update_plan"].contains(&s(p, "name")) =>
                {
                    let turn = s(&p["internal_chat_message_metadata_passthrough"], "turn_id");
                    if !turn.is_empty() && !self.turn.is_empty() && turn != self.turn {
                        return;
                    }
                    if p.get("namespace")
                        .is_some_and(|v| !v.is_null() && v != "functions")
                    {
                        return;
                    }
                    let data = serde_json::from_str(s(p, "arguments")).unwrap_or(Value::Null);
                    self.call(s(p, "call_id"), "update_plan", &data);
                }
                ("response_item", "function_call_output") => {
                    self.result(s(p, "call_id"), &p["output"], p["is_error"] == true)
                }
                _ => {}
            }
        } else if binding.kind == "claude" {
            let message = &row["message"];
            let content = &message["content"];
            let parts = content.as_array().cloned().unwrap_or_default();
            if s(row, "type") == "user" {
                if parts.iter().any(|v| v["type"] == "tool_result") {
                    for p in &parts {
                        if p["type"] == "tool_result" {
                            self.result(s(p, "tool_use_id"), &p["content"], p["is_error"] == true);
                        }
                    }
                } else if row.get("sourceToolAssistantUUID").is_none()
                    && row["isMeta"] != true
                    && (content.is_string() || parts.iter().any(|p| p["type"] == "text"))
                {
                    self.turn(&if s(row, "uuid").is_empty() {
                        row.to_string()
                    } else {
                        s(row, "uuid").into()
                    });
                }
            } else if s(row, "type") == "assistant" {
                for p in &parts {
                    if p["type"] == "tool_use" && p["name"] == "TodoWrite" {
                        self.call(s(p, "id"), "TodoWrite", &p["input"]);
                    }
                }
                if source == binding.session
                    && message["usage"]["input_tokens"].is_number()
                    && message["usage"]["output_tokens"].is_number()
                {
                    let n = [
                        "input_tokens",
                        "cache_creation_input_tokens",
                        "cache_read_input_tokens",
                    ]
                    .iter()
                    .map(|k| message["usage"][k].as_f64().unwrap_or(0.0))
                    .sum::<f64>();
                    self.view.context = Some(n);
                    self.view.window = Some(
                        if n > 200000.0 || s(message, "model").to_lowercase().contains("1m") {
                            1000000.0
                        } else {
                            200000.0
                        },
                    );
                }
            }
        }
    }
    pub fn poll(&mut self, binding: &Binding) -> View {
        let source = (
            binding.kind.clone(),
            binding.session.clone(),
            binding.history.clone(),
        );
        if self.source.as_ref() != Some(&source) {
            self.clear();
            self.source = Some(source);
            self.reader = Some(Reader::new(&binding.history));
        }
        if binding.history.is_empty() {
            self.clear();
            return View::default();
        }
        let batch = self.reader.as_mut().unwrap().read();
        if !batch.unavailable.is_empty() {
            self.clear();
            return View::default();
        }
        if batch.reset {
            self.view = View::default();
            self.pending.clear();
            self.applied.clear();
            self.turn.clear();
            self.wrong_source = false;
        }
        if batch.discarded {
            self.view.steps.clear();
            self.pending.clear();
            self.turn.clear();
        }
        for row in batch.records {
            self.feed(&row, binding);
        }
        let mut view = self.view.clone();
        if batch.catching_up || batch.incomplete {
            view.steps.clear();
        }
        view.current = view
            .steps
            .iter()
            .find(|(_, s)| s == "in_progress")
            .or_else(|| view.steps.iter().find(|(_, s)| s == "pending"))
            .map(|(t, _)| t.clone())
            .unwrap_or_default();
        view
    }
}

/// Resolve fresh pane identity before reading any transcript. The stored history is never a fallback
/// for a different session; the motor must identify that session first.
pub fn current(engine: &Engine, pane: &str, candidates: &[Binding]) -> Result<Binding, String> {
    link::leader_binding(engine.herdr, pane, candidates)
        .map_err(|e| crate::IdentityError::from(e).to_string())
}
