//! Spec #78:50-51,64,69,73: exercise the CLI against an isolated checkout,
//! changing templates only after its binary has been built.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const WARNING: &str = "templates changed since this binary was built; rebuild watchdog-dev";

struct Checkout(PathBuf);
impl Checkout {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "wd-templates-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir_all(dir.join("project")).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        for name in ["docs/templates", "watchdog_app"] {
            copy_tree(&source.join(name), &dir.join(name));
        }
        fs::copy(source.join("watchdog"), dir.join("watchdog")).unwrap();
        // Keep writable executable descriptors out of the multithreaded test
        // process: a concurrent spawn can inherit one before exec closes it,
        // causing ETXTBSY when this fixture starts its freshly copied binary.
        assert!(Command::new("cp")
            .arg(env!("CARGO_BIN_EXE_watchdog"))
            .arg(dir.join("watchdog-dev"))
            .status()
            .unwrap()
            .success());
        Self(dir)
    }
    fn run(&self, command: &str, args: &[&str]) -> Output {
        Command::new(self.0.join("watchdog-dev"))
            .arg(command)
            .args(args)
            .arg("--repo")
            .arg(self.0.join("project"))
            .env_remove("WATCHDOG_PY_ENTRY")
            .env_remove("WATCHDOG_PYTHON")
            .env("WATCHDOG_STATE_DIR", self.0.join("state"))
            .current_dir(self.0.join("project"))
            .output()
            .unwrap()
    }
}
impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "__pycache__" {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        } else {
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn changed_templates_refuse_both_applies_without_writing_and_warn_for_reads() {
    let checkout = Checkout::new();
    let preview = checkout.run("project-instructions", &["preview"]);
    assert!(preview.status.success());
    let plan = checkout.0.join("plan.json");
    fs::write(&plan, &preview.stdout).unwrap();
    // Every setup template participates, including those used only by Python.
    for entry in fs::read_dir(checkout.0.join("docs/templates")).unwrap() {
        let path = entry.unwrap().path();
        let original = fs::read(&path).unwrap();
        fs::write(
            &path,
            [original.as_slice(), b"\n<!-- changed -->\n"].concat(),
        )
        .unwrap();
        for (command, args) in [
            (
                "project-instructions",
                vec![
                    "apply",
                    "--confirm",
                    "--preview-file",
                    plan.to_str().unwrap(),
                ],
            ),
            ("setup", vec!["apply", "--confirm"]),
        ] {
            let out = checkout.run(command, &args);
            assert!(
                !out.status.success(),
                "{command} wrote stale instructions: {}",
                path.display()
            );
            assert!(
                String::from_utf8_lossy(&out.stderr).contains(WARNING),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(fs::read_dir(checkout.0.join("project")).unwrap().count(), 0);
            assert!(!checkout.0.join("state").exists());
        }
        for command in ["project-instructions", "setup"] {
            for action in ["check", "preview"] {
                let out = checkout.run(command, &[action]);
                assert!(String::from_utf8_lossy(&out.stderr).contains(WARNING));
                let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
                assert!(report["files"].is_array(), "{command} {action} did not run");
            }
        }
        fs::write(path, original).unwrap();
    }
}

#[test]
fn matching_templates_keep_preview_check_and_apply_working_without_warning() {
    let checkout = Checkout::new();
    for command in ["project-instructions", "setup"] {
        for action in ["preview", "check"] {
            let out = checkout.run(command, &[action]);
            assert!(!String::from_utf8_lossy(&out.stderr).contains(WARNING));
            assert!(
                serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["files"]
                    .is_array()
            );
        }
    }
    let preview = checkout.run("project-instructions", &["preview"]);
    let plan = checkout.0.join("plan.json");
    fs::write(&plan, preview.stdout).unwrap();
    let out = checkout.run(
        "project-instructions",
        &[
            "apply",
            "--confirm",
            "--preview-file",
            plan.to_str().unwrap(),
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = checkout.run("setup", &["apply", "--confirm"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!String::from_utf8_lossy(&out.stderr).contains(WARNING));
    assert!(checkout.0.join("project/TODO.md").is_file());
}

#[test]
fn applies_with_options_before_the_action_are_also_refused() {
    // Spec #78:51,64: argparse accepts reordered options and unambiguous
    // abbreviations; these must not bypass the forwarded setup guard.
    let checkout = Checkout::new();
    let path = checkout.0.join("docs/templates/dispatch-agents.md");
    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str("\n<!-- changed -->\n");
    fs::write(path, text).unwrap();
    for command in ["setup", "project-instructions"] {
        for args in [
            vec!["--human", "apply", "--confirm"],
            vec!["--hum", "apply", "--confirm"],
        ] {
            let out = checkout.run(command, &args);
            assert!(!out.status.success());
            assert!(String::from_utf8_lossy(&out.stderr).contains(WARNING));
            assert_eq!(fs::read_dir(checkout.0.join("project")).unwrap().count(), 0);
            // The refusal happens before the Python/native argument validation.
            assert!(out.stdout.is_empty());
            assert_eq!(
                String::from_utf8_lossy(&out.stderr).trim(),
                format!("Warning: {WARNING}")
            );
        }
    }
}
