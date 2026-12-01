//! A Entrega contra o dubla do Herdr (`tests/support/herdr_double`), sem relogio injetado: o prazo
//! de 30 s do `aviso` e um parametro (`SendOptions::timeout`), aqui de 1 a 2 s.
//! Cada teste cita a regra que fixa (spec #66, docs/composer-captures.md).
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

fn claude(extra: Value) -> Value {
    let mut p = pane("claude", "idle", "");
    p["style"] = json!("claude");
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

fn set_pane(rig: &Rig, field: &str, value: Value) {
    let path = rig.dir.join("double/state.json");
    let mut state: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    state["panes"][0][field] = value;
    fs::write(&path, state.to_string()).unwrap();
}

fn options(seconds: u64) -> SendOptions {
    SendOptions { timeout: Duration::from_secs(seconds), background: false }
}

#[test]
fn an_empty_composer_gets_the_whole_text_then_one_enter_and_consumption_is_confirmed() {
    // spec #66, Solution steps 2 and 3: paste, Enter, consumed when the composer is empty again.
    let rig = Rig::new("empty", pane("codex", "idle", ""), json!({}));
    assert_eq!(send(&rig.entrega, "w1:p1", "T9 pronto, texto intacto", None, &options(5)), Ok(Outcome::Consumed));
    assert_eq!(rig.pane()["submitted"], json!(["T9 pronto, texto intacto"]));
    assert_eq!(rig.calls("send-text").len(), 1);
    assert_eq!(rig.keys(), ["Enter"]);
    assert!(rig.records(".pending.json").is_empty(), "a consumed delivery leaves no record");
}

#[test]
fn the_screens_that_stalled_end_consumed() {
    // spec #66, Problem Statement: long wrapped text, no-break space, `[Pasted text #N]`, a screen that lags behind.
    for extra in [json!({"wrap": 20}), json!({"nbsp": true}), json!({"collapsed": true}), json!({"render_delay_reads": 4})] {
        let rig = Rig::new("stalled", claude(extra.clone()), json!({}));
        let text = "uma mensagem longa o bastante para quebrar em várias linhas do compositor";
        assert_eq!(send(&rig.entrega, "w1:p1", text, None, &options(8)), Ok(Outcome::Consumed), "{extra}");
        assert_eq!((rig.calls("send-text").len(), rig.keys()), (1, vec!["Enter".to_string()]), "{extra}");
        assert_eq!(rig.pane()["submitted"], json!([text]));
    }
}

#[test]
fn a_working_codex_gets_enter_only_never_tab() {
    // docs/composer-captures.md: "Do not use Tab for a plain notice to a working Codex with Codex 0.167".
    let rig = Rig::new("tab", pane("codex", "working", ""), json!({}));
    assert_eq!(send(&rig.entrega, "w1:p1", "Aviso integro", None, &options(5)), Ok(Outcome::Consumed));
    assert_eq!(rig.keys(), ["Enter"]);
}

#[test]
fn a_swallowed_enter_is_repeated() {
    // docs/composer-captures.md: Codex swallowed the first Enter of a fast burst; one more consumed it.
    let rig = Rig::new("swallow", pane("codex", "idle", ""), json!({}));
    set_pane(&rig, "swallow_enters", json!(1));
    assert_eq!(send(&rig.entrega, "w1:p1", "aviso", None, &options(8)), Ok(Outcome::Consumed));
    assert_eq!(rig.keys(), ["Enter", "Enter"]);
}

#[test]
fn a_human_draft_is_never_overwritten_and_the_delivery_is_saved_for_later() {
    // spec #66, Solution step 1: "espera o compositor do líder ficar vazio ... protege um rascunho".
    let rig = Rig::new("draft", pane("codex", "idle", "rascunho humano"), json!({}));
    match send(&rig.entrega, "w1:p1", "aviso", None, &options(1)) {
        Err(SendError::Pending(message)) => assert!(message.starts_with("Entrega guardada, aguardando confirmação em "), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(rig.pane()["draft"], "rascunho humano");
    assert!(rig.calls("send-text").is_empty());
    let saved: Value = serde_json::from_str(&fs::read_to_string(&rig.records(".pending.json")[0]).unwrap()).unwrap();
    assert_eq!((saved["phase"].as_str(), saved["text"].as_str(), saved["version"].as_i64()), (Some("waiting"), Some("aviso"), Some(2)));
    let keys: Vec<&String> = saved.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["version", "delivery_id", "pane", "session", "text", "phase", "on_confirm", "created_at", "last_progress_at"]);
}

#[test]
fn a_screen_answered_as_unknown_receives_no_paste() {
    // spec #66, story 40: a permission dialog never receives text.
    let rig = Rig::new("unknown", claude(json!({})), json!({}));
    let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/composer/claude-permission.txt")).unwrap();
    set_pane(&rig, "raw_ansi", json!(text));
    let result = send(&rig.entrega, "w1:p1", "aviso", None, &options(2));
    assert!(matches!(result, Err(SendError::Pending(_))), "{result:?}");
    assert!(rig.calls("send-text").is_empty());
}

#[test]
fn text_that_stays_is_held_after_three_enters_and_closes_by_itself() {
    // spec #66, Solution step 4 and "Estados de uma entrega": held, then consumed when the composer empties.
    let rig = Rig::new("held", pane("codex", "idle", ""), json!({"consume_on_enter": false}));
    let pending = rig.entrega.locks.pending_path("w1:p1", None).unwrap();
    match send(&rig.entrega, "w1:p1", "meta longa", None, &options(30)) {
        Err(SendError::Pending(m)) => assert!(m.starts_with("Entrega parada"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(rig.keys(), ["Enter", "Enter", "Enter"]);
    let held: Value = serde_json::from_str(&fs::read_to_string(&pending).unwrap()).unwrap();
    assert_eq!(held["phase"], "held");
    // a person presses Enter: the composer empties; the watcher closes it without a command
    set_pane(&rig, "draft", json!(""));
    assert_eq!(watchdog_entrega::watch(&rig.entrega, &pending), 0);
    assert!(rig.records(".pending.json").is_empty());
    assert_eq!(rig.calls("send-text").len(), 1, "never pasted twice");
    assert_eq!(rig.keys().len(), 3, "closing types nothing");
}

#[test]
fn a_held_delivery_runs_the_confirm_callback_when_it_closes() {
    // spec #66, story 11 and bug #32 (criteria 1 and 2): the meta is written to the group when a held
    // delivery closes, even after Vini pressed Enter by hand.
    let rig = Rig::new("callback", pane("codex", "idle", ""), json!({}));
    let meta = rig.dir.join("meta.json");
    fs::write(&meta, "{\"goal\": null}").unwrap();
    let pending = rig.entrega.locks.pending_path("w1:p1", None).unwrap();
    let record = json!({"version": 2, "delivery_id": "d", "pane": "w1:p1", "session": null, "text": "meta", "phase": "held",
                        "on_confirm": {"path": meta, "expected": {"goal": null}, "value": {"goal": "gravada"}}, "last_progress_at": 1.0});
    fs::write(&pending, record.to_string()).unwrap();
    assert_eq!(watchdog_entrega::watch(&rig.entrega, &pending), 0);
    assert_eq!(serde_json::from_str::<Value>(&fs::read_to_string(&meta).unwrap()).unwrap(), json!({"goal": "gravada"}));
    assert!(rig.records(".pending.json").is_empty());
    assert!(rig.calls("send-text").is_empty() && rig.keys().is_empty());
}

#[test]
fn a_gone_pane_and_a_pane_without_an_agent_are_refused_with_one_sentence_and_end_failed() {
    // spec #66, story 22: refused only when the pane is gone or hosts neither Claude nor Codex.
    let rig = Rig::new("gone", pane("codex", "idle", ""), json!({}));
    assert_eq!(send(&rig.entrega, "w1:p77", "aviso", None, &options(2)), Err(SendError::Failed("O pane w1:p77 não existe mais.".into())));
    set_pane(&rig, "agent", json!(""));
    assert_eq!(send(&rig.entrega, "w1:p1", "aviso", None, &options(2)), Err(SendError::Failed("O pane w1:p1 não tem Claude nem Codex rodando.".into())));
    assert!(rig.records(".pending.json").is_empty() && rig.records(".queued.").is_empty());
    assert_eq!(rig.records(".failed.").len(), 2);
    assert!(rig.calls("send-text").is_empty());
}

#[test]
fn a_changed_session_terminal_or_status_never_refuses() {
    // spec #66, "Recusas de envio": no check of session, account, process or folder.
    let rig = Rig::new("nocheck", pane("codex", "blocked", ""), json!({}));
    set_pane(&rig, "session", json!("outra"));
    set_pane(&rig, "terminal_id", json!("T-novo"));
    assert_eq!(send(&rig.entrega, "w1:p1", "aviso", None, &options(5)), Ok(Outcome::Consumed));
}

#[test]
fn records_of_older_versions_are_archived_without_typing() {
    // spec #66, "Registros antigos": uncertain or stalled records go to their own folder, nothing resent.
    let rig = Rig::new("legacy", pane("codex", "idle", ""), json!({}));
    let pending = rig.entrega.locks.pending_path("w1:p1", None).unwrap();
    let job = json!({"version": 1, "delivery_id": "a", "pane": "w1:p1", "session": null, "identity": ["w1:p1", "T1", "codex", "s-1"], "text": "antigo", "phase": "uncertain", "enter": "Enter", "last_progress_at": 1.0});
    fs::write(&pending, job.to_string()).unwrap();
    let queued = pending.with_file_name(format!("{}.queued.1.b.json", pending.file_name().unwrap().to_string_lossy().trim_end_matches(".pending.json")));
    fs::write(&queued, json!({"text": "atras", "phase": "waiting"}).to_string()).unwrap();
    assert_eq!(send(&rig.entrega, "w1:p1", "novo", None, &options(5)), Ok(Outcome::Consumed));
    let archive = rig.entrega.locks.root().parent().unwrap().join("archived-deliveries");
    assert_eq!(fs::read_dir(archive).unwrap().count(), 2);
    assert_eq!(rig.pane()["submitted"], json!(["novo"]), "only the new delivery was typed");
}
