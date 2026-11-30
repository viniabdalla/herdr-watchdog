use watchdog_base::sha256::sha256_hex;
use serde_json::{json, Value};

/// Uma conversa provada: agente, sessao nativa, conta, pane e terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub kind: String,
    pub session: String,
    pub account: String,
    pub pane: String,
    pub terminal: String,
    pub workspace: String,
    pub history: String,
    pub pid: i64,
    pub started: String,
}

impl Binding {
    /// Mesma chave do Python: sha256(kind NUL account NUL session).
    pub fn key(&self) -> String {
        sha256_hex(format!("{}\0{}\0{}", self.kind, self.account, self.session).as_bytes())
    }

    /// `dataclasses.asdict`, na ordem dos campos.
    pub fn to_json(&self) -> Value {
        json!({
            "kind": self.kind, "session": self.session, "account": self.account,
            "pane": self.pane, "terminal": self.terminal, "workspace": self.workspace,
            "history": self.history, "pid": self.pid, "started": self.started,
        })
    }
}
