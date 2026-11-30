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

impl Binding {
    /// `Binding(**dict)`: todos os campos precisam existir com o tipo certo (senao `TypeError`/`KeyError`).
    pub fn from_json(value: &Value) -> Result<Binding, String> {
        let text = |name: &str| -> Result<String, String> {
            value.get(name).and_then(Value::as_str).map(String::from).ok_or_else(|| format!("'{name}'"))
        };
        Ok(Binding {
            kind: text("kind")?,
            session: text("session")?,
            account: text("account")?,
            pane: text("pane")?,
            terminal: text("terminal")?,
            workspace: text("workspace")?,
            history: text("history")?,
            pid: value.get("pid").and_then(Value::as_i64).ok_or_else(|| "'pid'".to_string())?,
            started: text("started")?,
        })
    }
}
