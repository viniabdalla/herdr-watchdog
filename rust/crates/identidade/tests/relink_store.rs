//! O vinculo do lider e a transferencia dos paineis (`store.py`, usada pelo Religar): abre mao primeiro,
//! ativa o sucessor depois; uma queda no meio nunca deixa dois donos ativos e so a mesma operacao a conclui.
//! Spec #49 story 27 (o vinculo segue o lider ate o novo pane); mesmas mensagens do Python.
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use watchdog_base::herdr::Herdr;
use watchdog_identidade::store::Store;
use watchdog_identidade::Binding;

fn binding(session: &str, terminal: &str) -> Binding {
    Binding {
        kind: "codex".into(), session: session.into(), account: "/acc".into(), pane: "w1:p1".into(), terminal: terminal.into(),
        workspace: "w1".into(), history: "/h".into(), pid: 7, started: "1".into(),
    }
}

struct Rig {
    dir: PathBuf,
    herdr: Herdr,
    store: Store,
    repo: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("wd-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("repo")).unwrap();
        // Herdr que so conhece `pane get` (o pane w1:p1 no terminal T1; o painel p9 foi restaurado como T9b).
        let wrapper = dir.join("herdr");
        let script = r#"#!/bin/sh
case "$*" in
  "pane get w1:p1") echo '{"result":{"pane":{"pane_id":"w1:p1","terminal_id":"T1","tab_id":"t1"}}}' ;;
  "pane get w1:p9") echo '{"result":{"pane":{"pane_id":"w1:p9","terminal_id":"T9b","tab_id":"t1","cwd":"REPO"}}}' ;;
  *) echo "unknown pane" >&2; exit 1 ;;
esac
"#.replace("REPO", &dir.join("repo").to_string_lossy());
        fs::write(&wrapper, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        Rig { herdr: Herdr::new(wrapper, None), store: Store::new(dir.join("state")), repo: fs::canonicalize(dir.join("repo")).unwrap(), dir }
    }

    fn open(&self, old: &Binding, panes: Value) -> PathBuf {
        let state = json!({"version": 1, "repo": self.repo.to_string_lossy(), "binding": old.to_json(), "panes": panes,
                           "yazi_client_id": "1", "layout": 2});
        self.store.save(old, &state).unwrap();
        self.store.file(old)
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_panels_follow_the_leader_to_the_new_conversation_and_the_old_owner_is_sealed() {
    let rig = Rig::new("follow");
    let (old, new) = (binding("s-old", "T1"), binding("s-new", "T1"));
    let source = rig.open(&old, json!({"tasks": {"pane_id": "w1:p9", "terminal_id": "T9", "tab_id": "t1"}, "left_undone": {"pane_id": "w1:p5"}}));
    let target = rig.store.transfer(&source, &old, &new, &rig.repo, "op-1", &rig.herdr).unwrap();
    assert_eq!(target, rig.store.file(&new).to_string_lossy());
    let sealed = Rig::read(&source);
    assert_eq!((sealed["ownership"].as_str(), sealed["outgoing_transfer_operation"].as_str()), (Some("released"), Some("op-1")));
    assert_eq!(sealed["successor_binding_file"], target.as_str());
    assert_eq!(sealed["panes"], json!({"left_undone": {"pane_id": "w1:p5"}}), "only the Left Undone pane stays with its owner");
    let active = Rig::read(Path::new(&target));
    assert_eq!((active["ownership"].as_str(), active["binding"].clone()), (Some("active"), new.to_json()));
    // a panel restored by Herdr under a new terminal id is refreshed, not refused
    assert_eq!(active["panes"]["tasks"], json!({"pane_id": "w1:p9", "terminal_id": "T9b", "tab_id": "t1", "restored_from": "T9"}));
    assert!(active["panes"].get("left_undone").is_none());
    assert_eq!(active["predecessor_binding"], old.to_json());
}

#[test]
fn only_the_same_operation_finishes_an_interrupted_transfer_and_nothing_is_active_twice() {
    // store.py: "A crash between writes leaves panels unavailable, never two active owners."
    let rig = Rig::new("crash");
    let (old, new) = (binding("s-old", "T1"), binding("s-new", "T1"));
    let source = rig.open(&old, json!({"tasks": {"pane_id": "w1:p9", "terminal_id": "T9b", "tab_id": "t1"}}));
    let target = PathBuf::from(rig.store.transfer(&source, &old, &new, &rig.repo, "op-1", &rig.herdr).unwrap());
    // the crash: the source relinquished but the successor was never written
    let mut state = Rig::read(&source);
    state["ownership"] = json!("transferring");
    fs::write(&source, state.to_string()).unwrap();
    fs::remove_file(&target).unwrap();
    assert_eq!(rig.store.transfer(&source, &old, &new, &rig.repo, "op-2", &rig.herdr).unwrap_err(), "Panel ownership already changed; inspect transfer without retry");
    assert!(!target.exists(), "another operation never activates the successor");
    assert_eq!(rig.store.transfer(&source, &old, &new, &rig.repo, "op-1", &rig.herdr).unwrap(), target.to_string_lossy());
    assert_eq!(Rig::read(&source)["ownership"], "released");
    assert_eq!(Rig::read(&target)["ownership"], "active");
    // once released, a different operation can no longer move the panels from the old owner
    let again = rig.store.transfer(&source, &old, &new, &rig.repo, "op-3", &rig.herdr);
    assert_eq!(again.unwrap_err(), "Panel ownership already changed; inspect transfer without retry");
}

#[test]
fn a_source_that_is_not_the_canonical_binding_file_or_changed_is_refused() {
    let rig = Rig::new("refuse");
    let (old, new) = (binding("s-old", "T1"), binding("s-new", "T1"));
    let source = rig.open(&old, json!({}));
    let elsewhere = rig.dir.join("copy.json");
    fs::copy(&source, &elsewhere).unwrap();
    assert_eq!(rig.store.transfer(&elsewhere, &old, &new, &rig.repo, "op", &rig.herdr).unwrap_err(), "Panel transfer requires the canonical Watchdog binding file");
    let other = binding("s-other", "T1");
    assert_eq!(rig.store.transfer(&source, &other, &new, &rig.repo, "op", &rig.herdr).unwrap_err(), "Panel transfer requires the canonical Watchdog binding file");
    // a destination terminal that changed under the new binding stops the transfer before anything is written
    let moved = binding("s-new", "T-OUTRO");
    assert_eq!(rig.store.transfer(&source, &old, &moved, &rig.repo, "op", &rig.herdr).unwrap_err(), "Pane terminal changed; refusing to rearrange it");
    assert!(Rig::read(&source).get("ownership").is_none());
}

#[test]
fn the_same_conversation_is_refreshed_in_place_and_repeating_the_operation_changes_nothing() {
    // store.py: "Explicit Religar of the same conversation: refresh in place."
    let rig = Rig::new("refresh");
    let old = binding("s-same", "T1");
    let source = rig.open(&old, json!({"tasks": {"pane_id": "w1:p9", "terminal_id": "T9b", "tab_id": "t1"}}));
    assert_eq!(rig.store.transfer(&source, &old, &old, &rig.repo, "op-r", &rig.herdr).unwrap(), source.to_string_lossy());
    let refreshed = fs::read_to_string(&source).unwrap();
    let state: Value = serde_json::from_str(&refreshed).unwrap();
    assert_eq!((state["reopened"].as_array().unwrap().len(), state["last_refresh_operation"].as_str()), (1, Some("op-r")));
    assert_eq!(rig.store.transfer(&source, &old, &old, &rig.repo, "op-r", &rig.herdr).unwrap(), source.to_string_lossy());
    assert_eq!(fs::read_to_string(&source).unwrap(), refreshed);
}
