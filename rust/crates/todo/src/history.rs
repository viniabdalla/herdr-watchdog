//! Historico duravel de transicoes observadas do projeto. O TODO.md continua
//! sendo a autoridade: a trava do TODO serializa observacao e gravacao, uma
//! intencao gravada antes da troca sobrevive a uma queda, e a recuperacao nunca
//! grava o TODO.md.
use crate::edit::Action;
use crate::format::canonical_id;
use crate::snapshot::{locked, Snapshot};
use crate::{Error, Result};
use serde_json::{json, Map, Value};
use std::path::Path;
use watchdog_base::clock::utc_stamp;
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::pyjson;
use watchdog_base::sha256::sha256_hex;

const UNOBSERVED: &str = "external observation; verification not established";

pub fn relative_path(repo: &Path) -> String {
    format!("project-history/{}.json", sha256_hex(disk::py_path_str(&disk::resolve(repo)).as_bytes()))
}

pub fn load(repo: &Path, root: &StateRoot) -> Result<Value> {
    let path = root.path().join(relative_path(repo));
    if path.exists() {
        let bytes = disk::read_regular(&path, disk::MAX_READ).map_err(|e| Error::os(&e, Some(&path)))?;
        let text = watchdog_base::pytext::decode_utf8(&bytes).map_err(Error)?;
        let data: Value = serde_json::from_str(text).map_err(|e| Error(e.to_string()))?;
        if data.get("version") != Some(&json!(1)) || data.get("project").and_then(Value::as_str) != Some(&disk::py_path_str(repo)) {
            return Err(Error::new("Invalid project history"));
        }
        return Ok(data);
    }
    Ok(json!({"version": 1, "project": disk::py_path_str(repo), "digest": null, "states": {}, "events": [], "pending": null}))
}

fn save(repo: &Path, root: &StateRoot, data: &Value) -> Result<()> {
    let text = pyjson::dumps(data, pyjson::STATE);
    root.write_atomic(relative_path(repo), text.as_bytes()).map_err(|e| Error::os(&e, None))
}

pub fn states(snapshot: &Snapshot) -> Map<String, Value> {
    let mut map = Map::new();
    for t in snapshot.tasks.iter().filter(|t| canonical_id(&t.id)) {
        map.insert(t.id.clone(), json!({"state": t.section, "content_digest": sha256_hex(t.text.as_bytes())}));
    }
    map
}

fn absent() -> Value {
    json!({"state": "absent", "content_digest": null})
}

pub fn record(data: &mut Value, digest: &str, current: Map<String, Value>, evidence: &Map<String, Value>, observed_at: Option<String>) {
    if data["digest"] == json!(digest) && data["states"] == Value::Object(current.clone()) {
        return;
    }
    let old = data["states"].as_object().cloned().unwrap_or_default();
    let when = observed_at.unwrap_or_else(utc_stamp);
    let mut keys: Vec<&String> = old.keys().chain(current.keys()).collect();
    keys.sort();
    keys.dedup();
    let source = data["digest"].clone();
    let mut events = Vec::new();
    for key in keys {
        let before = old.get(key).cloned().unwrap_or_else(absent);
        let after = current.get(key).cloned().unwrap_or_else(absent);
        if before == after {
            continue;
        }
        events.push(json!({
            "event_id": disk::uuid4(),
            "id": key,
            "observed_at": when,
            "from": before["state"],
            "to": after["state"],
            "source_digest": source,
            "digest": digest,
            "before_content_digest": before["content_digest"],
            "content_digest": after["content_digest"],
            "evidence": evidence.get(key).cloned().unwrap_or_else(|| json!(UNOBSERVED)),
        }));
    }
    if let Some(list) = data["events"].as_array_mut() {
        list.extend(events);
    }
    data["digest"] = json!(digest);
    data["states"] = Value::Object(current);
}

pub fn recover(data: &mut Value, snapshot: &Snapshot) -> Result<()> {
    let pending = data["pending"].clone();
    if pending.is_null() || pending == json!(false) || pending == json!({}) {
        return Ok(());
    }
    if pending["after_digest"] == json!(snapshot.digest) {
        let evidence = pending["evidence"].as_object().cloned().unwrap_or_default();
        record(data, &snapshot.digest, states(snapshot), &evidence, Some(utc_stamp()));
    } else if pending["before_digest"] != json!(snapshot.digest) {
        // Mantem a intencao e avisa: bytes de outro editor nao sao atribuidos a esta operacao.
        return Err(Error::new("Project history recovery conflict; TODO differs from both saved intent digests"));
    }
    data["pending"] = Value::Null;
    Ok(())
}

/// Chamada com a trava do TODO segura, antes de qualquer troca.
pub fn prepare(snapshot: &Snapshot, raw: &[u8], root: &StateRoot, actions: &[Action]) -> Result<()> {
    let mut data = load(&snapshot.repo, root)?;
    recover(&mut data, snapshot)?;
    record(&mut data, &snapshot.digest, states(snapshot), &Map::new(), None);
    let target = Snapshot::parse(&snapshot.repo, raw)?;
    let mut evidence = Map::new();
    for action in actions {
        if let Some(id) = &action.id {
            let text: String = action.evidence.as_deref().unwrap_or("confirmed edit; verification not supplied").chars().take(2000).collect();
            evidence.insert(id.clone(), json!(text));
        }
    }
    data["pending"] = json!({
        "operation_id": disk::uuid4(),
        "prepared_at": utc_stamp(),
        "before_digest": snapshot.digest,
        "after_digest": target.digest,
        "evidence": evidence,
    });
    save(&snapshot.repo, root, &data)
}

/// Chamada com a trava segura, depois da troca bem-sucedida ou na recuperacao.
pub fn finish(snapshot: &Snapshot, root: &StateRoot) -> Result<Value> {
    let mut data = load(&snapshot.repo, root)?;
    recover(&mut data, snapshot)?;
    record(&mut data, &snapshot.digest, states(snapshot), &Map::new(), None);
    save(&snapshot.repo, root, &data)?;
    Ok(data)
}

pub fn observe(snapshot: &Snapshot, root: &StateRoot) -> Result<Value> {
    let _lock = locked(&snapshot.repo, root)?;
    let current = snapshot.assert_current()?;
    finish(&current, root)
}

pub fn read(repo: &Path, root: &StateRoot) -> Result<Value> {
    let repo = disk::resolve(repo);
    let _lock = locked(&repo, root)?;
    load(&repo, root)
}
