//! A Entrega contra o dubla do Herdr (`tests/support/herdr_double`), sem relogio injetado: o prazo
//! de 30 s do `aviso` e um parametro (`SendOptions::timeout`), aqui de 1 a 2 s.
//! Cada teste cita a regra que fixa (spec #49, DRAWERS.md ficha "Entrega em panes", docs/dispatch.md).
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use watchdog_base::panelock::PaneLocks;
use watchdog_entrega::{send, Entrega, Outcome, SendError, SendOptions};

struct Rig {
    dir: PathBuf,
    entrega: Entrega,
}

impl Rig {
    fn new(name: &str, pane: Value, extra: Value) -> Rig {
        let dir = std::env::temp_dir().join(format!("wd-entrega-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("double")).unwrap();
        fs::create_dir_all(dir.join("home")).unwrap();
        let mut state = json!({"panes": [pane], "consume_on_enter": true});
        for (k, v) in extra.as_object().unwrap() {
            state[k] = v.clone();
        }
        fs::write(dir.join("double/state.json"), state.to_string()).unwrap();
        fs::write(dir.join("double/calls.jsonl"), "").unwrap();
        let double = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/support/herdr_double/herdr");
        let wrapper = dir.join("herdr");
        fs::write(&wrapper, format!("#!/bin/sh\nHERDR_DOUBLE_DIR='{}' exec python3 '{}' \"$@\"\n", dir.join("double").display(), double.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        let locks = PaneLocks::from_env_values(Some(dir.join("xdg").as_os_str()), Some(dir.join("home").as_os_str()), None);
        Rig { entrega: Entrega { locks, herdr_bin: wrapper.into_os_string(), watcher: None }, dir }
    }

    fn pane(&self) -> Value {
        let state: Value = serde_json::from_str(&fs::read_to_string(self.dir.join("double/state.json")).unwrap()).unwrap();
        state["panes"][0].clone()
    }

    fn calls(&self, verb: &str) -> Vec<Vec<String>> {
        fs::read_to_string(self.dir.join("double/calls.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect::<Vec<_>>())
            .filter(|args| args[0] == "pane" && args[1] == verb)
            .collect()
    }

    fn keys(&self) -> Vec<String> {
        self.calls("send-keys").into_iter().map(|c| c[3].clone()).collect()
    }

    fn records(&self, pattern: &str) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = fs::read_dir(self.entrega.locks.root())
            .map(|d| d.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.to_string_lossy().contains(pattern)).collect())
            .unwrap_or_default();
        found.sort();
        found
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn pane(agent: &str, status: &str, draft: &str) -> Value {
    json!({"pane_id": "w1:p1", "terminal_id": "T1", "workspace_id": "w1", "tab_id": "t1", "agent": agent,
           "agent_status": status, "session": "s-1", "draft": draft, "screen": "", "submitted": []})
}

fn options(seconds: u64) -> SendOptions {
    SendOptions { timeout: Duration::from_secs(seconds), background: false, enter: "Enter".into() }
}

#[test]
fn an_empty_composer_gets_the_whole_text_then_one_enter_and_consumption_is_confirmed() {
    // spec #49 story 22: paste, check the whole text, Enter, confirm consumption.
    let rig = Rig::new("empty", pane("codex", "idle", ""), json!({}));
    assert_eq!(send(&rig.entrega, "w1:p1", "T9 pronto, texto intacto", None, &options(5)), Ok(Outcome::Consumed));
    assert_eq!(rig.pane()["submitted"], json!(["T9 pronto, texto intacto"]));
    assert_eq!(rig.calls("send-text").len(), 1);
    assert_eq!(rig.keys(), ["Enter"]);
    assert!(rig.records(".pending.json").is_empty(), "a consumed delivery leaves no record");
}

#[test]
fn a_busy_codex_gets_tab_as_the_second_key_for_a_plain_notice() {
    // DRAWERS.md Entrega, fluxo: Tab only for a plain notice to a busy Codex.
    let rig = Rig::new("tab", pane("codex", "working", ""), json!({"needs_tab": true}));
    assert_eq!(send(&rig.entrega, "w1:p1", "Aviso integro", None, &options(5)), Ok(Outcome::Consumed));
    assert_eq!(rig.keys(), ["Enter", "Tab"]);
}

#[test]
fn slash_and_dollar_messages_never_get_tab_even_for_a_busy_codex() {
    // acceptance (T30): never `/...` or `$...`; Tab would queue a TUI command instead of running it.
    for text in ["/goal meta", "$skill agora"] {
        let rig = Rig::new("slash", pane("codex", "working", ""), json!({"needs_tab": true}));
        let result = send(&rig.entrega, "w1:p1", text, None, &options(5));
        assert!(matches!(result, Err(SendError::Failed(_))), "{result:?}");
        assert!(!rig.keys().contains(&"Tab".to_string()), "{text}: {:?}", rig.keys());
        assert_eq!(rig.pane()["draft"], text, "the draft is left as it is");
        assert_eq!(rig.pane()["submitted"], json!([]));
    }
}

#[test]
fn a_human_draft_is_never_overwritten_and_the_delivery_is_saved_for_later() {
    // spec #49 story 23 / DRAWERS.md Entrega "never does": overwrite a person's draft.
    let rig = Rig::new("draft", pane("codex", "idle", "rascunho humano"), json!({}));
    let result = send(&rig.entrega, "w1:p1", "aviso", None, &options(1));
    match result {
        Err(SendError::Pending(message)) => assert!(message.starts_with("Entrega guardada, aguardando confirmação em "), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(rig.pane()["draft"], "rascunho humano");
    assert!(rig.calls("send-text").is_empty());
    let saved: Value = serde_json::from_str(&fs::read_to_string(&rig.records(".pending.json")[0]).unwrap()).unwrap();
    assert_eq!((saved["phase"].as_str(), saved["text"].as_str(), saved["version"].as_i64()), (Some("waiting"), Some("aviso"), Some(1)));
    let keys: Vec<&String> = saved.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["version", "delivery_id", "pane", "session", "identity", "text", "phase", "on_confirm", "enter", "last_progress_at"]);
    assert_eq!(saved["identity"], json!(["w1:p1", "T1", "codex", "s-1"]));
}

#[test]
fn an_uncertain_delivery_is_never_pasted_again_and_later_ones_wait_behind_it() {
    // spec #49 story 24: identity changed after the paste -> uncertain, no second paste, later notices queue behind it.
    let rig = Rig::new("uncertain", pane("codex", "idle", ""), json!({"change_identity_on_send": "T-OUTRO"}));
    let first = send(&rig.entrega, "w1:p1", "primeiro", None, &options(5));
    match first {
        Err(SendError::Failed(m)) => assert!(m.contains("Identidade do líder mudou; entrega suspensa"), "{m}"),
        other => panic!("{other:?}"),
    }
    let record: Value = serde_json::from_str(&fs::read_to_string(&rig.records(".pending.json")[0]).unwrap()).unwrap();
    assert_eq!((record["phase"].as_str(), record["uncertain_phase"].as_str()), (Some("uncertain"), Some("pasting")));
    // the pane goes back to the pinned identity: still no automatic retry of the uncertain one
    let state_path = rig.dir.join("double/state.json");
    let mut state: Value = serde_json::from_str(&fs::read_to_string(&state_path).unwrap()).unwrap();
    state["panes"][0]["terminal_id"] = json!("T1");
    state["panes"][0]["draft"] = json!("");
    state["change_identity_on_send"] = Value::Null;
    fs::write(&state_path, state.to_string()).unwrap();
    let second = send(&rig.entrega, "w1:p1", "segundo", None, &options(1));
    assert!(matches!(second, Err(SendError::Pending(_))), "{second:?}");
    assert_eq!(rig.calls("send-text").len(), 1, "nothing was pasted a second time");
    assert!(rig.keys().is_empty());
    assert_eq!(rig.records(".queued.").len(), 1, "the later notice is saved behind the uncertain one");
}
