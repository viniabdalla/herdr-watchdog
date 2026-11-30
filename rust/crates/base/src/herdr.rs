//! Falar com o Herdr, pela CLI ou pelo socket (como `watchdog_app/herdr.py`).
//!
//! Regra da ficha da Base: uma mutacao com resultado incerto nunca e repetida.
//! Aqui nada repete: o estouro dos 20 s devolve `HerdrError::Timeout`, que o
//! chamador reporta como "incerto" ("inspecione os panes antes de repetir").
//! O binario do Herdr e o caminho do socket chegam prontos; esta gaveta nao
//! consulta o ambiente.
use crate::exec::{self, ExecError, Output};
use serde_json::{json, Value};
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub const TIMEOUT: Duration = Duration::from_secs(20);
pub const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq)]
pub enum HerdrError {
    /// Estourou o limite: o comando pode ter sido executado. Nunca repetir.
    Timeout,
    /// Herdr respondeu com erro (ou nao pode ser executado).
    Failed(String),
}

impl HerdrError {
    pub fn uncertain(&self) -> bool {
        matches!(self, HerdrError::Timeout)
    }
}

impl std::fmt::Display for HerdrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HerdrError::Timeout => f.write_str("Herdr request timed out; inspect the panes before retrying"),
            HerdrError::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for HerdrError {}

#[derive(Debug, Clone)]
pub struct Herdr {
    bin: OsString,
    session: Option<String>,
    timeout: Duration,
    /// Ambiente proprio: todo `HERDR_*` herdado sai e estes valores entram (o servidor que o painel capturou).
    environment: Option<Vec<(OsString, OsString)>>,
}

impl Herdr {
    pub fn new(bin: impl Into<OsString>, session: Option<String>) -> Self {
        Herdr { bin: bin.into(), session, timeout: TIMEOUT, environment: None }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Usa o servidor indicado, nao o herdado do processo (`_TargetHerdr` do Religar).
    pub fn with_environment(mut self, environment: Vec<(OsString, OsString)>) -> Self {
        self.environment = Some(environment);
        self
    }

    fn command<I, S>(&self, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = Command::new(&self.bin);
        if let Some(environment) = &self.environment {
            for (key, _) in std::env::vars_os() {
                if key.to_string_lossy().starts_with("HERDR_") {
                    command.env_remove(key);
                }
            }
            command.envs(environment.iter().map(|(k, v)| (k, v)));
        }
        if let Some(session) = &self.session {
            command.arg("--session").arg(session);
        }
        command.args(args);
        command
    }

    /// Executa uma vez, com o limite de tempo, e devolve a saida bruta.
    pub fn exec<I, S>(&self, args: I) -> Result<Output, HerdrError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        exec::run(&mut self.command(args), self.timeout).map_err(|error| match error {
            ExecError::Timeout => HerdrError::Timeout,
            ExecError::Spawn(error) => HerdrError::Failed(os_message(&error, &self.bin)),
        })
    }

    /// Saida bruta (inclui snapshots ANSI do compositor).
    pub fn output<I, S>(&self, args: I) -> Result<String, HerdrError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let out = self.exec(args)?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if out.code != Some(0) {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let message = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else if !stdout.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                "Herdr command failed".to_string()
            };
            return Err(HerdrError::Failed(message));
        }
        Ok(stdout)
    }

    /// `result` da resposta JSON; saida vazia vale `{}`.
    pub fn call<I, S>(&self, args: I) -> Result<Value, HerdrError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let output = self.output(args)?;
        if output.trim().is_empty() {
            return Ok(json!({}));
        }
        let value: Value = serde_json::from_str(&output).map_err(|e| HerdrError::Failed(e.to_string()))?;
        reply(value)
    }
}

impl Herdr {
    /// `checked`: o pane existe e ainda e o mesmo terminal. Devolve o pane vivo.
    pub fn checked(&self, pane_id: &str, terminal_id: &str) -> Result<Value, HerdrError> {
        let live = self.pane_get(pane_id)?;
        if live.get("terminal_id").and_then(Value::as_str) != Some(terminal_id) {
            return Err(HerdrError::Failed("Pane terminal changed; refusing to rearrange it".into()));
        }
        Ok(live)
    }

    fn pane_get(&self, pane_id: &str) -> Result<Value, HerdrError> {
        let result = self.call(["pane", "get", pane_id])?;
        result.get("pane").cloned().ok_or_else(|| HerdrError::Failed("'pane'".into()))
    }

    /// `panel`: o registro de painel do Watchdog, atualizado quando o Herdr o restaurou depois de um
    /// reinicio (mesmo pane e aba, ainda dentro da pasta do projeto); qualquer outra coisa foi substituida.
    pub fn panel(&self, pane: &Value, repo: &Path) -> Result<Value, HerdrError> {
        let key = |name: &str| HerdrError::Failed(format!("'{name}'"));
        let pane_id = pane.get("pane_id").and_then(Value::as_str).ok_or_else(|| key("pane_id"))?;
        let recorded = pane.get("terminal_id").and_then(Value::as_str).ok_or_else(|| key("terminal_id"))?;
        let live = self.pane_get(pane_id)?;
        let current = live.get("terminal_id").and_then(Value::as_str).ok_or_else(|| key("terminal_id"))?;
        if current == recorded {
            return Ok(pane.clone());
        }
        let root = crate::disk::resolve(repo);
        let inside = ["cwd", "foreground_cwd"].iter().any(|name| {
            live.get(*name).and_then(Value::as_str).filter(|v| !v.is_empty()).is_some_and(|v| crate::disk::resolve(Path::new(v)).starts_with(&root))
        });
        if live.get("tab_id") != pane.get("tab_id") || !inside {
            return Err(HerdrError::Failed(format!("Panel {pane_id} was replaced by another terminal; reopen Watchdog panels")));
        }
        let mut restored = pane.as_object().cloned().unwrap_or_default();
        restored.insert("terminal_id".into(), Value::String(current.to_string()));
        restored.insert("restored_from".into(), Value::String(recorded.to_string()));
        Ok(Value::Object(restored))
    }
}

fn reply(value: Value) -> Result<Value, HerdrError> {
    if let Some(error) = value.get("error") {
        return Err(HerdrError::Failed(match error {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }));
    }
    match value.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err(HerdrError::Failed("'result'".into())),
    }
}

fn os_message(error: &std::io::Error, bin: &OsStr) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => {
            format!("[Errno 2] No such file or directory: '{}'", bin.to_string_lossy())
        }
        _ => error.to_string(),
    }
}

/// Metodos nativos sem equivalente na CLI (p.ex. `layout.export`), pelo socket.
pub fn request(socket: &Path, method: &str, params: Value) -> Result<Value, HerdrError> {
    let fail = |e: std::io::Error| HerdrError::Failed(e.to_string());
    let mut stream = UnixStream::connect(socket).map_err(fail)?;
    stream.set_read_timeout(Some(SOCKET_TIMEOUT)).map_err(fail)?;
    stream.set_write_timeout(Some(SOCKET_TIMEOUT)).map_err(fail)?;
    let id = crate::disk::uuid4();
    let line = json!({"id": id, "method": method, "params": params}).to_string() + "\n";
    stream.write_all(line.as_bytes()).map_err(fail)?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).map_err(|e| match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => HerdrError::Timeout,
        _ => HerdrError::Failed(e.to_string()),
    })?;
    let value: Value = serde_json::from_str(&answer).map_err(|e| HerdrError::Failed(e.to_string()))?;
    reply(value)
}
