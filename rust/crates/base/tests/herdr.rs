//! Base, parte do Herdr, contra o dublê (tests/support/herdr_double).
//! Ficha da Base (DRAWERS.md) e spec #49, Testing Decisions (linha 104): "nunca repete uma
//! mutacao do Herdr com resultado incerto"; um timeout devolve "incerto" e o dublê registra uma chamada so.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use watchdog_base::herdr::{self, Herdr, HerdrError};

fn double_bin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/support/herdr_double/herdr").canonicalize().unwrap()
}

struct Double {
    dir: PathBuf,
}

impl Double {
    fn new(name: &str, state: Value) -> Self {
        let dir = std::env::temp_dir().join(format!("wd-base-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("state.json"), state.to_string()).unwrap();
        std::fs::write(dir.join("calls.jsonl"), "").unwrap();
        Double { dir }
    }
    fn herdr(&self) -> Herdr {
        // O binario do Herdr chega pronto a Base; o dublê acha seu estado por esta variavel do filho.
        std::env::set_var("HERDR_DOUBLE_DIR", &self.dir);
        Herdr::new(double_bin(), None)
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.join("calls.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

impl Drop for Double {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

// Os testes mexem em HERDR_DOUBLE_DIR do processo: um por vez.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn call_returns_the_result_and_logs_one_cli_call() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("call", json!({"panes": [{"pane_id": "p1", "terminal_id": "t1"}]}));
    let result = d.herdr().call(["pane", "list"]).unwrap();
    assert_eq!(result["panes"][0]["pane_id"], "p1");
    assert_eq!(d.calls(), vec![json!({"via": "cli", "session": null, "args": ["pane", "list"]})]);
}

#[test]
fn session_flag_comes_first() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("session", json!({"panes": []}));
    std::env::set_var("HERDR_DOUBLE_DIR", &d.dir);
    Herdr::new(double_bin(), Some("alt".into())).call(["pane", "list"]).unwrap();
    assert_eq!(d.calls()[0]["session"], "alt");
}

#[test]
fn herdr_error_keeps_its_message_and_is_not_uncertain() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("fail", json!({"panes": [], "fail": {"pane close": "no such pane"}}));
    let error = d.herdr().call(["pane", "close", "p9"]).unwrap_err();
    assert_eq!(error, HerdrError::Failed("no such pane".into()));
    assert!(!error.uncertain());
}

#[test]
fn a_mutation_that_times_out_is_uncertain_and_runs_once() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("timeout", json!({"panes": [{"pane_id": "p1", "terminal_id": "t1"}], "delay": {"pane send-text": 5}}));
    let started = Instant::now();
    let error = d.herdr().with_timeout(Duration::from_millis(700)).call(["pane", "send-text", "p1", "oi"]).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(4), "must stop at the limit, not wait for Herdr");
    assert_eq!(error, HerdrError::Timeout);
    assert!(error.uncertain());
    assert_eq!(error.to_string(), "Herdr request timed out; inspect the panes before retrying");
    // nenhum retry: uma unica chamada no registro do dublê
    assert_eq!(d.calls().len(), 1);
    assert_eq!(d.calls()[0]["args"], json!(["pane", "send-text", "p1", "oi"]));
}

#[test]
fn socket_request_reaches_the_double_and_returns_the_result() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("socket", json!({"panes": [], "layout": {"root": "split"}}));
    std::env::set_var("HERDR_DOUBLE_DIR", &d.dir);
    let path = d.dir.join("herdr.sock");
    let mut server: Child = Command::new(double_bin()).arg("--serve-socket").arg(&path).spawn().unwrap();
    for _ in 0..100 {
        if path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let result = herdr::request(&path, "layout.export", json!({"tab_id": "t1"})).unwrap();
    server.kill().ok();
    server.wait().ok();
    assert_eq!(result, json!({"layout": {"root": "split"}}));
    let calls = d.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!((&calls[0]["via"], &calls[0]["method"]), (&json!("socket"), &json!("layout.export")));
}
