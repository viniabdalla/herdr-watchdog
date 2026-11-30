//! Itens "Nunca faz" da gaveta TODO e da parte de disco da Base (DRAWERS.md secao 2, T27).
//! Cada teste cita a linha da spec #49 ou do DRAWERS.md que o exige.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use watchdog_base::disk::{self, StateRoot};
use watchdog_todo::dispatch_preview::classify;
use watchdog_todo::edit::{change, Action};
use watchdog_todo::{long_run, migrate, Snapshot};

fn scratch(text: &str) -> (PathBuf, PathBuf, StateRoot) {
    let base = std::env::temp_dir().join(format!("wd-never-{}-{}", std::process::id(), disk::uuid4_hex()));
    let repo = base.join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join("TODO.md"), text).unwrap();
    (base.clone(), repo, StateRoot::new(base.join("state")))
}

const TEXT: &str = "## Next\n- [ ] T2 (#3) Worker\n- [ ] Outra\n## Done\n";

#[test]
fn stale_snapshot_is_refused_and_file_is_byte_identical() {
    // DRAWERS.md TODO "Nunca faz": editar a partir de uma foto velha; ticket T27 criterio 2.
    let (base, repo, root) = scratch(TEXT);
    let snapshot = Snapshot::read(&repo).unwrap();
    let outside = format!("{TEXT}- [ ] editada por fora\n");
    fs::write(repo.join("TODO.md"), &outside).unwrap();
    let error = change(&snapshot, &[Action::of("done").with_id(&snapshot.tasks[0].id)], &root).unwrap_err();
    assert!(error.0.contains("Task list changed"), "{error}");
    assert_eq!(fs::read(repo.join("TODO.md")).unwrap(), outside.as_bytes());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn legacy_format_is_never_migrated_silently() {
    // DRAWERS.md TODO "Nunca faz": migrar o formato antigo em silencio.
    let (base, repo, root) = scratch(TEXT);
    let snapshot = Snapshot::read(&repo).unwrap();
    let after = change(&snapshot, &[Action::of("done").with_id(&snapshot.tasks[0].id)], &root).unwrap();
    assert_eq!(after.format_version, 0);
    assert!(!String::from_utf8_lossy(&fs::read(repo.join("TODO.md")).unwrap()).contains("watchdog_todo"));
    let none: migrate::BlockedRuns = &|_, _| Ok(vec![]);
    let proposal = migrate::preview(&after, None, None, none).unwrap();
    let before = fs::read(repo.join("TODO.md")).unwrap();
    let refused = migrate::apply(&after, &proposal, false, none, &root).unwrap_err();
    assert!(refused.0.contains("--confirm"));
    assert_eq!(fs::read(repo.join("TODO.md")).unwrap(), before);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn acceptance_prose_never_creates_a_dependency() {
    // DRAWERS.md TODO "Nunca faz": inferir dependencia pelo texto de aceite.
    let id = "00000000-0000-4000-8000-000000000001";
    let text = format!(
        "---\nwatchdog_todo: 1\n---\n## Next\n- [ ] A\n  ID: {id}\n  Resumo: a\n  Origem: pedido-humano\n  Execução: fazer\n  Aceite: Bloqueado por: Fantasma.\n"
    );
    let (base, repo, _) = scratch(&text);
    let snapshot = Snapshot::read(&repo).unwrap();
    let result = classify(&snapshot, &[id.to_string()]).unwrap();
    assert_eq!(result[0].label, "livre");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn group_recognises_a_task_after_date_prefix_and_added_blocker() {
    // DRAWERS.md TODO "Testes A/B": o grupo reconhece a tarefa depois de prefixo de data e de bloqueio acrescentado.
    let (base, repo, root) = scratch(TEXT);
    let snapshot = Snapshot::read(&repo).unwrap();
    let group = long_run::save(&snapshot, &[snapshot.tasks[0].id.clone()], &root).unwrap();
    assert_eq!(group, vec!["ticket:T2#3".to_string()]);
    let blocked = change(&snapshot, &[Action::of("blocked").with_id(&snapshot.tasks[0].id).with_reason("Vini")], &root).unwrap();
    assert!(long_run::members(&blocked, &group)[0].is_some());
    let done = change(&blocked, &[Action::of("done").with_id(&blocked.tasks.iter().find(|t| t.title.contains("Blocked")).unwrap().id)], &root).unwrap();
    let found = long_run::members(&done, &group)[0].expect("task still in the group");
    assert!(found.done && found.title.contains("T2 (#3)"));
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn todo_crate_has_no_path_to_the_generation_1_run_store() {
    // Ticket T27 criterio 4; DRAWERS.md TODO "Nunca faz": ler o registro de execucoes da geracao 1.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        for word in ["RunStore", "mission_", "mission::", "\"runs\"", "\"runs/", "herdr"] {
            // Comentarios podem citar a geracao 1; codigo nao.
            let code: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            assert!(!code.contains(word), "{} mentions {word}", path.display());
        }
    }
    let manifest = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    assert!(!manifest.contains("watchdog-identidade") && !manifest.contains("watchdog-entrega"));
}

#[test]
fn rust_waits_for_a_lock_held_by_python_and_python_waits_for_rust() {
    // spec #49 Testing Decisions (interop de travas); DRAWERS.md Base "Testes A/B".
    let (base, repo, root) = scratch(TEXT);
    let lock = root.path().join(format!("todo-{}.lock", StateRoot::key_for(&disk::resolve(&repo))));
    fs::create_dir_all(root.path()).unwrap();
    let mut holder = Command::new("python3")
        .args(["-c", "import fcntl,sys,time\nf=open(sys.argv[1],'a');fcntl.flock(f,fcntl.LOCK_EX);print('held',flush=True);time.sleep(1.2)", lock.to_str().unwrap()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(holder.stdout.take().unwrap()), &mut line).unwrap();
    assert_eq!(line.trim(), "held");
    let started = Instant::now();
    let snapshot = Snapshot::read(&repo).unwrap();
    change(&snapshot, &[Action::of("add").with_text("Nova")], &root).unwrap();
    assert!(started.elapsed() >= Duration::from_millis(800), "Rust did not wait: {:?}", started.elapsed());
    holder.wait().unwrap();
    // Rust segura; Python nao consegue (LOCK_NB).
    let held = disk::lock_exclusive(&lock).unwrap();
    let status = Command::new("python3")
        .args(["-c", "import fcntl,sys\nf=open(sys.argv[1],'a')\ntry:\n fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB);sys.exit(1)\nexcept BlockingIOError:\n sys.exit(0)", lock.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(status.success(), "Python acquired a lock Rust holds");
    drop(held);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn writes_stay_in_the_state_folder_and_the_project_file() {
    // DRAWERS.md Base "Nunca faz": gravar fora da pasta do proprio Watchdog; ticket T27 "Writes are atomic and stay inside".
    let (base, repo, root) = scratch(TEXT);
    let snapshot = Snapshot::read(&repo).unwrap();
    change(&snapshot, &[Action::of("add").with_text("Nova")], &root).unwrap();
    let mut seen = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    walk(&base, &mut seen);
    let outside: Vec<_> = seen.iter().filter(|p| !p.starts_with(root.path()) && **p != repo.join("TODO.md")).collect();
    assert!(outside.is_empty(), "stray files: {outside:?}");
    assert!(root.join("../escape").is_err());
    fs::remove_dir_all(base).unwrap();
}
