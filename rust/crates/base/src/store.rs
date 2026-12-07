//! Estado por conversa do Watchdog (como `watchdog_app/store.py`, so o que o lancador usa):
//! arquivo `<chave>.json`, trava `<chave>.lock` por `flock` (a mesma do Python, entao as duas
//! linguagens se esperam), preferencia de layout. A Base nao sabe o que e conversa: o chamador
//! entrega a identidade como JSON e a chave ja calculada.
use crate::disk::{self, FileLock, StateRoot};
use crate::pyjson::{dumps, STATE};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn panel_role(role: &str) -> bool {
    matches!(role, "tasks" | "progress" | "artifacts" | "files" | "agents")
}

pub fn retain_panels(state: &mut Value) {
    if let Some(panes) = state.get_mut("panes").and_then(Value::as_object_mut) {
        panes.retain(|role, _| panel_role(role));
    }
}

pub struct Store {
    root: StateRoot,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

impl Store {
    pub fn new(root: StateRoot) -> Self {
        Store { root }
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }

    pub fn file(&self, key: &str) -> PathBuf {
        self.root().join(format!("{key}.json"))
    }

    /// `Store.lock`: cria a pasta (0700) e segura a trava exclusiva da conversa ate soltar o valor.
    pub fn lock(&self, key: &str) -> Result<FileLock, String> {
        disk::mkdir_private(self.root()).map_err(|e| disk::os_error_message(&e, Some(self.root())))?;
        let path = self.root().join(format!("{key}.lock"));
        disk::lock_exclusive(&path).map_err(|e| disk::os_error_message(&e, Some(&path)))
    }

    /// `Store.load`: o estado gravado (conferido contra o projeto e a identidade) ou um novo.
    /// `binding` e a conversa verificada; `repo` o projeto ja resolvido.
    /// Com `link`, o vinculo e o pane (spec #66): a conversa nele muda sem mudar o vinculo, e a identidade gravada nao e comparada.
    pub fn load(&self, key: &str, binding: &Value, repo: &Path, link: bool) -> Result<Value, String> {
        let repo_text = disk::py_path_str(repo);
        let file = self.file(key);
        if file.exists() {
            let raw = std::fs::read(&file).map_err(|e| disk::os_error_message(&e, Some(&file)))?;
            let mut state: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
            if matches!(state.get("ownership").and_then(Value::as_str), Some("released") | Some("transferring")) {
                return Err("This leader relinquished its panels; open the successor binding".into());
            }
            if text(&state, "repo").as_deref() != Some(repo_text.as_str()) {
                return Err("This conversation already watches another project; use that project folder".into());
            }
            let stored = state.get("binding").ok_or("'binding'")?;
            for field in ["kind", "session", "account"] {
                if !link && stored.get(field) != binding.get(field) {
                    return Err("Stored conversation identity differs; state was not reused".into());
                }
            }
            retain_panels(&mut state);
            state["binding"] = binding.clone();
            return Ok(state);
        }
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let mut state = json!({
            "version": 1, "repo": repo_text, "binding": binding, "panes": {},
            "yazi_client_id": nanos.to_string(), "layout": self.preference(),
        });
        let legacy = self.root().join("preview.json");
        if legacy.exists() {
            let raw = std::fs::read(&legacy).map_err(|e| disk::os_error_message(&e, Some(&legacy)))?;
            let old: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
            let conversation = old.get("conversation").cloned().unwrap_or_else(|| json!({}));
            if old.get("repo") == state.get("repo")
                && conversation.get("pane_id") == binding.get("pane")
                && conversation.get("terminal_id") == binding.get("terminal")
            {
                state["panes"] = old.get("panes").cloned().unwrap_or_else(|| json!({}));
                if let Some(id) = old.get("yazi_client_id") {
                    state["yazi_client_id"] = id.clone();
                }
                state["adopted_preview"] = Value::Bool(true);
            }
        }
        retain_panels(&mut state);
        Ok(state)
    }

    pub fn save(&self, key: &str, state: &Value) -> Result<(), String> {
        let path = self.file(key);
        disk::write_atomic_at(&path, dumps(state, STATE).as_bytes()).map_err(|e| disk::os_error_message(&e, Some(&path)))
    }

    /// Ultimo layout escolhido (1 a 4), 2 se nao ha preferencia valida.
    pub fn preference(&self) -> i64 {
        std::fs::read(self.root().join("preferences.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
            .and_then(|value| value.get("layout").and_then(Value::as_i64))
            .filter(|n| (1..=4).contains(n))
            .unwrap_or(2)
    }

    pub fn remember(&self, preset: i64) -> Result<(), String> {
        let path = self.root().join("preferences.json");
        let mut map = Map::new();
        map.insert("layout".into(), json!(preset));
        disk::write_atomic_at(&path, dumps(&Value::Object(map), STATE).as_bytes()).map_err(|e| disk::os_error_message(&e, Some(&path)))
    }
}
