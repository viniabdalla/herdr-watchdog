//! `project-instructions` e `project-plan` servidos pelo Rust (ticket T28).
//! Cada teste cita a linha de DRAWERS.md (gaveta TODO, "Nunca faz" e "Testes A/B") ou do ticket que o exige;
//! a comparacao byte a byte com o Python esta em `tests/test_parity.py` (WATCHDOG_BIN).
use serde_json::Value;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::route::Answer as Outcome;
use watchdog_todo::cli::{run_instructions, run_plan};
use watchdog_todo::difflib::unified_diff;

const ID: &str = "9f4cdfb9-3b30-4d69-a178-aa3ff61301a6";
const TODO: &str = "---\nwatchdog_todo: 1\n---\n## Next\n- [ ] Plain\n  ID: 9f4cdfb9-3b30-4d69-a178-aa3ff61301a6\n  Resumo: R.\n  Origem: pedido-humano\n  Execução:\n    D.\n  Aceite:\n    A.\n";

struct Box {
    base: PathBuf,
    repo: PathBuf,
    root: StateRoot,
}

impl Box {
    fn new() -> Box {
        let base = std::env::temp_dir().join(format!("wd-t28-{}-{}", std::process::id(), disk::uuid4_hex()));
        let repo = base.join("repo");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("TODO.md"), TODO).unwrap();
        Box { root: StateRoot::new(base.join("state")), repo: fs::canonicalize(&repo).unwrap(), base }
    }
    fn args(&self, action: &str, extra: &[&str]) -> Vec<String> {
        let mut v = vec![action.to_string(), "--repo".to_string(), self.repo.display().to_string()];
        v.extend(extra.iter().map(|s| s.to_string()));
        v
    }
    fn instructions(&self, action: &str, extra: &[&str]) -> (i32, String, String) {
        done(run_instructions(&self.args(action, extra), &self.base, &self.root))
    }
    fn plan(&self, source: &str) -> (i32, String, String) {
        let args: Vec<String> = ["--repo", &self.repo.display().to_string(), "--source", source, "--format", "watchdog-plan-v1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        done(run_plan(&args, &self.base))
    }
}

impl Drop for Box {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn done(outcome: Outcome) -> (i32, String, String) {
    match outcome {
        Outcome::Done { code, stdout, stderr } => (code, String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap()),
        Outcome::Exit(_) | Outcome::NotMine => panic!("expected the Rust drawer to answer with its output"),
    }
}

fn tree(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                out.push(path.strip_prefix(base).unwrap().display().to_string());
            }
        }
    }
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn preview_and_check_serve_in_rust_and_write_nothing() {
    // DRAWERS.md TODO "Nunca faz": gravar sem previa e confirmacao; ticket T28 criterio 1.
    let b = Box::new();
    for action in ["preview", "check"] {
        let (code, out, _) = b.instructions(action, &[]);
        assert_eq!(code, 0);
        let data: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(data["agent_reading"], "manual-unobserved");
        // AGENTS.md e docs/agents/todo.md; um CLAUDE.md ausente e criado pelo `watchdog setup` (F2, 2026-12-02).
        assert_eq!(data["files"].as_array().unwrap().len(), 2);
    }
    assert_eq!(tree(&b.repo), vec!["TODO.md"]);
    assert!(!b.root.path().exists());
}

#[test]
fn apply_without_confirmation_or_with_a_stale_preview_leaves_every_file_untouched() {
    // DRAWERS.md TODO "Nunca faz": editar a partir de uma foto velha; "Testes A/B": o arquivo nao muda.
    let b = Box::new();
    fs::write(b.repo.join("AGENTS.md"), "# Projeto\n").unwrap();
    let (_, shown, _) = b.instructions("preview", &[]);
    let preview = b.base.join("preview.json");
    fs::write(&preview, &shown).unwrap();
    let file = preview.display().to_string();

    let (code, _, err) = b.instructions("apply", &["--preview-file", &file]);
    assert_eq!((code, err.contains("Explicit confirmation")), (1, true));
    fs::write(b.repo.join("AGENTS.md"), "# Projeto\nmexido por fora\n").unwrap();
    let (code, _, err) = b.instructions("apply", &["--preview-file", &file, "--confirm"]);
    assert_eq!(code, 1);
    assert!(err.contains("Stale or modified preview"), "{err}");
    assert_eq!(fs::read_to_string(b.repo.join("AGENTS.md")).unwrap(), "# Projeto\nmexido por fora\n");
    assert_eq!(tree(&b.repo), vec!["AGENTS.md", "TODO.md"]);
}

#[test]
fn confirmed_apply_installs_the_displayed_preview_then_reports_current() {
    let b = Box::new();
    let (_, shown, _) = b.instructions("preview", &[]);
    let preview = b.base.join("preview.json");
    fs::write(&preview, &shown).unwrap();
    let (code, out, err) = b.instructions("apply", &["--preview-file", &preview.display().to_string(), "--confirm"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["status"], "current");
    assert!(fs::read_to_string(b.repo.join("AGENTS.md")).unwrap().contains("watchdog-todo:begin"));
    // Nunca cria o arquivo do tracker: so o aponta como ausente.
    assert!(!b.repo.join("docs/agents/issue-tracker.md").exists());
}

#[test]
fn symlink_and_non_regular_files_are_refused_by_the_base_read_for_every_caller() {
    // Ticket T28 criterio 3: a recusa e da Base (`disk::read_strict`), nao de cada chamador.
    let b = Box::new();
    fs::write(b.base.join("outside.md"), "x").unwrap();
    symlink(b.base.join("outside.md"), b.repo.join("AGENTS.md")).unwrap();
    let (code, _, err) = b.instructions("preview", &[]);
    assert_eq!(code, 1);
    assert!(err.contains("Unsafe file"), "{err}");
    fs::remove_file(b.repo.join("AGENTS.md")).unwrap();

    fs::create_dir(b.repo.join("CLAUDE.md")).unwrap();
    assert!(b.instructions("check", &[]).2.contains("Is a directory"));
    fs::remove_dir(b.repo.join("CLAUDE.md")).unwrap();

    fs::write(b.repo.join("plan.json"), "{}").unwrap();
    fs::hard_link(b.repo.join("plan.json"), b.repo.join("twin.json")).unwrap();
    assert!(b.plan("plan.json").2.contains("single link required"));
    fs::remove_file(b.repo.join("twin.json")).unwrap();
    symlink(b.base.join("outside.md"), b.repo.join("linked.json")).unwrap();
    assert!(b.plan("linked.json").2.contains("Symlink path refused"));
}

#[test]
fn reading_a_plan_authorizes_nothing_and_never_edits_the_todo() {
    // docs/project-plans.md: authorized false, commands in tests are data, no TODO edit.
    let b = Box::new();
    let plan = format!(
        r#"{{"format":"watchdog-plan-v1","tasks":[{{"id":"{ID}","allowed_files":["src/app.py"],"acceptance":["ok"],"tests":["touch pwned"],"dependencies":[]}}]}}"#
    );
    fs::write(b.repo.join("plan.json"), plan).unwrap();
    let (code, out, _) = b.plan("plan.json");
    assert_eq!(code, 0);
    let data: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(data["authorized"], false);
    assert_eq!(data["contracts"][0]["tests"][0], "touch pwned");
    assert!(!b.repo.join("pwned").exists());
    assert_eq!(fs::read_to_string(b.repo.join("TODO.md")).unwrap(), TODO);
    assert_eq!(tree(&b.repo), vec!["TODO.md", "plan.json"]);
    assert!(!b.root.path().exists());
}

#[test]
fn invalid_plans_are_refused_in_rust_with_the_python_message() {
    let b = Box::new();
    let task = |extra: &str| format!(r#"{{"format":"watchdog-plan-v1","tasks":[{{"id":"{ID}","allowed_files":["a"],"acceptance":["x"],"tests":["t"],"dependencies":[]{extra}}}]}}"#);
    for (text, message) in [
        (task(r#","extra":1"#), "Task contract requires"),
        (task("").replace(ID, "unknown"), "Unknown, closed or duplicate task ID"),
        (task("").replace(r#"["a"]"#, r#"["../a"]"#), "Path escapes project scope"),
        (task("").replace(r#""dependencies":[]"#, &format!(r#""dependencies":["{ID}"]"#)), "Dependency cycle"),
        (r#"{"format":"watchdog-plan-v1","format":"x","tasks":[]}"#.to_string(), "Duplicate JSON field"),
        (r#"{"format":"other","tasks":[]}"#.to_string(), "Invalid declared plan schema"),
    ] {
        fs::write(b.repo.join("plan.json"), text).unwrap();
        let (code, out, err) = b.plan("plan.json");
        assert_eq!((code, out.as_str()), (1, ""), "{message}");
        assert!(err.contains(message), "{message}: {err}");
    }
}

#[test]
fn unusual_arguments_and_unparseable_json_go_back_to_python() {
    // Ajuda, erro de uso e JSON invalido tem texto do `argparse`/`json` do Python: repassar.
    let b = Box::new();
    let root = &b.root;
    for args in [vec![], vec!["-h"], vec!["preview"], vec!["preview", "--repo"], vec!["bogus", "--repo", "x"], vec!["preview", "--re", "x"]] {
        let args: Vec<String> = args.into_iter().map(String::from).collect();
        assert_eq!(run_instructions(&args, &b.base, root), Outcome::NotMine, "{args:?}");
    }
    fs::write(b.repo.join("plan.json"), "not json").unwrap();
    assert_eq!(
        run_plan(&["--repo", &b.repo.display().to_string(), "--source", "plan.json", "--format", "watchdog-plan-v1"].map(String::from), &b.base),
        Outcome::NotMine
    );
    assert_eq!(run_plan(&["--human"].map(String::from), &b.base), Outcome::NotMine);
}

#[test]
fn unified_diff_matches_python_difflib() {
    // `''.join(difflib.unified_diff(a, b, fromfile='f', tofile='f'))` para um caso conhecido.
    let a = ["um\n", "dois\n", "tres\n", "quatro\n", "cinco\n", "seis\n", "sete\n", "oito\n", "nove\n", "dez\n"];
    let mut c = a.to_vec();
    c[1] = "DOIS\n";
    c.remove(8);
    assert_eq!(
        unified_diff(&a, &c, "f", "f"),
        "--- f\n+++ f\n@@ -1,10 +1,9 @@\n um\n-dois\n+DOIS\n tres\n quatro\n cinco\n seis\n sete\n oito\n-nove\n dez\n"
    );
    assert_eq!(unified_diff(&a, &a, "f", "f"), "");
}
