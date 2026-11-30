//! Paridade com o Python (spec #49, "Suite de paridade"; ticket T27).
//!
//! `tests/support/todo_reference.py` roda a implementacao Python sobre as
//! fixtures de TODO.md que os testes Python ja usam (formato antigo posicional
//! e formato com ID estavel, mais variantes CRLF e sem quebra final) e grava o
//! que ela produz. Aqui a mesma sequencia roda em Rust e tudo e comparado:
//! fotos, classificacao de bloqueios, bytes gravados, historico, migracao,
//! grupo e as mensagens de erro.
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use watchdog_base::disk::StateRoot;
use watchdog_todo::dispatch_preview::classify;
use watchdog_todo::edit::{change, Action};
use watchdog_todo::format::Values;
use watchdog_todo::{long_run, migrate, Snapshot};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

fn reference() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let out = std::env::temp_dir().join(format!("wd-todo-reference-{}", std::process::id()));
        let status = Command::new("python3")
            .arg(repo_root().join("tests/support/todo_reference.py"))
            .arg(&out)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .status()
            .expect("python3 is required for the parity oracle");
        assert!(status.success(), "reference generator failed");
        out
    })
}

fn scratch(tag: &str, text: &str) -> (PathBuf, PathBuf, StateRoot) {
    let base = std::env::temp_dir().join(format!("wd-todo-{tag}-{}-{}", std::process::id(), watchdog_base::disk::uuid4_hex()));
    let repo = base.join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join("TODO.md"), text.as_bytes()).unwrap();
    let root = StateRoot::new(base.join("state"));
    (base, repo, root)
}

fn is_uuid(b: &[u8]) -> bool {
    b.len() == 36 && watchdog_todo::format::canonical_id(std::str::from_utf8(b).unwrap_or(""))
}

/// Troca por NEWID todo UUID que nao existia no arquivo original (IDs sorteados).
fn mask_ids(text: &str, original: &str) -> String {
    let known: HashSet<&[u8]> = original.as_bytes().windows(36).filter(|w| is_uuid(w)).collect();
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if i + 36 <= bytes.len() && is_uuid(&bytes[i..i + 36]) && !known.contains(&bytes[i..i + 36]) {
            out.extend_from_slice(b"NEWID");
            i += 36;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn mask_history(text: &str, original: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| {
            let t = l.trim_start();
            for key in ["\"event_id\":", "\"observed_at\":", "\"operation_id\":", "\"prepared_at\":", "\"project\":"] {
                if t.starts_with(key) {
                    let indent = &l[..l.len() - t.len()];
                    let comma = if t.ends_with(',') { "," } else { "" };
                    return format!("{indent}{key} MASK{comma}");
                }
            }
            l.to_string()
        })
        .collect();
    mask_ids(&lines.join("\n"), original)
}

fn outcome_eq(label: &str, expected: &Value, actual: Result<Value, String>, problems: &mut Vec<String>) {
    match (expected.get("ok"), expected.get("error"), actual) {
        (Some(ok), _, Ok(got)) => {
            if *ok != got {
                problems.push(format!("{label}: expected {ok} got {got}"));
            }
        }
        (_, Some(err), Err(got)) => {
            if err.as_str() != Some(got.as_str()) {
                problems.push(format!("{label}: expected error {err} got {got:?}"));
            }
        }
        (ok, err, got) => problems.push(format!("{label}: expected ok={ok:?} err={err:?}, got {got:?}")),
    }
}

fn fixtures() -> Vec<(String, String, Value)> {
    let mut list: Vec<_> = fs::read_dir(reference())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                String::from_utf8(fs::read(p.join("TODO.md")).unwrap()).unwrap(),
                serde_json::from_slice::<Value>(&fs::read(p.join("expected.json")).unwrap()).unwrap(),
            )
        })
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(list.len() > 30, "fixtures missing");
    list
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

#[test]
fn snapshots_match_python_on_every_fixture() {
    let mut problems = Vec::new();
    for (name, text, expected) in fixtures() {
        let (base, repo, _) = scratch("parse", &text);
        let got = Snapshot::read(&repo);
        match (&expected["parse"]["ok"], &expected["parse"]["error"], got) {
            (Value::Object(py), _, Ok(snapshot)) => {
                if py["digest"] != json!(snapshot.digest) || py["format_version"] != json!(snapshot.format_version) {
                    problems.push(format!("{name}: digest/version"));
                }
                let tasks = py["tasks"].as_array().unwrap();
                if tasks.len() != snapshot.tasks.len() {
                    problems.push(format!("{name}: {} tasks vs {}", tasks.len(), snapshot.tasks.len()));
                    continue;
                }
                for (p, r) in tasks.iter().zip(&snapshot.tasks) {
                    let same = str_of(p, "id") == r.id
                        && str_of(p, "section") == r.section
                        && str_of(p, "text") == r.text
                        && p["done"] == json!(r.done)
                        && p["start"] == json!(r.start)
                        && p["end"] == json!(r.end)
                        && str_of(p, "title") == r.title
                        && str_of(p, "summary") == r.summary
                        && str_of(p, "execution") == r.execution
                        && str_of(p, "acceptance") == r.acceptance
                        && str_of(p, "origin") == r.origin
                        && str_of(p, "reference") == r.reference
                        && str_of(p, "reason") == r.reason
                        && p["historical"] == json!(r.historical);
                    if !same {
                        problems.push(format!("{name}: task differs: {p} vs {r:?}"));
                    }
                }
                let py_m: Vec<(String, Vec<(String, String)>)> = py["migrations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|m| {
                        (
                            str_of(m, "kind").to_string(),
                            m["ids"].as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().into(), p[1].as_str().unwrap().into())).collect(),
                        )
                    })
                    .collect();
                let rs_m: Vec<_> = snapshot.migrations.iter().map(|m| (m.kind.clone(), m.ids.clone())).collect();
                if py_m != rs_m {
                    problems.push(format!("{name}: migrations differ"));
                }
            }
            (_, Value::String(message), Err(e)) => {
                if *message != e.0 {
                    problems.push(format!("{name}: error {message:?} vs {:?}", e.0));
                }
            }
            (a, b, c) => problems.push(format!("{name}: py ok={a} err={b}; rust {:?}", c.map(|s| s.tasks.len()))),
        }
        fs::remove_dir_all(base).ok();
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn blocker_classification_matches_python_including_ambiguous_references() {
    // docs/dispatch.md / spec #1 L76,159: uma referencia sem exatamente uma tarefa correspondente
    // vira "depende do Vini" (decisao humana pendente), nunca um bloqueio inventado.
    let mut problems = Vec::new();
    let mut ambiguous_seen = false;
    for (name, text, expected) in fixtures() {
        let Some(items) = expected["classify"].as_array() else { continue };
        let (base, repo, _) = scratch("classify", &text);
        let snapshot = Snapshot::read(&repo).unwrap();
        for (n, item) in items.iter().enumerate() {
            let ids: Vec<String> = item["ids"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_string()).collect();
            let got = classify(&snapshot, &ids).map_err(|e| e.0).map(|list| {
                Value::Array(
                    list.iter()
                        .map(|c| json!({"id": c.id, "title": c.title, "label": c.label, "outside": c.outside, "details": c.details}))
                        .collect(),
                )
            });
            if name == "blocker_ambiguous" {
                if let Ok(Value::Array(list)) = &got {
                    ambiguous_seen |= list.iter().any(|c| c["title"] == "Consumidor" && c["label"] == "depende do Vini");
                }
            }
            outcome_eq(&format!("{name}#{n}"), &item["outcome"], got, &mut problems);
        }
        fs::remove_dir_all(base).ok();
    }
    assert!(ambiguous_seen, "the ambiguous-reference fixture must classify as pending human decision");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn rust_actions(snapshot: &Snapshot, specs: &Value) -> Vec<Action> {
    specs
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let mut a = Action::of(s["kind"].as_str().unwrap());
            if let Some(i) = s["index"].as_u64() {
                a.id = Some(snapshot.tasks.get(i as usize).map_or("missing".to_string(), |t| t.id.clone()));
            }
            a.text = s["text"].as_str().map(str::to_string);
            a.reason = s["reason"].as_str().map(str::to_string);
            let mut fields = Values::default();
            for name in ["summary", "origin", "execution", "acceptance"] {
                if let Some(v) = s[name].as_str() {
                    fields.set(name, v.to_string());
                }
            }
            a.fields = fields;
            a
        })
        .collect()
}

#[test]
fn edits_write_the_same_bytes_and_history_as_python() {
    let mut problems = Vec::new();
    for (name, text, expected) in fixtures() {
        let Some(changes) = expected["changes"].as_array() else { continue };
        for c in changes {
            let label = format!("{name}/{}", str_of(c, "name"));
            let (base, repo, root) = scratch("change", &text);
            let snapshot = Snapshot::read(&repo).unwrap();
            let actions = rust_actions(&snapshot, &c["actions"]);
            let got = change(&snapshot, &actions, &root).map(|s| Value::String(mask_ids(&String::from_utf8(s.raw).unwrap(), &text))).map_err(|e| e.0);
            let mut want = c["outcome"].clone();
            if let Some(s) = want["ok"].as_str() {
                want["ok"] = Value::String(mask_ids(s, &text));
            }
            outcome_eq(&label, &want, got, &mut problems);
            let disk = String::from_utf8(fs::read(repo.join("TODO.md")).unwrap()).unwrap();
            if mask_ids(&disk, &text) != mask_ids(str_of(c, "todo"), &text) {
                problems.push(format!("{label}: file on disk differs"));
            }
            if c["outcome"].get("error").is_some() && disk != text {
                problems.push(format!("{label}: refused edit changed the file"));
            }
            if c["compare_history"] == json!(true) {
                let path = root.path().join(watchdog_todo::history::relative_path(&repo));
                let rust_hist = fs::read_to_string(&path).ok().map(|t| mask_history(&t, &text));
                let py_hist = c["history"].as_str().map(|t| mask_history(t, &text));
                if rust_hist != py_hist {
                    problems.push(format!("{label}: history differs\n--- py\n{py_hist:?}\n--- rust\n{rust_hist:?}"));
                }
            }
            fs::remove_dir_all(base).ok();
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn mask_proposal(mut p: Value) -> Value {
    p["repo"] = json!("REPO");
    if p["kind"] == "legacy" {
        for t in p["tasks"].as_array_mut().unwrap() {
            t["id"] = json!("NEW");
        }
    }
    p
}

#[test]
fn migration_preview_render_and_apply_match_python() {
    let mut problems = Vec::new();
    let none: migrate::BlockedRuns = &|_, _| Ok(Vec::new());
    for (name, text, expected) in fixtures() {
        let Some(m) = expected["migration"].as_object() else { continue };
        let (base, repo, root) = scratch("migrate", &text);
        let snap = Snapshot::read(&repo).unwrap();
        let (task_id, new_id) = if snap.format_version == 1 {
            match snap.tasks.iter().find(|t| !t.historical && !t.done) {
                Some(t) => (Some(t.id.clone()), Some("99999999-9999-4999-8999-999999999999".to_string())),
                None => (None, None),
            }
        } else {
            (None, None)
        };
        let preview = migrate::preview(&snap, task_id.as_deref(), new_id.as_deref(), none).map(mask_proposal).map_err(|e| e.0);
        let mut want = m["preview"].clone();
        if want.get("ok").is_some() {
            want["ok"] = mask_proposal(want["ok"].clone());
        }
        outcome_eq(&format!("{name}/preview"), &want, preview, &mut problems);
        if let Some(proposal) = m.get("proposal") {
            let mut proposal = proposal.clone();
            proposal["repo"] = json!(watchdog_base::disk::py_path_str(&snap.repo));
            let render = migrate::render(&snap, &proposal).map(|b| Value::String(String::from_utf8(b).unwrap())).map_err(|e| e.0);
            outcome_eq(&format!("{name}/render"), &m["render"], render, &mut problems);
            let mut stale = m["render_stale"]["proposal"].clone();
            stale["repo"] = proposal["repo"].clone();
            let stale_out = migrate::render(&snap, &stale).map(|b| Value::String(String::from_utf8(b).unwrap())).map_err(|e| e.0);
            outcome_eq(&format!("{name}/render_stale"), &m["render_stale"]["outcome"], stale_out, &mut problems);
            let unconfirmed = migrate::apply(&snap, &proposal, false, none, &root).map(|s| Value::String(String::from_utf8(s.raw).unwrap())).map_err(|e| e.0);
            outcome_eq(&format!("{name}/apply_unconfirmed"), &m["apply_unconfirmed"], unconfirmed, &mut problems);
            let applied = migrate::apply(&snap, &proposal, true, none, &root).map(|s| Value::String(String::from_utf8(s.raw).unwrap())).map_err(|e| e.0);
            outcome_eq(&format!("{name}/apply"), &m["apply"], applied, &mut problems);
            let disk = String::from_utf8(fs::read(repo.join("TODO.md")).unwrap()).unwrap();
            if disk != str_of(&expected["migration"], "apply_todo") {
                problems.push(format!("{name}: applied file differs"));
            }
            let path = root.path().join(watchdog_todo::history::relative_path(&repo));
            let rust_hist = fs::read_to_string(path).ok().map(|t| mask_history(&t, &text));
            let py_hist = m["apply_history"].as_str().map(|t| mask_history(t, &text));
            if rust_hist != py_hist {
                problems.push(format!("{name}: apply history differs"));
            }
        }
        fs::remove_dir_all(base).ok();
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn long_run_group_matches_python() {
    let mut problems = Vec::new();
    for (name, text, expected) in fixtures() {
        let Some(l) = expected["long_run"].as_object() else { continue };
        let (base, repo, root) = scratch("longrun", &text);
        let snap = Snapshot::read(&repo).unwrap();
        let identities: Vec<String> = snap.tasks.iter().map(|t| long_run::identity(&snap, t)).collect();
        let want: Vec<String> = l["identities"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().into()).collect();
        if identities != want {
            problems.push(format!("{name}: identities {identities:?} vs {want:?}"));
        }
        if l.contains_key("save") {
            let ids: Vec<String> = snap.tasks.iter().filter(|t| !t.done).map(|t| t.id.clone()).collect();
            let saved = long_run::save(&snap, &ids, &root).map(|g| json!(g)).map_err(|e| e.0);
            outcome_eq(&format!("{name}/save"), &l["save"], saved, &mut problems);
            let file = root.path().join(long_run::relative_path(&repo));
            if fs::read_to_string(&file).ok().as_deref() != l["file"].as_str() {
                problems.push(format!("{name}: group file differs"));
            }
            let members: Vec<Value> = long_run::members(&snap, &long_run::load(&repo, &root).unwrap().unwrap_or_default())
                .iter()
                .map(|t| t.map_or(Value::Null, |t| json!(t.id)))
                .collect();
            if Value::Array(members) != l["members"] {
                problems.push(format!("{name}: members differ"));
            }
            long_run::reset(&repo, &root).unwrap();
            if fs::read_to_string(&file).ok().as_deref() != l["after_reset"].as_str() {
                problems.push(format!("{name}: reset file differs"));
            }
        }
        fs::remove_dir_all(base).ok();
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
