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
}

impl Herdr {
    pub fn new(bin: impl Into<OsString>, session: Option<String>) -> Self {
        Herdr { bin: bin.into(), session, timeout: TIMEOUT }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn command<I, S>(&self, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = Command::new(&self.bin);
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
    let id = request_id();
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

fn request_id() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = std::io::Read::read_exact(&mut f, &mut bytes);
    }
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let h: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}
