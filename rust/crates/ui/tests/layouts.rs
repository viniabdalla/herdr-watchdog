//! Paineis UI, layouts, contra o dublê do Herdr (tests/support/herdr_double).
//! Spec #49: historia 2 (linha 48, os layouts reaproveitam terminais, nunca recriam) e a ficha dos
//! Paineis UI (DRAWERS.md): "recriar terminais que ja existem" nunca acontece.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use watchdog_base::herdr::Herdr;
use watchdog_ui::layouts::{arrange, Panes};

fn double_bin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/support/herdr_double/herdr").canonicalize().unwrap()
}

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Double(PathBuf);

fn pane(id: &str, tab: &str) -> Value {
    json!({"pane_id": id, "terminal_id": format!("term-{id}"), "workspace_id": "w1", "tab_id": tab, "foreground": []})
}

impl Double {
    fn new(name: &str, panes: Vec<Value>) -> Self {
        let dir = std::env::temp_dir().join(format!("wd-layout-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("state.json"), json!({"panes": panes}).to_string()).unwrap();
        std::fs::write(dir.join("calls.jsonl"), "").unwrap();
        std::env::set_var("HERDR_DOUBLE_DIR", &dir);
        Double(dir)
    }
    fn verbs(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.join("calls.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["args"].as_array().unwrap().iter().take(2).map(|a| a.as_str().unwrap().to_string()).collect::<Vec<_>>().join(" "))
            .collect()
    }
    fn state(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.0.join("state.json")).unwrap()).unwrap()
    }
}

impl Drop for Double {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn panes(extra: &[&str]) -> Panes {
    let mut map = Panes::new();
    for name in ["tasks", "progress", "artifacts"].iter().chain(extra.iter()) {
        map.insert(name.to_string(), pane(&format!("w1:{name}"), "t-panels"));
    }
    map
}

fn mutations(verbs: &[String]) -> Vec<&String> {
    verbs.iter().filter(|v| ["pane move", "pane split", "pane run", "tab create", "tab focus", "pane swap"].contains(&v.as_str())).collect()
}

fn world() -> Vec<Value> {
    let mut all = vec![pane("w1:leader", "t1")];
    for name in ["tasks", "progress", "artifacts", "files"] {
        all.push(pane(&format!("w1:{name}"), "t-panels"));
    }
    all
}

#[test]
fn an_incomplete_panel_set_is_refused_before_anything_moves() {
    // spec #49 linha 48 (historia 2) + ficha dos Paineis UI.
    let _g = SERIAL.lock().unwrap();
    let double = Double::new("incomplete", world());
    let mut set = panes(&[]);
    set.remove("progress");
    let mut conversation = pane("w1:leader", "t1");
    let error = arrange(&Herdr::new(double_bin(), None), &mut conversation, &mut set, 2, &mut |_, _| Ok(())).unwrap_err();
    assert_eq!(error, "Watchdog panel set is incomplete");
    assert!(double.verbs().is_empty(), "no call at all: {:?}", double.verbs());
}

#[test]
fn repeated_pane_ids_are_refused_before_anything_moves() {
    let _g = SERIAL.lock().unwrap();
    let double = Double::new("repeated", world());
    let mut set = panes(&[]);
    set.insert("progress".into(), set["tasks"].clone());
    let mut conversation = pane("w1:leader", "t1");
    let error = arrange(&Herdr::new(double_bin(), None), &mut conversation, &mut set, 1, &mut |_, _| Ok(())).unwrap_err();
    assert_eq!(error, "Pane ownership is ambiguous");
    assert!(double.verbs().is_empty());
}

#[test]
fn a_swapped_terminal_is_refused_before_anything_moves() {
    let _g = SERIAL.lock().unwrap();
    let double = Double::new("swapped", world());
    let mut set = panes(&[]);
    set["artifacts"]["terminal_id"] = json!("recycled-terminal");
    let mut conversation = pane("w1:leader", "t1");
    let error = arrange(&Herdr::new(double_bin(), None), &mut conversation, &mut set, 3, &mut |_, _| Ok(())).unwrap_err();
    assert_eq!(error, "Pane terminal changed; refusing to rearrange it");
    assert!(mutations(&double.verbs()).is_empty(), "{:?}", double.verbs());
}

#[test]
fn an_unknown_preset_is_refused_before_anything_moves() {
    let _g = SERIAL.lock().unwrap();
    let double = Double::new("preset", world());
    let mut set = panes(&[]);
    let mut conversation = pane("w1:leader", "t1");
    assert_eq!(arrange(&Herdr::new(double_bin(), None), &mut conversation, &mut set, 5, &mut |_, _| Ok(())).unwrap_err(), "Choose layout 1, 2, 3 or 4");
    assert!(double.verbs().is_empty());
}

#[test]
fn preset_4_neither_moves_nor_checks_artifacts_and_files() {
    // Vini (2026-11-30): preset 4 = conversation | tasks over progress; Artifacts e Files ficam como estao.
    let _g = SERIAL.lock().unwrap();
    let double = Double::new("preset4", world());
    let mut set = panes(&[]);
    set.remove("artifacts");
    let mut conversation = pane("w1:leader", "t1");
    arrange(&Herdr::new(double_bin(), None), &mut conversation, &mut set, 4, &mut |_, _| Ok(())).unwrap();
    let calls = std::fs::read_to_string(double.0.join("calls.jsonl")).unwrap();
    for kept in ["w1:artifacts", "w1:files"] {
        assert!(!calls.contains(kept), "{kept} was touched: {calls}");
    }
}

#[test]
fn every_preset_moves_the_existing_terminals_and_creates_none() {
    // spec #49 linha 48: nenhum terminal novo; so `pane move` (e `swap`), nunca `split` nem `tab create`.
    let _g = SERIAL.lock().unwrap();
    for preset in 1..=4 {
        let double = Double::new(&format!("moves{preset}"), world());
        let mut set = panes(&["files"]);
        let mut conversation = pane("w1:leader", "t1");
        let before = double.state()["panes"].as_array().unwrap().len();
        let focus = arrange(&Herdr::new(double_bin(), None), &mut conversation, &mut set, preset, &mut |_, _| Ok(())).unwrap();
        assert!(!focus.is_empty());
        let verbs = double.verbs();
        assert!(!verbs.iter().any(|v| v == "pane split" || v == "tab create"), "preset {preset}: {verbs:?}");
        assert_eq!(double.state()["panes"].as_array().unwrap().len(), before, "preset {preset}");
        assert_eq!(verbs.iter().filter(|v| *v == "tab focus").count(), 1);
        for name in ["tasks", "progress", "artifacts", "files"] {
            let live = double.state()["panes"].as_array().unwrap().iter().find(|p| p["pane_id"] == format!("w1:{name}")).cloned().unwrap();
            assert_eq!(live["terminal_id"], format!("term-w1:{name}"), "terminal kept");
        }
    }
}
