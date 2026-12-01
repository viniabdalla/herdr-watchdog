//! Base, parte do Herdr, contra o dublê (tests/support/herdr_double).
//! Ficha da Base (DRAWERS.md) e spec #49, Testing Decisions (linha 104): "nunca repete uma
//! mutacao do Herdr com resultado incerto"; um timeout devolve "incerto" e o dublê registra uma chamada so.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use watchdog_base::herdr::{self, Herdr, HerdrError, Placement, RawError};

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
    let result = d.herdr().pane_get("p1").unwrap();
    assert_eq!(result["pane"]["pane_id"], "p1");
    assert_eq!(d.calls(), vec![json!({"via": "cli", "session": null, "args": ["pane", "get", "p1"]})]);
}

#[test]
fn session_flag_comes_first() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("session", json!({"panes": [{"pane_id": "p1", "terminal_id": "t1"}]}));
    std::env::set_var("HERDR_DOUBLE_DIR", &d.dir);
    Herdr::new(double_bin(), Some("alt".into())).pane_get("p1").unwrap();
    assert_eq!(d.calls()[0]["session"], "alt");
}

#[test]
fn herdr_error_keeps_its_message_and_is_not_uncertain() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("fail", json!({"panes": [], "fail": {"pane rename": "no such pane"}}));
    let error = d.herdr().pane_rename("p9", "x").unwrap_err();
    assert_eq!(error, HerdrError::Failed("no such pane".into()));
    assert!(!error.uncertain());
}

#[test]
fn a_mutation_that_times_out_is_uncertain_and_runs_once() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("timeout", json!({"panes": [{"pane_id": "p1", "terminal_id": "t1"}], "delay": {"pane send-text": 5}}));
    let started = Instant::now();
    let error = d.herdr().with_timeout(Duration::from_millis(700)).paste("p1", "oi").unwrap_err();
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

/// Cada operacao com nome fala o mesmo comando da CLI que o Python falava (spec #66, linha 118: a Base oferece
/// as operacoes e a lista de argumentos nao vaza; o paridade fixa as chamadas ao dublê).
#[test]
fn each_named_operation_sends_the_same_cli_arguments_as_before() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("named", json!({"panes": [{"pane_id": "p1", "terminal_id": "t1", "tab_id": "t1", "agent": "codex", "workspace_id": "w1"}, {"pane_id": "p2", "terminal_id": "t2", "tab_id": "t1", "workspace_id": "w1"}]}));
    let h = d.herdr();
    h.agent_get("p1").unwrap();
    h.agent_list().unwrap();
    h.screen_ansi("p1").unwrap();
    h.screen_text("p1").unwrap();
    h.pane_get("p1").unwrap();
    h.pane_list("w1").unwrap();
    h.process_info("p1").unwrap();
    h.paste("p1", "oi").unwrap();
    h.press("p1", "Enter").unwrap();
    h.pane_split_down("p1", "/r").unwrap();
    h.tab_create("w1", "/r", "L").unwrap();
    h.tab_focus("t1").unwrap();
    h.pane_rename("p1", "N").unwrap();
    h.pane_run("p1", "ls").unwrap();
    h.pane_move("p1", Placement::NewTab { workspace: "w1", label: "L" }).unwrap();
    h.pane_move("p1", Placement::Split { tab: "t1", target_pane: "p2", direction: "down", ratio: 1.0 / 3.0 }).unwrap();
    h.pane_swap("p1", "p2").unwrap();
    h.agent_start("wd-1", "codex", "p1", 15000, &["--model".to_string(), "m".to_string()]).unwrap();
    h.report_agent_session("p1", "S", "7", false).unwrap();
    h.report_agent_session("p1", "S", "8", true).unwrap();
    h.open_picker("p1", "/r", Some("p1"), Some(""), Some(3)).unwrap();
    let args: Vec<Vec<String>> = d.calls().iter().map(|c| c["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect()).collect();
    let line = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    assert_eq!(args[0], line("agent get p1"));
    assert_eq!(args[1], line("agent list"));
    assert_eq!(args[2], line("agent read p1 --source visible --format ansi"));
    assert_eq!(args[3], line("pane read p1 --source visible --format text"));
    assert_eq!(args[4], line("pane get p1"));
    assert_eq!(args[5], line("pane list --workspace w1"));
    assert_eq!(args[6], line("pane process-info --pane p1"));
    assert_eq!(args[7], line("pane send-text p1 oi"));
    assert_eq!(args[8], line("pane send-keys p1 Enter"));
    assert_eq!(args[9], line("pane split p1 --direction down --cwd /r --no-focus"));
    assert_eq!(args[10], line("tab create --workspace w1 --cwd /r --label L --no-focus"));
    assert_eq!(args[11], line("tab focus t1"));
    assert_eq!(args[12], line("pane rename p1 N"));
    assert_eq!(args[13], line("pane run p1 ls"));
    assert_eq!(args[14], line("pane move p1 --new-tab --workspace w1 --label L --no-focus"));
    assert_eq!(args[15], line("pane move p1 --tab t1 --target-pane p2 --split down --ratio 0.3333333333333333 --no-focus"));
    assert_eq!(args[16], line("pane swap --source-pane p1 --target-pane p2"));
    assert_eq!(args[17], line("agent start wd-1 --kind codex --pane p1 --timeout 15000 -- --model m"));
    assert_eq!(args[18], line("pane report-agent-session p1 --source herdr:codex --agent codex --seq 7 --agent-session-id S"));
    assert_eq!(args[19], line("pane report-agent-session p1 --source herdr:codex --agent codex --seq 8 --agent-session-id S --session-start-source clear"));
    assert_eq!(
        args[20],
        line("plugin pane open --plugin watchdog --entrypoint picker --placement split --target-pane p1 --direction right --cwd /r --focus --env WATCHDOG_REPO=/r --env WATCHDOG_PANE=p1 --env WATCHDOG_LAYOUT=3")
    );
}

#[test]
fn a_raw_read_keeps_the_identity_engine_errors() {
    let _g = SERIAL.lock().unwrap();
    let d = Double::new("raw", json!({"panes": []}));
    assert_eq!(d.herdr().agent_list_raw().unwrap(), json!({"agents": []}));
    assert!(matches!(d.herdr().process_info_raw("p9"), Err(RawError::Exit(m)) if m.contains("unknown pane")));
    assert!(matches!(d.herdr().agent_get_raw("p9"), Err(RawError::Exit(m)) if m.contains("unknown pane")));
}
