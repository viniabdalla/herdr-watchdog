//! Identidade (DRAWERS.md, ficha): "Nunca faz" e leitura limitada. Spec #49, Testing Decisions
//! (linha 104): cada "nunca faz" vira teste; (linha 102) o comportamento ponta a ponta fica na suite de paridade.
use serde_json::json;
use watchdog_base::sha256::sha256_hex;
use std::path::{Path, PathBuf};
use std::process::Command;
use watchdog_identidade::{
    engine::{Engine, ProcInfo},
    repository,
    select::{select, Selection},
    transcripts::{evidence_tail, Reader},
    Binding, Context,
};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wd-id-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn binding(pane: &str, session: &str) -> Binding {
    Binding {
        kind: "claude".into(), session: session.into(), account: "/acc".into(), pane: pane.into(), terminal: "t".into(),
        workspace: "w".into(), history: "/h".into(), pid: 1, started: "1".into(),
    }
}

// ---- escolha: nunca automatica -------------------------------------------------------------

#[test]
fn two_candidates_on_the_same_pane_require_a_choice() {
    let two = vec![binding("p1", "s1"), binding("p1", "s2")];
    match select(&two, Some("p1"), None, None).unwrap() {
        Selection::ChoiceRequired(list) => assert_eq!(list.len(), 2),
        other => panic!("nunca escolher sozinho: {other:?}"),
    }
}

// #96 line 19: project mismatch diagnostics must not suggest Left Undone commands.
#[test]
fn no_candidate_does_not_recommend_left_undone_commands() {
    let error = select(&[binding("p1", "s1")], Some("p2"), None, None).unwrap_err().to_string();
    assert!(error.contains("No verified conversation matches"), "{error}");
    assert!(!error.contains("left-undone list"), "{error}");
}

#[test]
fn thread_only_counts_without_a_pane_and_the_session_always_counts() {
    let all = vec![binding("p1", "s1"), binding("p2", "s2")];
    assert!(matches!(select(&all, None, None, Some("s2")).unwrap(), Selection::One(b) if b.pane == "p2"));
    // com pane, o thread do ambiente e ignorado
    assert!(matches!(select(&all, Some("p1"), None, Some("s2")).unwrap(), Selection::One(b) if b.pane == "p1"));
    assert!(matches!(select(&all, None, Some("s1"), Some("s2")).unwrap(), Selection::One(b) if b.session == "s1"));
    // sem nada, duas candidatas continuam sendo pedido de escolha (foco e pasta nao decidem)
    assert!(matches!(select(&all, None, None, None).unwrap(), Selection::ChoiceRequired(_)));
}

#[test]
fn binding_key_is_the_python_one() {
    // valor calculado com hashlib.sha256(b"claude\0/acc\0s1")
    assert_eq!(binding("p1", "s1").key(), "765a8443c2a3ebb971467b4d566b8ca0cddd8fdcb384a4e0dfcc2ffd92c4027e");
}

// ---- Left Undone: so leitura ---------------------------------------------------------------

fn make_db(dir: &Path, key: &str, project: &str) -> PathBuf {
    let db = dir.join("state.db");
    let script = "import sqlite3,sys;c=sqlite3.connect(sys.argv[1]);\
        c.execute('CREATE TABLE project_sessions (session TEXT PRIMARY KEY, project TEXT)');\
        c.execute('INSERT INTO project_sessions VALUES (?,?)',(sys.argv[2],sys.argv[3]));c.commit()";
    assert!(Command::new("python3").args(["-c", script]).arg(&db).arg(key).arg(project).status().unwrap().success());
    db
}

#[test]
fn the_left_undone_database_is_byte_identical_after_identity_calls() {
    let dir = scratch("db");
    let b = binding("p1", "s1");
    let db = make_db(&dir, &b.key(), "/projeto/x");
    let before = std::fs::read(&db).unwrap();
    let listing = |d: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let files = listing(&dir);
    let context = Context { home: dir.clone(), left_undone_state: dir.clone() };
    for _ in 0..3 {
        assert_eq!(repository::binding_project(&b, &context), Some(PathBuf::from("/projeto/x")));
        // sessao sem registro: cai no transcript (inexistente) e nada e criado
        assert_eq!(repository::binding_project(&binding("p1", "outra"), &context), None);
    }
    assert_eq!(std::fs::read(&db).unwrap(), before);
    assert_eq!(listing(&dir), files, "nenhum -wal, -shm ou -journal criado");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_missing_or_foreign_database_is_just_no_record() {
    let dir = scratch("nodb");
    let context = Context { home: dir.clone(), left_undone_state: dir.join("none") };
    assert_eq!(repository::binding_project(&binding("p", "s"), &context), None);
    std::fs::write(dir.join("state.db"), b"not a database").unwrap();
    let context = Context { home: dir.clone(), left_undone_state: dir.clone() };
    assert_eq!(repository::binding_project(&binding("p", "s"), &context), None);
    assert_eq!(std::fs::read(dir.join("state.db")).unwrap(), b"not a database");
    std::fs::remove_dir_all(&dir).ok();
}

// ---- processos: so os do terminal em primeiro plano -----------------------------------------

fn fake_proc(root: &Path, pid: u32, comm: &str, tty: &str, pgrp: &str, tpgid: &str, env: &[(&str, &str)]) {
    let dir = root.join(pid.to_string());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
    // pid (comm) state ppid pgrp session tty tpgid ... (20 campos depois do ")": starttime e o 20o)
    let mut rest = vec!["S".to_string(), "1".into(), pgrp.into(), "1".into(), tty.into(), tpgid.into()];
    rest.extend((6..19).map(|i| i.to_string()));
    rest.push("98765".into());
    std::fs::write(dir.join("stat"), format!("{pid} ({comm}) {}\n", rest.join(" "))).unwrap();
    let environ: String = env.iter().map(|(k, v)| format!("{k}={v}\0")).collect();
    std::fs::write(dir.join("environ"), environ).unwrap();
}

#[test]
fn only_the_interactive_foreground_agent_counts() {
    let root = scratch("proc");
    fake_proc(&root, 10, "claude", "34816", "10", "10", &[("HERDR_PANE_ID", "p1"), ("CLAUDE_CONFIG_DIR", "/acc")]);
    fake_proc(&root, 11, "claude", "0", "11", "11", &[("HERDR_PANE_ID", "p2")]); // sem terminal
    fake_proc(&root, 12, "claude", "34816", "12", "99", &[("HERDR_PANE_ID", "p3")]); // segundo plano
    fake_proc(&root, 13, "codex", "34816", "13", "13", &[("HERDR_PANE_ID", "p4"), ("LEFT_UNDONE_ANALYZER", "1")]);
    fake_proc(&root, 14, "bash", "34816", "14", "14", &[("HERDR_PANE_ID", "p5")]);
    fake_proc(&root, 15, "codex", "34816", "15", "15", &[("HERDR_PANE_ID", "p6"), ("CODEX_HOME", "/cx")]);
    let herdr = watchdog_base::herdr::Herdr::new("herdr-que-nao-e-chamado", None);
    let context = Context { home: PathBuf::from("/home/u"), left_undone_state: PathBuf::from("/x") };
    let mut engine = Engine::new(&herdr, &context);
    engine.proc_root = root.clone();
    let mut found = engine.processes();
    found.sort_by_key(|p| p.pid);
    assert_eq!(
        found,
        vec![
            ProcInfo { pid: 10, started: "98765".into(), kind: "claude".into(), pane: Some("p1".into()), account: "/acc".into() },
            ProcInfo { pid: 15, started: "98765".into(), kind: "codex".into(), pane: Some("p6".into()), account: "/cx".into() },
        ]
    );
    // sem a variavel de conta, a conta padrao vem do home ja interpretado
    fake_proc(&root, 16, "claude", "34816", "16", "16", &[("HERDR_PANE_ID", "p7")]);
    assert_eq!(engine.process_info("16").unwrap().unwrap().account, "/home/u/.claude");
    std::fs::remove_dir_all(&root).ok();
}

// ---- transcripts: leitura limitada, nunca executada -------------------------------------------

#[test]
fn reader_returns_complete_records_and_keeps_the_partial_tail() {
    let dir = scratch("reader");
    let file = dir.join("t.jsonl");
    std::fs::write(&file, "{\"a\":1}\n{\"b\":2}\n{\"c\":").unwrap();
    let mut reader = Reader::new(&file);
    let batch = reader.read();
    assert_eq!(batch.records, vec![json!({"a": 1}), json!({"b": 2})]);
    assert!(batch.incomplete && !batch.discarded);
    assert!(batch.reset, "a primeira leitura sempre recomeca (como no Python)");
    assert_eq!(reader.cursor, 16);
    std::fs::write(&file, "{\"a\":1}\n{\"b\":2}\n{\"c\":3}\n").unwrap();
    let batch = reader.read();
    assert_eq!(batch.records, vec![json!({"c": 3})]);
    assert!(!batch.incomplete);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reader_budget_oversized_lines_and_non_objects_are_discarded_not_run() {
    let dir = scratch("budget");
    let file = dir.join("t.jsonl");
    let big = format!("{{\"x\":\"{}\"}}\n", "y".repeat(200));
    std::fs::write(&file, format!("{{\"ok\":1}}\n{big}[1,2]\n$(touch /tmp/never)\n{{\"z\":1}}\n")).unwrap();
    let mut reader = Reader::with_limits(&file, 1 << 20, 100);
    let batch = reader.read();
    assert!(batch.discarded);
    assert_eq!(batch.records, vec![json!({"z": 1})]); // o que veio depois do descarte e entregue
    let mut small = Reader::with_limits(&file, 10, 1 << 20);
    let batch = small.read();
    assert!(batch.catching_up, "orcamento menor que o arquivo: ainda ha o que ler");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reader_resets_on_truncation_and_reports_a_missing_file() {
    let dir = scratch("reset");
    let file = dir.join("t.jsonl");
    std::fs::write(&file, "{\"a\":1}\n{\"b\":2}\n").unwrap();
    let mut reader = Reader::new(&file);
    reader.read();
    std::fs::write(&file, "{\"n\":9}\n").unwrap();
    let batch = reader.read();
    assert!(batch.reset);
    assert_eq!(batch.records, vec![json!({"n": 9})]);
    std::fs::remove_file(&file).unwrap();
    let batch = reader.read();
    assert!(batch.reset && batch.unavailable.contains("No such file or directory"), "{}", batch.unavailable);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn evidence_tail_refs_issues_and_symlink_refusal() {
    let dir = scratch("evidence");
    let file = dir.join("t.jsonl");
    std::fs::write(&file, "parcial-cortado\n{\"a\":1}\nnao json\n{\"b\":2}\n{\"p\":").unwrap();
    let all = evidence_tail(&file, 1 << 20).unwrap();
    assert_eq!(all.records.len(), 2);
    assert!(all.incomplete);
    // a primeira linha e "parcial-cortado\n" (16 bytes): o registro `{"a":1}` comeca no byte 16
    assert_eq!(all.records[0].1, format!("byte:16:sha256:{}", sha256_hex(b"{\"a\":1}\n")));
    assert!(all.issues.iter().any(|i| i.starts_with("malformed record at byte:")));
    // corte: a linha parcial inicial some e o aviso aparece
    let cut = evidence_tail(&file, 30).unwrap();
    assert!(cut.start > 0 && cut.issues.contains(&"bounded tail; older evidence omitted".to_string()));
    let link = dir.join("link.jsonl");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert_eq!(evidence_tail(&link, 10).unwrap_err().to_string(), "Transcript symlink is not allowed");
    std::fs::remove_dir_all(&dir).ok();
}

// Ticket #71 (spec #66, "Identidade responde 'quem está neste pane agora?'"): a conversa nova não herda o
// transcript da anterior; o motor a anuncia quando a enxerga.
#[test]
fn a_new_conversation_in_the_pane_does_not_inherit_the_previous_transcript() {
    use watchdog_identidade::link::{known_candidate, live_binding};
    let old = binding("p", "old");
    let now = json!({"pane_id": "p", "terminal_id": "t", "agent": "claude", "agent_session": {"kind": "id", "value": "new"}});
    let live = live_binding(&old, &now);
    assert_eq!((live.session.as_str(), live.history.as_str(), live.account.as_str()), ("new", "", "/acc"));
    // O mesmo agente e a mesma sessão não mudam nada; só o terminal novo é atualizado.
    let same = json!({"pane_id": "p", "terminal_id": "t", "agent": "claude", "agent_session": {"kind": "id", "value": "old"}});
    assert_eq!(live_binding(&old, &same), old);
    let moved = json!({"pane_id": "p", "terminal_id": "t2", "agent": "claude", "agent_session": {"kind": "id", "value": "old"}});
    assert_eq!((live_binding(&old, &moved).terminal.as_str(), live_binding(&old, &moved).history.as_str()), ("t2", "/h"));
    // Outro harness: a conta também fica desconhecida.
    let other = json!({"pane_id": "p", "terminal_id": "t", "agent": "codex", "agent_session": {"kind": "id", "value": "x"}});
    assert_eq!(live_binding(&old, &other).account, "");
    // O motor só vale quando anuncia exatamente esta conversa neste pane e terminal.
    let mut announced = binding("p", "new");
    announced.history = "/new.jsonl".into();
    assert_eq!(known_candidate(&[announced.clone(), binding("q", "new")], &live).unwrap().history, "/new.jsonl");
    assert!(known_candidate(&[binding("q", "new")], &live).is_none());
}
