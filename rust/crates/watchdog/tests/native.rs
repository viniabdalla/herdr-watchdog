//! `list` e `status` sao servidos pelo proprio binario (T29), sem Python: aqui o Python nao existe
//! (`WATCHDOG_PY_ENTRY` aponta para o nada), entao qualquer encaminhamento falharia (python3 sai com 2: script inexistente).
//! A igualdade com o Python (stdout, stderr, codigo, estado, chamadas) esta em tests/test_parity.py.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

fn run(args: &[&str], extra: &[(&str, &str)]) -> (Output, PathBuf) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("wd-native-{}-{n}", std::process::id()));
    std::fs::create_dir_all(dir.join("project")).unwrap();
    std::fs::write(dir.join("state.json"), r#"{"panes":[{"pane_id":"p1","terminal_id":"t1","agent":"codex","session":"s1","workspace_id":"w1","pids":[]}]}"#).unwrap();
    std::fs::write(dir.join("calls.jsonl"), "").unwrap();
    let double = repo_root().join("tests/support/herdr_double/herdr");
    let mut command = Command::new(env!("CARGO_BIN_EXE_watchdog"));
    command
        .args(args)
        .env("WATCHDOG_PY_ENTRY", "/nonexistent/watchdog")
        .env("HERDR_ENV", "1")
        .env("HERDR_BIN_PATH", &double)
        .env("HERDR_DOUBLE_DIR", &dir)
        .env("WATCHDOG_LEFT_UNDONE_ROOT", repo_root().join("tests/support/fake_left_undone"))
        .env("LEFT_UNDONE_STATE_DIR", dir.join("lu"))
        .env("HOME", &dir)
        .current_dir(dir.join("project"));
    for (k, v) in extra {
        command.env(k, v);
    }
    (command.output().unwrap(), dir)
}

#[test]
fn list_is_served_without_python_and_reports_why_a_pane_is_unavailable() {
    let (out, dir) = run(&["list"], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "{\n  \"sessions\": [],\n  \"unavailable\": [\n    \"p1: ambiguous process or account\"\n  ]\n}\n"
    );
    let calls = std::fs::read_to_string(dir.join("calls.jsonl")).unwrap();
    assert_eq!(calls.lines().count(), 1, "so a leitura `agent list`: {calls}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn status_without_a_matching_conversation_names_the_native_registry() {
    let (out, dir) = run(&["status", "--session", "nenhuma"], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("Watchdog: No verified conversation matches. Check Herdr native registration"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn what_is_not_ported_is_still_forwarded() {
    let (out, dir) = run(&["kit", "listar"], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("/nonexistent/watchdog"), "python3 was asked for the missing entry");
    // fora do Herdr o Python recupera o contexto: o binario encaminha
    let (out, dir2) = run(&["list"], &[("HERDR_ENV", "0")]);
    assert_eq!(out.status.code(), Some(2));
    std::fs::remove_dir_all(dir).ok();
    std::fs::remove_dir_all(dir2).ok();
}

#[test]
fn pane_recovery_commands_are_served_without_python() {
    // T31: `pane resume|watch|reconcile|queue-snapshot|resolve-queue|recover-notice` nunca chegam ao Python
    // (a entrada Python aponta para o nada: qualquer encaminhamento sairia com 2).
    let (out, dir) = run(&["pane", "resume", "/nao/existe.json"], &[]);
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "Watchdog: [Errno 2] No such file or directory: '/nao/existe.json'\n");
    let (out, dir2) = run(&["pane", "queue-snapshot", "--pane", "p1"], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("Watchdog: [Errno 2] No such file or directory"), "{}", String::from_utf8_lossy(&out.stderr));
    let (out, dir3) = run(&["pane", "watch", "/nao/existe.json"], &[]);
    assert_eq!(out.status.code(), Some(0), "um registro que sumiu encerra o vigia em silencio");
    let (out, dir4) = run(&["pane", "resolve-queue", "--pane", "p1", "--evidence", " "], &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned()), (Some(1), "Watchdog: Informe a evidência da reconciliação\n".to_string()));
    // so o `argparse` decide um erro de uso: o Python responde (aqui, ausente)
    let (out, dir5) = run(&["pane", "resume"], &[]);
    assert_eq!(out.status.code(), Some(2));
    for d in [dir, dir2, dir3, dir4, dir5] {
        std::fs::remove_dir_all(d).ok();
    }
}

#[test]
fn kit_listar_and_checar_are_served_without_python() {
    // T32: o registro de executores e lido e estendido pelo proprio binario (spec #49, historias 20 e 21).
    let (out, dir) = run(&["kit", "listar", "--repo", "."], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let project = dir.join("project").canonicalize().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{{\n  \"version\": 1,\n  \"project\": \"{}\",\n  \"executors\": []\n}}\n", project.display())
    );
    let (out, _) = run(&["kit", "checar", "--grupo", "g", "--ticket", "T1", "--etapa", "1", "--resumo", "ok", "--repo", "."], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "Watchdog kit: Executor sem correspondência única no grupo\n");
    let calls = std::fs::read_to_string(dir.join("calls.jsonl")).unwrap();
    assert!(calls.is_empty(), "o kit nao toca o Herdr para listar: {calls}");
    std::fs::remove_dir_all(dir).ok();
}
