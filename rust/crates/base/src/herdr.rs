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

    /// Herdr ja nao tem o pane (o Vini o fechou a mao). Mesmas palavras que `pane_link` e `pane_delivery` no Python.
    pub fn pane_gone(&self) -> bool {
        match self {
            HerdrError::Timeout => false,
            HerdrError::Failed(message) => {
                let low = message.to_lowercase();
                ["unknown pane", "not found", "no such", "not exist"].iter().any(|k| low.contains(k))
            }
        }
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
    fn exec<I, S>(&self, args: I) -> Result<Output, HerdrError>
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
    fn output<I, S>(&self, args: I) -> Result<String, HerdrError>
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
    fn call<I, S>(&self, args: I) -> Result<Value, HerdrError>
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
        let live = self.live_pane(pane_id)?;
        if live.get("terminal_id").and_then(Value::as_str) != Some(terminal_id) {
            return Err(HerdrError::Failed("Pane terminal changed; refusing to rearrange it".into()));
        }
        Ok(live)
    }

    fn live_pane(&self, pane_id: &str) -> Result<Value, HerdrError> {
        let result = self.pane_get(pane_id)?;
        result.get("pane").cloned().ok_or_else(|| HerdrError::Failed("'pane'".into()))
    }

    /// `panel`: o registro de painel do Watchdog, atualizado quando o Herdr o restaurou depois de um
    /// reinicio (mesmo pane e aba, ainda dentro da pasta do projeto); qualquer outra coisa foi substituida.
    pub fn panel(&self, pane: &Value, repo: &Path) -> Result<Value, HerdrError> {
        let key = |name: &str| HerdrError::Failed(format!("'{name}'"));
        let pane_id = pane.get("pane_id").and_then(Value::as_str).ok_or_else(|| key("pane_id"))?;
        let recorded = pane.get("terminal_id").and_then(Value::as_str).ok_or_else(|| key("terminal_id"))?;
        let live = self.live_pane(pane_id)?;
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

/// Falha de uma leitura "crua" do motor de identidade (como `raw_herdr` do Left Undone): a mensagem
/// vem so do stderr (700 caracteres), sem reaproveitar o stdout.
#[derive(Debug, Clone, PartialEq)]
pub enum RawError {
    Timeout,
    /// O Herdr nao pode ser executado.
    Spawn(String),
    /// Saiu com erro: stderr aparado e limitado a 700 caracteres (vazio vira "Herdr command failed").
    Exit(String),
    Json(String),
    /// A resposta traz `error`.
    Reported(String),
    /// A resposta nao traz `result`.
    NoResult,
}

/// Onde `pane move` coloca o pane.
#[derive(Debug, Clone, Copy)]
pub enum Placement<'a> {
    /// Uma aba nova, com rotulo.
    NewTab { workspace: &'a str, label: &'a str },
    /// Dividindo `target_pane`, na aba `tab`.
    Split { tab: &'a str, target_pane: &'a str, direction: &'a str, ratio: f64 },
}

/// As operacoes do Herdr, com nome (spec #66, "Herdr com operacoes com nome"; DRAWERS.md, Base). Nenhuma
/// lista de argumentos da CLI existe fora desta gaveta; uma mutacao com resultado incerto nunca se repete.
impl Herdr {
    /// Focus an editor or panel through Herdr's native method (no CLI equivalent).
    pub fn pane_focus(&self, socket: &Path, pane: &str) -> Result<Value, HerdrError> {
        request(socket, "pane.focus", json!({"pane_id": pane}))
    }

    /// `agent get`: o resultado traz `agent`.
    pub fn agent_get(&self, pane: &str) -> Result<Value, HerdrError> {
        self.call(["agent", "get", pane])
    }

    /// `agent list`: o resultado traz `agents`.
    pub fn agent_list(&self) -> Result<Value, HerdrError> {
        self.call(["agent", "list"])
    }

    /// A tela visivel do pane, com ANSI (o compositor do agente).
    pub fn screen_ansi(&self, pane: &str) -> Result<String, HerdrError> {
        self.output(["agent", "read", pane, "--source", "visible", "--format", "ansi"])
    }

    /// A tela visivel do pane, em texto.
    pub fn screen_text(&self, pane: &str) -> Result<String, HerdrError> {
        self.output(["pane", "read", pane, "--source", "visible", "--format", "text"])
    }

    /// `pane get`: o resultado traz `pane`.
    pub fn pane_get(&self, pane: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "get", pane])
    }

    /// Workspace metadata, including its associated worktree.
    pub fn workspace_list(&self) -> Result<Value, HerdrError> {
        self.call(["workspace", "list"])
    }

    /// `pane list` de um workspace: o resultado traz `panes`.
    pub fn pane_list(&self, workspace: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "list", "--workspace", workspace])
    }

    /// `pane process-info`: o resultado traz `process_info`.
    pub fn process_info(&self, pane: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "process-info", "--pane", pane])
    }

    /// Cola o texto no pane (mutacao).
    pub fn paste(&self, pane: &str, text: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "send-text", pane, text])
    }

    /// Pressiona uma tecla no pane (mutacao).
    pub fn press(&self, pane: &str, key: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "send-keys", pane, key])
    }

    /// Divide o pane para baixo, sem foco (mutacao): o resultado traz `pane`.
    pub fn pane_split_down(&self, anchor: &str, cwd: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "split", anchor, "--direction", "down", "--cwd", cwd, "--no-focus"])
    }

    /// Cria uma aba, sem foco (mutacao): o resultado traz `root_pane`.
    pub fn tab_create(&self, workspace: &str, cwd: &str, label: &str) -> Result<Value, HerdrError> {
        self.call(["tab", "create", "--workspace", workspace, "--cwd", cwd, "--label", label, "--no-focus"])
    }

    /// Da foco a uma aba (mutacao).
    pub fn tab_focus(&self, tab: &str) -> Result<Value, HerdrError> {
        self.call(["tab", "focus", tab])
    }

    /// Renomeia o pane (mutacao).
    pub fn pane_rename(&self, pane: &str, name: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "rename", pane, name])
    }

    /// Roda um comando de shell no pane (mutacao).
    pub fn pane_run(&self, pane: &str, command: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "run", pane, command])
    }

    /// Move o pane, sem foco (mutacao): o resultado traz `move_result`.
    pub fn pane_move(&self, pane: &str, placement: Placement<'_>) -> Result<Value, HerdrError> {
        let mut args: Vec<String> = vec!["pane".into(), "move".into(), pane.into()];
        match placement {
            Placement::NewTab { workspace, label } => args.extend(["--new-tab".into(), "--workspace".into(), workspace.into(), "--label".into(), label.into()]),
            Placement::Split { tab, target_pane, direction, ratio } => args.extend([
                "--tab".into(), tab.into(), "--target-pane".into(), target_pane.into(),
                "--split".into(), direction.into(), "--ratio".into(), py_float(ratio),
            ]),
        }
        args.push("--no-focus".into());
        self.call(args)
    }

    /// Troca dois panes de lugar (mutacao).
    pub fn pane_swap(&self, source: &str, target: &str) -> Result<Value, HerdrError> {
        self.call(["pane", "swap", "--source-pane", source, "--target-pane", target])
    }

    /// Inicia o agente num pane (mutacao). `argv` e o comando do agente, depois de `--`.
    pub fn agent_start(&self, name: &str, kind: &str, pane: &str, timeout_ms: u32, argv: &[String]) -> Result<Value, HerdrError> {
        let mut args: Vec<String> = ["agent", "start", name, "--kind", kind, "--pane", pane, "--timeout"].iter().map(|s| s.to_string()).collect();
        args.push(timeout_ms.to_string());
        args.push("--".into());
        args.extend(argv.iter().cloned());
        self.call(args)
    }

    /// Anuncia a sessao comprovada de um agente Codex (mutacao). `clear`: a sessao substitui outra.
    pub fn report_agent_session(&self, pane: &str, session: &str, seq: &str, clear: bool) -> Result<Value, HerdrError> {
        let mut args: Vec<String> = ["pane", "report-agent-session", pane, "--source", "herdr:codex", "--agent", "codex", "--seq", seq, "--agent-session-id", session]
            .iter().map(|s| s.to_string()).collect();
        if clear {
            args.extend(["--session-start-source".into(), "clear".into()]);
        }
        self.call(args)
    }

    /// Abre o seletor do Watchdog ao lado de `target` (mutacao). `pane` e `session` vazios nao entram.
    pub fn open_picker(&self, target: &str, repo: &str, pane: Option<&str>, session: Option<&str>, layout: Option<i64>) -> Result<Value, HerdrError> {
        let mut args: Vec<String> = [
            "plugin", "pane", "open", "--plugin", "watchdog", "--entrypoint", "picker", "--placement", "split", "--target-pane", target,
            "--direction", "right", "--cwd", repo, "--focus", "--env",
        ].iter().map(|s| s.to_string()).collect();
        args.push(format!("WATCHDOG_REPO={repo}"));
        if let Some(p) = pane.filter(|p| !p.is_empty()) {
            args.extend(["--env".into(), format!("WATCHDOG_PANE={p}")]);
        }
        if let Some(s) = session.filter(|s| !s.is_empty()) {
            args.extend(["--env".into(), format!("WATCHDOG_SESSION={s}")]);
        }
        if let Some(n) = layout {
            args.extend(["--env".into(), format!("WATCHDOG_LAYOUT={n}")]);
        }
        self.call(args)
    }

    /// `agent get` na leitura crua do motor de identidade.
    pub fn agent_get_raw(&self, pane: &str) -> Result<Value, RawError> {
        self.raw(["agent", "get", pane])
    }

    /// `agent list` na leitura crua do motor de identidade.
    pub fn agent_list_raw(&self) -> Result<Value, RawError> {
        self.raw(["agent", "list"])
    }

    /// `pane process-info` na leitura crua do motor de identidade.
    pub fn process_info_raw(&self, pane: &str) -> Result<Value, RawError> {
        self.raw(["pane", "process-info", "--pane", pane])
    }

    /// Como `raw_herdr` do Left Undone: erro de stderr (700 caracteres), JSON, `result`.
    fn raw<const N: usize>(&self, args: [&str; N]) -> Result<Value, RawError> {
        let out = self.exec(args).map_err(|e| match e {
            HerdrError::Timeout => RawError::Timeout,
            HerdrError::Failed(message) => RawError::Spawn(message),
        })?;
        if out.code != Some(0) {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let message: String = stderr.trim().chars().take(700).collect();
            return Err(RawError::Exit(if message.is_empty() { "Herdr command failed".to_string() } else { message }));
        }
        let value: Value = serde_json::from_slice(&out.stdout).map_err(|e| RawError::Json(e.to_string()))?;
        if let Some(error) = value.get("error") {
            return Err(RawError::Reported(match error {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            }));
        }
        value.get("result").cloned().ok_or(RawError::NoResult)
    }
}

/// `str(float)` do Python para as razoes usadas (0.64, 0.25, 0.3333333333333333...): a forma mais curta que volta ao mesmo numero.
fn py_float(value: f64) -> String {
    format!("{value:?}")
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

impl Herdr {
    /// Human actions from Progress; callers validate state before closing.
    pub fn agent_focus(&self, pane: &str) -> Result<Value, HerdrError> { self.call(["agent", "focus", pane]) }
    pub fn pane_close(&self, pane: &str) -> Result<Value, HerdrError> { self.call(["pane", "close", pane]) }
}

#[cfg(test)]
mod pane_gone_tests {
    use super::HerdrError;

    #[test]
    fn a_closed_pane_is_gone_but_a_timeout_or_other_failure_is_not() {
        // Vini, 2026-12-02: the real Herdr answer for a pane closed by hand.
        let real = r#"{"error":{"code":"pane_not_found","message":"pane wG:p7 not found"},"id":"cli:pane:get"}"#;
        assert!(HerdrError::Failed(real.into()).pane_gone());
        assert!(HerdrError::Failed("unknown pane 'w1:p2'".into()).pane_gone());
        assert!(!HerdrError::Timeout.pane_gone());
        assert!(!HerdrError::Failed("permission denied".into()).pane_gone());
    }
}
