//! Estado do vinculo do lider (porta de `watchdog_app/store.py`, so o que o Religar usa): a pasta
//! `<chave>.json`/`<chave>.lock` do Watchdog, e a transferencia dos paineis de um vinculo para o
//! seguinte. Nunca grava na pasta do Left Undone.
//!
//! A transferencia primeiro abre mao (`transferring`), depois ativa o sucessor, depois sela o
//! original (`released`): uma queda no meio deixa os paineis indisponiveis, nunca dois donos ativos.
use crate::Binding;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use watchdog_base::disk::{lock_exclusive, mkdir_private, os_error_message, py_path_str, read_regular, resolve, write_atomic_at, FileLock, MAX_READ};
use watchdog_base::herdr::Herdr;
use watchdog_base::pyjson::{dumps, STATE};
use watchdog_base::sha256::sha256_hex;

pub type Res<T> = Result<T, String>;

pub fn key_error<T>(name: &str) -> Res<T> {
    Err(format!("'{name}'"))
}

pub fn read_json(path: &Path) -> Res<Value> {
    let raw = read_regular(path, MAX_READ).map_err(|e| os_error_message(&e, Some(path)))?;
    let text = String::from_utf8(raw).map_err(|e| format!("'utf-8' codec can't decode: {e}"))?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// `store.atomic`.
pub fn atomic(path: &Path, value: &Value) -> Res<()> {
    write_atomic_at(path, dumps(value, STATE).as_bytes()).map_err(|e| os_error_message(&e, Some(path)))
}

fn as_map(value: &Value) -> Res<&Map<String, Value>> {
    value.as_object().ok_or_else(|| "o estado do vínculo não é um objeto".to_string())
}

fn text<'a>(map: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    map.get(name).and_then(Value::as_str)
}

fn same_dir(path: &Path, root: &Path) -> bool {
    resolve(path).parent().map(Path::to_path_buf) == Some(resolve(root))
}

/// Verdade do Python: ausente, nulo, falso, zero e vazio sao falsos.
pub fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
    }
}

/// `correlated`: o salto de entrada atual, ou um salto verificado mantido numa volta explicita.
pub fn correlated(source: &Map<String, Value>, successor: &Map<String, Value>) -> bool {
    let operation = source.get("outgoing_transfer_operation").or_else(|| source.get("transfer_operation"));
    if !truthy(operation) {
        return false;
    }
    let mut receipts = vec![json!({"operation": successor.get("transfer_operation"), "predecessor": successor.get("predecessor_binding")})];
    if let Some(Value::Array(more)) = successor.get("accepted_incoming_transfers") {
        receipts.extend(more.iter().cloned());
    }
    receipts.iter().any(|r| {
        r.get("operation") == operation
            && r.get("predecessor").cloned().unwrap_or(Value::Null) == source.get("binding").cloned().unwrap_or(Value::Null)
    })
}

pub struct Store {
    pub root: PathBuf,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Store {
        Store { root: root.into() }
    }

    /// `<chave>.json` do vinculo.
    pub fn file(&self, binding: &Binding) -> PathBuf {
        self.root.join(format!("{}.json", binding.key()))
    }

    pub fn lock_key(&self, key: &str) -> Res<FileLock> {
        mkdir_private(&self.root).map_err(|e| os_error_message(&e, Some(&self.root)))?;
        let path = self.root.join(format!("{key}.lock"));
        lock_exclusive(&path).map_err(|e| os_error_message(&e, Some(&path)))
    }

    pub fn save(&self, binding: &Binding, state: &Value) -> Res<()> {
        atomic(&self.file(binding), state)
    }

    /// Um retorno so reaproveita um ancestral liberado do dono ativo dos recursos.
    fn retired_target(&self, target: &Path, source_file: &Path, source: &Map<String, Value>, new: &Binding, repo: &Path) -> Res<Option<Value>> {
        let repo_text = py_path_str(&resolve(repo));
        let mut current = target.to_path_buf();
        let mut seen: Vec<PathBuf> = vec![];
        let mut retired: Option<Value> = None;
        for _ in 0..16 {
            if watchdog_base::disk::is_symlink(&current) || !same_dir(&current, &self.root) {
                return Err("Successor binding must stay in Watchdog state".into());
            }
            let value = read_json(&current)?;
            let map = as_map(&value)?;
            if text(map, "repo") != Some(repo_text.as_str()) || !truthy(source.get("yazi_client_id")) || map.get("yazi_client_id") != source.get("yazi_client_id") {
                return Err("Destination belongs to another project or panel group".into());
            }
            if current == source_file {
                return Ok(retired);
            }
            if seen.contains(&current) || text(map, "ownership") != Some("released") {
                return Err("Panel ownership already changed; destination is not a released ancestor".into());
            }
            seen.push(current.clone());
            if retired.is_none() {
                retired = Some(value.clone());
                let binding = map.get("binding").and_then(Value::as_object);
                let differs = ["kind", "account", "session"].iter().any(|k| {
                    let have = binding.and_then(|b| b.get(*k)).and_then(Value::as_str);
                    let want = match *k {
                        "kind" => &new.kind,
                        "account" => &new.account,
                        _ => &new.session,
                    };
                    have != Some(want.as_str())
                });
                if differs {
                    return Err("Destination conversation identity differs".into());
                }
            }
            let Some(next) = text(map, "successor_binding_file") else { return key_error("successor_binding_file") };
            let following = PathBuf::from(next);
            if watchdog_base::disk::is_symlink(&following) || !same_dir(&following, &self.root) {
                return Err("Successor binding must stay in Watchdog state".into());
            }
            let successor = read_json(&following)?;
            if !correlated(map, as_map(&successor)?) {
                return Err("Successor panel transfer correlation changed".into());
            }
            current = following;
        }
        Err("Panel redirect chain is cyclic or too long".into())
    }

    /// Abre mao primeiro e depois ativa o sucessor com os mesmos recursos de painel.
    pub fn transfer(&self, source_file: &Path, old: &Binding, new: &Binding, repo: &Path, operation_id: &str, api: &Herdr) -> Res<String> {
        let target = self.root.join(format!("{}.json", new.key()));
        if resolve(source_file) != resolve(&self.root.join(format!("{}.json", old.key()))) {
            return Err("Panel transfer requires the canonical Watchdog binding file".into());
        }
        let repo_text = py_path_str(&resolve(repo));
        let source_text = py_path_str(source_file);
        let mut keys = vec![old.key(), new.key()];
        keys.sort();
        keys.dedup();
        let mut held = vec![];
        for key in &keys {
            held.push(self.lock_key(key)?);
        }
        let mut state = read_json(source_file)?;
        let (old_json, new_json) = (old.to_json(), new.to_json());
        {
            let map = as_map(&state)?;
            let active = map.get("ownership").map_or(true, |v| v.as_str() == Some("active"));
            if old.key() == new.key()
                && text(map, "last_refresh_operation") == Some(operation_id)
                && map.get("binding") == Some(&new_json)
                && text(map, "repo") == Some(repo_text.as_str())
                && active
            {
                return Ok(source_text);
            }
            if map.get("binding") != Some(&old_json) || text(map, "repo") != Some(repo_text.as_str()) {
                return Err("Source panel ownership changed".into());
            }
        }
        let journal = self.root.join("transfers").join(format!("{}.json", sha256_hex(operation_id.as_bytes())));
        let target_text = py_path_str(&target);
        if journal.exists() {
            let record = read_json(&journal)?;
            let r = as_map(&record)?;
            if text(r, "operation") != Some(operation_id)
                || text(r, "source") != Some(source_text.as_str())
                || r.get("old") != Some(&old_json)
                || r.get("new") != Some(&new_json)
                || text(r, "repo") != Some(repo_text.as_str())
            {
                return Err("Transfer journal identity changed".into());
            }
            let Some(successor) = r.get("successor") else { return key_error("successor") };
            let ownership = text(as_map(&state)?, "ownership").map(String::from);
            if matches!(ownership.as_deref(), Some("released") | Some("transferring")) {
                if text(as_map(&state)?, "outgoing_transfer_operation") != Some(operation_id) {
                    return Err("Another operation owns this transfer".into());
                }
                if target.exists() {
                    let current = read_json(&target)?;
                    if Some(&current) == r.get("previous_target") {
                        self.save(new, successor)?;
                    } else if &current != successor {
                        let c = as_map(&current)?;
                        let accepted = text(c, "transfer_operation") == Some(operation_id)
                            && c.get("predecessor_binding") == Some(&old_json)
                            && c.get("binding") == Some(&new_json)
                            && text(c, "repo") == Some(repo_text.as_str())
                            && text(c, "ownership") == Some("active");
                        if !accepted {
                            return Err("Successor changed after interrupted transfer".into());
                        }
                    }
                } else {
                    self.save(new, successor)?;
                }
                let map = state.as_object_mut().expect("objeto");
                map.insert("ownership".into(), json!("released"));
                map.insert("successor_binding_file".into(), json!(target_text));
                atomic(source_file, &state)?;
                return Ok(target_text);
            }
        }
        {
            let map = as_map(&state)?;
            if matches!(text(map, "ownership"), Some("released") | Some("transferring")) {
                return Err("Panel ownership already changed; inspect transfer without retry".into());
            }
            if !matches!(map.get("operation"), None | Some(Value::Null)) && text(map, "operation") != Some("ready") {
                return Err("Panel layout operation is unfinished; transfer was withheld".into());
            }
        }
        let retired = if new.key() != old.key() && target.exists() {
            self.retired_target(&target, source_file, as_map(&state)?, new, repo)?
        } else {
            None
        };
        let mut panes = Map::new();
        if let Some(existing) = state.get("panes") {
            let existing = existing.as_object().ok_or_else(|| "'panes'".to_string())?;
            for (role, pane) in existing {
                let value = if role == "left_undone" { pane.clone() } else { api.panel(pane, repo).map_err(|e| e.to_string())? };
                panes.insert(role.clone(), value);
            }
        }
        let conversation = api.checked(&new.pane, &new.terminal).map_err(|e| e.to_string())?;
        if old.key() == new.key() {
            // Religar explicito da mesma conversa: renova no lugar, preservando a correlacao dos paineis antigos.
            let map = state.as_object_mut().expect("objeto");
            let mut reopened = map.get("reopened").and_then(Value::as_array).cloned().unwrap_or_default();
            reopened.push(old_json.clone());
            let keep = reopened.len().saturating_sub(5);
            map.insert("reopened".into(), Value::Array(reopened[keep..].to_vec()));
            map.insert("binding".into(), new_json.clone());
            map.insert("conversation".into(), conversation);
            map.insert("panes".into(), Value::Object(panes));
            map.insert("last_refresh_operation".into(), json!(operation_id));
            atomic(source_file, &state)?;
            return Ok(source_text);
        }
        let mut successor = state.clone();
        {
            let s = successor.as_object_mut().expect("objeto");
            s.insert("panes".into(), Value::Object(panes));
            s.insert("conversation".into(), conversation);
            s.insert("binding".into(), new_json.clone());
            s.insert("binding_file".into(), json!(target_text));
            s.insert("ownership".into(), json!("active"));
            s.insert("transfer_operation".into(), json!(operation_id));
            s.insert("predecessor_binding".into(), old_json.clone());
            if let Some(Value::Object(p)) = s.get_mut("panes") {
                p.shift_remove("left_undone");
            }
            s.shift_remove("accepted_incoming_transfers");
            s.shift_remove("reopened");
            if let Some(Value::Object(retired)) = &retired {
                let mut receipts = retired.get("accepted_incoming_transfers").and_then(Value::as_array).cloned().unwrap_or_default();
                if let Some(op) = retired.get("transfer_operation").filter(|v| truthy(Some(v))) {
                    let Some(predecessor) = retired.get("predecessor_binding") else { return key_error("predecessor_binding") };
                    receipts.push(json!({"operation": op, "predecessor": predecessor}));
                }
                s.insert("accepted_incoming_transfers".into(), Value::Array(receipts));
                let mut reopened = retired.get("reopened").and_then(Value::as_array).cloned().unwrap_or_default();
                let Some(binding) = retired.get("binding") else { return key_error("binding") };
                reopened.push(binding.clone());
                let keep = reopened.len().saturating_sub(5);
                s.insert("reopened".into(), Value::Array(reopened[keep..].to_vec()));
                let left_undone = retired.get("panes").and_then(|p| p.get("left_undone")).filter(|v| truthy(Some(v)));
                if let Some(pane) = left_undone {
                    if let Some(Value::Object(p)) = s.get_mut("panes") {
                        p.insert("left_undone".into(), pane.clone());
                    }
                }
            }
            s.shift_remove("outgoing_transfer_operation");
            s.shift_remove("successor_binding_file");
        }
        atomic(
            &journal,
            &json!({"operation": operation_id, "source": source_text, "old": old_json, "new": new_json,
                    "repo": repo_text, "successor": successor, "previous_target": retired}),
        )?;
        {
            let map = state.as_object_mut().expect("objeto");
            map.insert("ownership".into(), json!("transferring"));
            map.insert("outgoing_transfer_operation".into(), json!(operation_id));
            let kept: Map<String, Value> = map.get("panes").and_then(Value::as_object).ok_or_else(|| "'panes'".to_string())?
                .iter().filter(|(k, _)| *k == "left_undone").map(|(k, v)| (k.clone(), v.clone())).collect();
            map.insert("panes".into(), Value::Object(kept));
        }
        atomic(source_file, &state)?;
        self.save(new, &successor)?;
        {
            let map = state.as_object_mut().expect("objeto");
            map.insert("ownership".into(), json!("released"));
            map.insert("successor_binding_file".into(), json!(target_text));
        }
        atomic(source_file, &state)?;
        drop(held);
        Ok(target_text)
    }
}
