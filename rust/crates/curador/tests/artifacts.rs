//! Curador, listagem de artefatos (T35). Comportamentos citam a spec #49: linha 57 (historia 11: Artifacts
//! continua listando os arquivos criados por ferramentas bem-sucedidas da conversa vinculada) e linha 95
//! (Curador: `artifacts` recebe a conversa verificada pela Identidade e devolve a lista).
//! DRAWERS.md, Curador, "Nunca faz": editar o TODO.md, atribuir arquivo a ferramenta que falhou,
//! conhecer a tela ou o lancador, usar o Despacho.
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use watchdog_curador::artifacts::{discover, safe_path};
use watchdog_identidade::{Binding, IdentityError};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("curador-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn binding(kind: &str, history: &Path) -> Binding {
    Binding {
        kind: kind.into(), session: "s1".into(), account: "/acct".into(), pane: "p".into(), terminal: "t".into(),
        workspace: "w".into(), history: history.display().to_string(), pid: 1, started: "1".into(),
    }
}

fn write_log(path: &Path, rows: &[Value]) {
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    fs::write(path, text).unwrap();
}

fn patch(id: &str, text: &str, ok: bool) -> Vec<Value> {
    vec![
        json!({"type": "response_item", "payload": {"type": "custom_tool_call", "name": "apply_patch", "call_id": id, "input": text}}),
        json!({"type": "response_item", "payload": {"type": "custom_tool_call_output", "call_id": id,
            "output": if ok { "Success. Updated the following files:\n" } else { "Failed to apply patch" }}}),
    ]
}

fn run(kind: &str, repo: &Path, log: &Path) -> Result<Value, IdentityError> {
    let b = binding(kind, log);
    discover(repo, &mut || Ok(b.clone()))
}

fn paths(value: &Value) -> Vec<String> {
    value["artifacts"].as_array().unwrap().iter().map(|a| a["path"].as_str().unwrap().to_string()).collect()
}

#[test]
fn successful_patch_is_listed_with_state_digest_and_evidence() {
    // spec #49 linha 57
    let repo = scratch("ok");
    let log = repo.join("history.jsonl");
    fs::write(repo.join("a.txt"), "hello\n").unwrap();
    write_log(&log, &patch("c", "*** Begin Patch\n*** Add File: a.txt\n+hello\n*** End Patch", true));
    let out = run("codex", &repo, &log).unwrap();
    let entry = &out["artifacts"][0];
    assert_eq!((entry["path"].as_str(), entry["state"].as_str(), entry["summary"].as_str()), (Some("a.txt"), Some("present"), Some("add file · present")));
    assert_eq!(entry["digest"], "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03");
    assert_eq!(entry["provenance"], "successful-tool-path; current-bytes-unproven");
    assert!(entry["evidence"][0].as_str().unwrap().starts_with("byte:"));
    let keys: Vec<&str> = entry.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["path", "operations", "evidence", "state", "digest", "provenance", "summary", "agent"]);
    let top: Vec<&str> = out.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(top, ["artifacts", "history", "session", "source_digest", "incomplete", "issues", "scope"]);
}

#[test]
fn a_file_touched_by_a_failed_tool_is_not_listed() {
    // T35 aceite; DRAWERS.md Curador "atribuir arquivo a ferramenta que falhou"
    let repo = scratch("failed");
    let log = repo.join("h.jsonl");
    let mut rows = patch("a", "*** Add File: failed.txt", false);
    rows.extend(patch("b", "*** Add File: fine.txt", true));
    write_log(&log, &rows);
    assert_eq!(paths(&run("codex", &repo, &log).unwrap()), ["fine.txt"]);
}

#[test]
fn claude_tool_use_and_result_pair_and_sidechains_are_ignored() {
    let repo = scratch("claude");
    let log = repo.join("h.jsonl");
    let use_row = |id: &str, file: &str, side: bool| json!({"isSidechain": side, "message": {"content": [
        {"type": "tool_use", "id": id, "name": "Write", "input": {"file_path": file}}]}});
    let result = |id: &str, text: &str| json!({"message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": text}]}});
    write_log(&log, &[
        use_row("1", "w.md", false), result("1", "File created successfully"),
        use_row("2", "side.md", true), result("2", "File created successfully"),
        use_row("3", "err.md", false), result("3", "Error: not found"),
        json!({"message": {"content": "plain text"}}),
    ]);
    let out = run("claude", &repo, &log).unwrap();
    assert_eq!(paths(&out), ["w.md"]);
    assert_eq!(out["artifacts"][0]["operations"], json!(["write"]));
}

#[test]
fn outside_parent_links_and_odd_names_are_not_attributed() {
    let repo = scratch("safe");
    fs::write(repo.join("real"), "x").unwrap();
    std::os::unix::fs::symlink("/etc/passwd", repo.join("link")).unwrap();
    for bad in [json!(null), json!(""), json!("a\u{1}b"), json!("../out"), json!("link"), json!("/etc/passwd"), json!("//repo/x"), json!(7)] {
        assert_eq!(safe_path(&repo, &bad), None, "{bad}");
    }
    assert_eq!(safe_path(&repo, &json!("./sub//x/")), Some(repo.join("sub/x")));
    assert_eq!(safe_path(&repo, &json!(repo.join("real").display().to_string())), Some(repo.join("real")));
    assert_eq!(safe_path(&repo, &json!("link/inside")), None);
}

#[test]
fn exact_exec_wrapper_is_attributed_and_other_javascript_is_not() {
    let repo = scratch("exec");
    let log = repo.join("h.jsonl");
    let call = |id: &str, code: String| vec![
        json!({"type": "response_item", "payload": {"type": "custom_tool_call", "name": "exec", "call_id": id, "input": code}}),
        json!({"type": "response_item", "payload": {"type": "custom_tool_call_output", "call_id": id, "output": "Script completed\nOutput:\n{}"}}),
    ];
    let wrapper = |file: &str| format!("text(await tools.apply_patch({}));", json!(format!("*** Add File: {file}")));
    let mut rows = call("1", wrapper("w.txt"));
    rows.extend(call("2", format!("{}text(\"fabricated success\");", wrapper("x.txt"))));
    rows.extend(call("3", format!("  {} \n", wrapper("y.txt").replace(");", ")"))));
    rows.extend(call("4", wrapper("z.txt") + ";"));
    write_log(&log, &rows);
    assert_eq!(paths(&run("codex", &repo, &log).unwrap()), ["w.txt", "y.txt"]);
}

#[test]
fn rename_delete_and_unreadable_targets_keep_their_state() {
    let repo = scratch("states");
    let log = repo.join("h.jsonl");
    fs::write(repo.join("new"), "r").unwrap();
    fs::create_dir(repo.join("dir")).unwrap();
    write_log(&log, &patch("c", "*** Update File: old\n*** Move to: new\n*** Delete File: gone\n*** Add File: dir\n*** Add File: new", true));
    let out = run("codex", &repo, &log).unwrap();
    let states: Vec<(String, String)> = out["artifacts"].as_array().unwrap().iter()
        .map(|a| (a["path"].as_str().unwrap().into(), a["state"].as_str().unwrap().into())).collect();
    assert_eq!(states, [("old", "missing"), ("new", "present"), ("gone", "missing"), ("dir", "unavailable")].map(|(a, b)| (a.to_string(), b.to_string())));
    assert_eq!(out["artifacts"][1]["summary"], "move to, add file · present");
    assert_eq!(out["artifacts"][1]["evidence"].as_array().unwrap().len(), 4);
}

#[test]
fn partial_tail_and_malformed_records_are_reported_not_listed() {
    let repo = scratch("partial");
    let log = repo.join("h.jsonl");
    let mut text: String = patch("a", "*** Add File: a", true)[0].to_string() + "\n{not json\n";
    text.push_str("{\"type\":");
    fs::write(&log, text).unwrap();
    let out = run("codex", &repo, &log).unwrap();
    assert_eq!(out["incomplete"], true);
    assert!(out["issues"][0].as_str().unwrap().starts_with("malformed record at byte:"));
    assert_eq!(out["artifacts"], json!([]));
}

#[test]
fn a_conversation_without_tool_results_is_an_empty_list_not_an_error() {
    // DRAWERS.md Curador: "conversa sem resposta nova devolve lista vazia, nao erro"
    let repo = scratch("empty");
    let log = repo.join("h.jsonl");
    fs::write(&log, "").unwrap();
    let out = run("codex", &repo, &log).unwrap();
    assert_eq!((out["artifacts"].clone(), out["incomplete"].clone()), (json!([]), json!(false)));
}

#[test]
fn the_conversation_is_proved_before_and_after_and_must_stay_the_same() {
    // spec #49 linha 95; Python: `session.verify()` no comeco e no fim, identidade comparada.
    let repo = scratch("identity");
    let log = repo.join("h.jsonl");
    fs::write(&log, "").unwrap();
    let mut calls = 0;
    let first = binding("codex", &log);
    let mut second = first.clone();
    second.session = "other".into();
    let result = discover(&repo, &mut || {
        calls += 1;
        Ok(if calls == 1 { first.clone() } else { second.clone() })
    });
    assert_eq!(result, Err(IdentityError::Runtime("Artifact source identity changed".into())));
    assert_eq!(calls, 2);
    let refused = discover(&repo, &mut || Err(IdentityError::Runtime("replaced".into())));
    assert_eq!(refused, Err(IdentityError::Runtime("replaced".into())));
}

#[test]
fn results_are_judged_like_the_python_regexes() {
    let repo = scratch("judge");
    let log = repo.join("h.jsonl");
    let call = |id: &str, file: &str, output: Value| vec![
        json!({"type": "response_item", "payload": {"type": "function_call", "name": "Write", "call_id": id, "arguments": json!({"file_path": file}).to_string()}}),
        json!({"type": "response_item", "payload": {"type": "function_call_output", "call_id": id, "output": output}}),
    ];
    let mut rows = vec![];
    for (name, output) in [
        ("good", json!("File created SUCCESSFULLY")), ("dotless", json!("Wrote (written) ok")), ("denied", json!("created but Permission DENIED")),
        ("bad", json!("nothing happened")), ("list", json!([{"text": "updated"}])), ("listerr", json!([{"text": "updated", "error": 1}])),
        ("ſuccess", json!("ſuccess")), ("errflag", json!({"is_error": true, "content": "created"})), ("content", json!({"content": "applied"})),
    ] {
        rows.extend(call(name, name, output));
    }
    write_log(&log, &rows);
    assert_eq!(paths(&run("codex", &repo, &log).unwrap()), ["good", "dotless", "list", "ſuccess", "content"]);
}

#[test]
fn json_only_python_parses_is_left_to_python() {
    // `NaN` e valido para o `json.loads` do Python e nao para o `serde_json`: quem chama encaminha.
    let repo = scratch("nan");
    let log = repo.join("h.jsonl");
    write_log(&log, &[
        json!({"type": "response_item", "payload": {"type": "function_call", "name": "Write", "call_id": "n", "arguments": "{\"file_path\": \"a\", \"x\": NaN}"}}),
        json!({"type": "response_item", "payload": {"type": "function_call_output", "call_id": "n", "output": "created"}}),
    ]);
    assert!(matches!(run("codex", &repo, &log), Err(IdentityError::Unsupported(_))));
}

#[test]
fn the_curador_has_no_dependency_on_ui_dispatch_delivery_and_never_edits_project_files() {
    // T35 aceite; DRAWERS.md Curador "Nunca faz": conhecer a tela ou o lancador, usar o Despacho, editar o TODO.md.
    let manifest = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    for forbidden in ["watchdog-ui", "watchdog-despacho", "watchdog-entrega"] {
        assert!(!manifest.contains(forbidden), "curador depends on {forbidden}");
    }
    // O adaptador de linha de comando (T49, #74) mora aqui e pergunta a Identidade quem esta no pane; so ele e o
    // `serve` e a frente do painel (T40) criam o cliente do Herdr. A logica do Curador (`artifacts`, ...) continua sem tocar no Herdr.
    const ADAPTERS: [&str; 3] = ["artifacts_command.rs", "serve.rs", "panel.rs"];
    let (mut code, mut logic) = (String::new(), String::new());
    for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        code += &text;
        if !ADAPTERS.contains(&path.file_name().unwrap().to_str().unwrap()) {
            logic += &text;
        }
    }
    let strip = |text: &str| -> String { text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n") };
    let (code, logic) = (strip(&code), strip(&logic));
    for forbidden in [
        "fs::write",
        "remove_file",
        "OpenOptions",
        "TODO.md",
        "send-text",
        "launcher",
        "watchdog_ui",
        "watchdog_despacho",
        "edit::change",
        "replace_via_exchange",
    ] {
        assert!(!code.contains(forbidden), "curador mentions {forbidden}");
    }
    // #49 lines 58, 95 (story 12): review caches and temporary model schema are
    // allowed; edits of project files are exclusively a confirmed TODO operation.
    let review = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/review.rs")).unwrap();
    assert!(review.contains("root.write_atomic(") && review.contains("reviews/{key}.json"));
    assert!(review.contains("folder.0.join(\"schema.json\")"));
    assert!(!logic.contains("Herdr"), "a logica do curador mentions Herdr");
}
