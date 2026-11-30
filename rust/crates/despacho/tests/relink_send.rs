//! O envio do Religar pelo Despacho (T34, issue #58), contra o dublê do Herdr e um `/proc` falso.
//! Spec #49 (Testing Decisions): cada "nunca faz" vira teste; DRAWERS.md, ficha do Despacho
//! ("digitar num pane sem passar pela Entrega") e da Identidade ("digitar em pane: quem envia o
//! comando do Religar e o Despacho, pela Entrega").
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use watchdog_base::herdr::Herdr;
use watchdog_base::panelock::PaneLocks;
use watchdog_despacho::relink::{fence_path, Attempt, Delivery};
use watchdog_entrega::Entrega;
use watchdog_identidade::engine::Engine;
use watchdog_identidade::relink::{Origin, Relink};
use watchdog_identidade::{Binding, Context};

const OLD: &str = "0aaaaaaa-0000-4000-8000-000000000001";
const REF: &str = "0123456789abcdef0123456789abcdef";
const PID: i64 = 4242;

struct Rig {
    dir: PathBuf,
    entrega: Entrega,
    herdr: Herdr,
    context: Context,
    proc_root: PathBuf,
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl Rig {
    fn new(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("wd-relink-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let repo = dir.join("repo");
        fs::create_dir_all(&repo).unwrap();
        let account = dir.join("account");
        let pane = json!({"pane_id": "w1:p1", "terminal_id": "T1", "workspace_id": "w1", "tab_id": "t1", "agent": "codex",
                          "agent_status": "idle", "session": OLD, "draft": "", "screen": "", "submitted": [],
                          "pids": [PID], "cwd": repo.to_string_lossy(), "session_kind": "id"});
        write(&dir.join("double/state.json"), &json!({"panes": [pane], "consume_on_enter": true}).to_string());
        write(&dir.join("double/calls.jsonl"), "");
        let double = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/support/herdr_double/herdr");
        let wrapper = dir.join("herdr");
        write(&wrapper, &format!("#!/bin/sh\nHERDR_DOUBLE_DIR='{}' exec python3 '{}' \"$@\"\n", dir.join("double").display(), double.display()));
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        // /proc falso: um Codex interativo em primeiro plano, no pane w1:p1, dentro do projeto.
        let proc_root = dir.join("proc");
        let process = proc_root.join(PID.to_string());
        let stat = format!("{PID} (codex) S 1 100 100 34816 100 4194560 0 0 0 0 0 0 0 0 20 0 1 0 777 0 0");
        write(&process.join("stat"), &stat);
        write(&process.join("comm"), "codex\n");
        write(&process.join("cmdline"), "codex\0");
        write(&process.join("environ"), &format!("HERDR_PANE_ID=w1:p1\0CODEX_HOME={}\0", account.display()));
        std::os::unix::fs::symlink(&repo, process.join("cwd")).unwrap();
        write(&account.join("skills/religar/SKILL.md"), "skill");
        let home = dir.join("home");
        fs::create_dir_all(&home).unwrap();
        let locks = PaneLocks::from_env_values(Some(dir.join("xdg").as_os_str()), Some(home.as_os_str()), None);
        Rig {
            entrega: Entrega { locks, herdr_bin: wrapper.clone().into_os_string(), watcher: None },
            herdr: Herdr::new(wrapper, None),
            context: Context { home, left_undone_state: dir.join("lu-state") },
            proc_root,
            dir,
        }
    }

    fn engine(&self) -> Engine<'_> {
        let mut engine = Engine::new(&self.herdr, &self.context);
        engine.proc_root = self.proc_root.clone();
        engine
    }

    fn candidate(&self) -> Binding {
        let account = fs::canonicalize(self.dir.join("account")).unwrap_or_else(|_| self.dir.join("account"));
        Binding {
            kind: "codex".into(), session: OLD.into(), account: account.to_string_lossy().into_owned(), pane: "w1:p1".into(),
            terminal: "T1".into(), workspace: "w1".into(), history: String::new(), pid: PID, started: "777".into(),
        }
    }

    fn repo(&self) -> PathBuf {
        fs::canonicalize(self.dir.join("repo")).unwrap()
    }

    fn state_path(&self) -> PathBuf {
        self.dir.join("double/state.json")
    }

    fn state(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.state_path()).unwrap()).unwrap()
    }

    fn edit(&self, change: impl FnOnce(&mut Value)) {
        let mut state = self.state();
        change(&mut state);
        fs::write(self.state_path(), state.to_string()).unwrap();
    }

    fn calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.dir.join("double/calls.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect())
            .collect()
    }

    fn typed(&self) -> Vec<Vec<String>> {
        self.calls().into_iter().filter(|c| c[0] == "pane" && (c[1] == "send-text" || c[1] == "send-keys")).collect()
    }

    fn delivery<'a>(&'a self, engine: &'a Engine<'a>) -> Delivery<'a> {
        Delivery { entrega: &self.entrega, engine, state_root: self.dir.join("wstate"), home: self.context.home.clone() }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn pending() -> Attempt {
    Attempt { state: "pending".into(), notice: None }
}

fn state_of(job: &serde_json::Map<String, Value>) -> String {
    job["state"].as_str().unwrap().to_string()
}

#[test]
fn the_command_is_pasted_once_submitted_once_and_marked_sent_only_after_the_composer_empties() {
    // issue #58: "the Despacho sends it through the Entrega"; Python `relink_delivery.step` order of states.
    let rig = Rig::new("flow");
    let engine = rig.engine();
    let delivery = rig.delivery(&engine);
    delivery.prepare(REF, &rig.candidate(), &rig.repo(), None, None).unwrap();
    let record: Value = serde_json::from_str(&fs::read_to_string(delivery.record_path(REF).unwrap()).unwrap()).unwrap();
    assert_eq!(record.as_object().unwrap().keys().collect::<Vec<_>>(), ["ref", "candidate", "repo", "session", "state", "notice"]);
    assert_eq!(record["state"], "waiting");
    let mut seen = vec![];
    for _ in 0..4 {
        let job = delivery.step(REF, pending(), None).unwrap();
        seen.push(state_of(&job));
    }
    assert_eq!(seen, ["pasting", "materialized", "submitting", "sent"]);
    assert_eq!(rig.typed(), [vec!["pane", "send-text", "w1:p1", &format!("$religar {REF}")], vec!["pane", "send-keys", "w1:p1", "Enter"]]);
    assert_eq!(rig.state()["panes"][0]["submitted"], json!([format!("$religar {REF}")]));
    // a sent invocation is never sent again
    delivery.step(REF, pending(), None).unwrap();
    assert_eq!(rig.typed().len(), 2);
}

#[test]
fn a_human_draft_or_a_busy_agent_makes_the_command_wait_without_typing() {
    // DRAWERS.md Entrega: never overwrite a person's draft; Python waits for an idle agent and a free composer.
    let rig = Rig::new("wait");
    let engine = rig.engine();
    let delivery = rig.delivery(&engine);
    delivery.prepare(REF, &rig.candidate(), &rig.repo(), None, None).unwrap();
    rig.edit(|s| s["panes"][0]["draft"] = json!("rascunho humano"));
    let job = delivery.step(REF, pending(), None).unwrap();
    assert_eq!((state_of(&job).as_str(), job["notice"].as_str()), ("waiting", Some("Aguardando rascunho livre · w1:p1")));
    rig.edit(|s| {
        s["panes"][0]["draft"] = json!("");
        s["panes"][0]["agent_status"] = json!("working");
    });
    let job = delivery.step(REF, pending(), None).unwrap();
    assert_eq!(job["notice"], "Aguardando agente ocupado · w1:p1");
    assert!(rig.typed().is_empty());
}

#[test]
fn an_uncertain_invocation_is_never_sent_again() {
    // DRAWERS.md Entrega/Despacho: never resend an uncertain delivery; Python: "sem repetição".
    let rig = Rig::new("uncertain");
    let engine = rig.engine();
    let delivery = rig.delivery(&engine);
    delivery.prepare(REF, &rig.candidate(), &rig.repo(), None, None).unwrap();
    assert_eq!(state_of(&delivery.step(REF, pending(), None).unwrap()), "pasting");
    // a person edits the draft after the paste: whatever is there is not ours any more
    rig.edit(|s| s["panes"][0]["draft"] = json!("outra coisa"));
    let job = delivery.step(REF, pending(), None).unwrap();
    assert_eq!((state_of(&job).as_str(), job["notice"].as_str()), ("uncertain", Some("Entrega incerta: rascunho alterado; sem repetição")));
    assert_eq!(job["unresolved"], true);
    let before = rig.typed().len();
    for _ in 0..3 {
        assert_eq!(state_of(&delivery.step(REF, pending(), None).unwrap()), "uncertain");
    }
    assert_eq!(rig.typed().len(), before, "no second paste and no Enter");
    assert!(rig.typed().iter().all(|c| c[1] != "send-keys"), "an altered draft is never submitted");
}

#[test]
fn a_retargeted_pane_before_the_paste_fails_closed_and_cancelling_releases_the_fence() {
    // DRAWERS.md Entrega: stop when the pane identity changed; Python `step` for cancelled/failed/confirmed.
    let rig = Rig::new("identity");
    let engine = rig.engine();
    let delivery = rig.delivery(&engine);
    delivery.prepare(REF, &rig.candidate(), &rig.repo(), None, None).unwrap();
    rig.edit(|s| s["panes"][0]["terminal_id"] = json!("T-OUTRO"));
    let job = delivery.step(REF, pending(), None).unwrap();
    assert_eq!(state_of(&job), "failed");
    assert!(rig.typed().is_empty());
    // a new attempt starts clean; the cancelled/failed attempt of the Identity frees its fence
    let other = "fedcba9876543210fedcba9876543210";
    rig.edit(|s| s["panes"][0]["terminal_id"] = json!("T1"));
    let pending_path = rig.entrega.locks.pending_path("w1:p1", None).unwrap();
    assert!(fence_path(&pending_path).exists());
    let again = delivery.prepare(other, &rig.candidate(), &rig.repo(), None, None);
    assert_eq!(again.unwrap_err(), "Religar anterior ainda protege este pane; confira a entrega pendente");
    let job = delivery.step(REF, Attempt { state: "cancelled".into(), notice: Some("Religar cancelado".into()) }, None).unwrap();
    assert_eq!((state_of(&job).as_str(), job["notice"].as_str()), ("cancelled", Some("Religar cancelado")));
    assert!(!fence_path(&pending_path).exists());
    delivery.prepare(other, &rig.candidate(), &rig.repo(), None, None).unwrap();
}

#[test]
fn an_older_delivery_in_flight_for_the_pane_holds_the_invocation_back() {
    // Python: an invocation never overtakes an older queued delivery to the same pane.
    let rig = Rig::new("queue");
    let engine = rig.engine();
    let delivery = rig.delivery(&engine);
    delivery.prepare(REF, &rig.candidate(), &rig.repo(), None, None).unwrap();
    let pending_path = rig.entrega.locks.pending_path("w1:p1", None).unwrap();
    write(&pending_path, &json!({"phase": "pasting", "keys": []}).to_string());
    let job = delivery.step(REF, pending(), None).unwrap();
    assert_eq!(job["notice"], "Aguardando entrega anterior em voo ou incerta; confira a fila antes de Religar");
    assert!(rig.typed().is_empty());
    assert!(pending_path.exists(), "the older delivery was not touched");
}

#[test]
fn an_unprepared_invocation_is_uncertain_and_types_nothing() {
    let rig = Rig::new("unprepared");
    let engine = rig.engine();
    let job = rig.delivery(&engine).step(REF, pending(), None).unwrap();
    assert_eq!(job["notice"], "Envio não preparado; invocação não será repetida");
    assert!(rig.typed().is_empty());
}

#[test]
fn start_asks_the_identity_for_the_request_and_sends_the_text_it_returned_without_the_identity_typing() {
    // issue #58: "Identity persists the request and returns the command text, the Despacho sends it".
    let rig = Rig::new("start");
    let engine = rig.engine();
    let state_root = rig.dir.join("wstate");
    let candidate = rig.candidate();
    let store = watchdog_identidade::store::Store::new(&state_root);
    let file = store.file(&candidate);
    let repo = rig.repo();
    let state = json!({"version": 1, "repo": repo.to_string_lossy(), "binding": candidate.to_json(), "panes": {}, "yazi_client_id": "1", "layout": 2});
    store.save(&candidate, &state).unwrap();
    let relink = Relink {
        state_root: state_root.clone(),
        engine: &engine,
        codex_thread_id: None,
        sources: vec![("HERDR_BIN_PATH".into(), rig.entrega.herdr_bin.to_string_lossy().into_owned())],
    };
    let origin = Origin { binding: candidate.clone(), file: file.clone(), repo: repo.clone() };
    let delivery = rig.delivery(&engine);
    let reference = delivery.start(&relink, &origin, &candidate, None).unwrap();
    assert!(rig.typed().is_empty(), "starting only persists the request; nothing is typed yet");
    let request: Value = serde_json::from_str(&fs::read_to_string(state_root.join(format!("relink/{reference}.json"))).unwrap()).unwrap();
    assert_eq!((request["state"].as_str(), request["pane"].as_str()), (Some("pending"), Some("w1:p1")));
    // a second start while the first still protects the pane is refused
    let second = delivery.start(&relink, &origin, &candidate, None);
    assert_eq!(second.unwrap_err(), "Religar anterior ainda protege este pane; confira a entrega pendente");
    let job = delivery.step(&reference, pending(), None).unwrap();
    assert_eq!(state_of(&job), "pasting");
    assert_eq!(rig.typed(), [vec!["pane", "send-text", "w1:p1", &format!("$religar {reference}")]]);
    // the Identity alone confirms, and only with the marker: without it nothing is confirmed
    assert_eq!(relink.read(&reference).unwrap()["state"], "pending");
}
