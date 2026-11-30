//! Motor de identidade do Left Undone, so leitura: pane, terminal, harness e
//! sessao nativa se confirmam entre si (porta de `left_undone/runtime.py`).
//!
//! O Watchdog usa este motor quando encontra uma instalacao do Left Undone
//! (`locate`); sem ela o Python usa o `portable_runtime`, caminho que ainda
//! so existe no Python (`IdentityError::Unsupported`, o binario encaminha).
//! Nada aqui digita em pane: so leituras do Herdr (`agent list|get`,
//! `pane process-info`) e de /proc.
use crate::error::{os_error, runtime, IdentityError};
use crate::pathx;
use crate::{Binding, Context};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use watchdog_base::herdr::{Herdr, HerdrError};

const DAEMON_CLIENT: &str = "Codex runs on its shared background server (daemon), so Herdr cannot tell which \
conversation this pane shows. Start it with codex --no-daemon, or ask it to run marker recovery.";
const DAEMON_ORIGIN: &str = "the Codex background server (daemon) was started from this pane and announces other \
panes' conversations here. Stop or restart that daemon outside Herdr before using this pane.";

/// Primeira raiz com `left_undone/runtime.py` (a ordem e a do Python:
/// `WATCHDOG_LEFT_UNDONE_ROOT`, depois os pais do executavel `left-undone`).
pub fn locate(roots: &[PathBuf]) -> Option<PathBuf> {
    roots.iter().find(|r| r.join("left_undone/runtime.py").is_file()).cloned()
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcInfo {
    pub pid: i64,
    pub started: String,
    pub kind: String,
    pub pane: Option<String>,
    pub account: String,
}

/// Motor com o Herdr da Base ja configurado (o binario vem pronto de fora).
pub struct Engine<'a> {
    pub herdr: &'a Herdr,
    pub context: &'a Context,
    pub proc_root: PathBuf,
}

fn key(name: &str) -> IdentityError {
    IdentityError::Key(name.to_string())
}

fn text(v: &Value) -> Option<&str> {
    v.as_str()
}

/// Como `raw_herdr` do Left Undone: erro de stderr (700 caracteres), JSON, `result`.
fn raw_herdr(herdr: &Herdr, args: &[&str]) -> Result<Value, IdentityError> {
    let out = herdr.exec(args.iter()).map_err(|e| match e {
        HerdrError::Timeout => runtime(e.to_string()),
        HerdrError::Failed(m) => IdentityError::Os(m),
    })?;
    if out.code != Some(0) {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stderr = stderr.trim();
        let message: String = stderr.chars().take(700).collect();
        return Err(runtime(if message.is_empty() { "Herdr command failed".to_string() } else { message }));
    }
    let value: Value = serde_json::from_slice(&out.stdout).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    if let Some(error) = value.get("error") {
        return Err(runtime(match error {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }));
    }
    value.get("result").cloned().ok_or_else(|| key("result"))
}

impl<'a> Engine<'a> {
    pub fn new(herdr: &'a Herdr, context: &'a Context) -> Self {
        Engine { herdr, context, proc_root: PathBuf::from("/proc") }
    }

    fn herdr(&self, args: &[&str]) -> Result<Value, IdentityError> {
        raw_herdr(self.herdr, args)
    }

    fn read_text(&self, pid: &str, file: &str) -> Result<String, ()> {
        std::fs::read(self.proc_root.join(pid).join(file)).map_err(|_| ()).and_then(|b| String::from_utf8(b).map_err(|_| ()))
    }

    fn stat_fields(&self, pid: &str) -> Result<Vec<String>, ()> {
        let stat = self.read_text(pid, "stat")?;
        let rest = stat.split_once(") ").ok_or(())?.1;
        Ok(rest.split_whitespace().map(String::from).collect())
    }

    fn environment(&self, pid: &str) -> Result<BTreeMap<String, String>, ()> {
        let raw = String::from_utf8(std::fs::read(self.proc_root.join(pid).join("environ")).map_err(|_| ())?).map_err(|_| ())?;
        let mut env = BTreeMap::new();
        for item in raw.split('\0') {
            if let Some((k, v)) = item.split_once('=') {
                env.insert(k.to_string(), v.to_string());
            }
        }
        Ok(env)
    }

    fn account(&self, kind: &str, env: &BTreeMap<String, String>) -> String {
        let (variable, default) = if kind == "codex" { ("CODEX_HOME", ".codex") } else { ("CLAUDE_CONFIG_DIR", ".claude") };
        let path = env.get(variable).map(PathBuf::from).unwrap_or_else(|| self.context.home.join(default));
        pathx::resolve(&path).to_string_lossy().into_owned()
    }

    /// `process_info`: so o agente interativo em primeiro plano de um terminal.
    pub fn process_info(&self, pid: &str) -> Result<Option<ProcInfo>, ()> {
        let fields = self.stat_fields(pid)?;
        let env = self.environment(pid)?;
        let kind = self.read_text(pid, "comm")?.trim().to_string();
        if (kind != "codex" && kind != "claude")
            || env.get("LEFT_UNDONE_ANALYZER").map_or(false, |v| !v.is_empty())
            || fields.get(4).map(String::as_str) == Some("0")
            || fields.get(2) != fields.get(5)
        {
            return Ok(None);
        }
        let account = self.account(&kind, &env);
        Ok(Some(ProcInfo {
            pid: pid.parse().map_err(|_| ())?,
            started: fields.get(19).cloned().ok_or(())?,
            kind,
            pane: env.get("HERDR_PANE_ID").cloned(),
            account,
        }))
    }

    fn pids(&self) -> Vec<String> {
        let mut pids: Vec<String> = std::fs::read_dir(&self.proc_root)
            .map(|d| d.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
            .unwrap_or_default();
        pids.retain(|n| n.chars().next().map_or(false, |c| c.is_ascii_digit()));
        pids
    }

    pub fn processes(&self) -> Vec<ProcInfo> {
        self.pids().iter().filter_map(|pid| self.process_info(pid).ok().flatten()).collect()
    }

    /// Panes que um Codex de fora do pane anuncia como seus (o daemon compartilhado).
    pub fn detached_codex_reporters(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for pid in self.pids() {
            let check = || -> Result<Option<(String, i64)>, ()> {
                if self.read_text(&pid, "comm")?.trim() != "codex" {
                    return Ok(None);
                }
                if self.stat_fields(&pid)?.get(4).map(String::as_str) != Some("0") {
                    return Ok(None);
                }
                let env = self.environment(&pid)?;
                let pane = env.get("HERDR_PANE_ID").cloned().unwrap_or_default();
                if env.get("HERDR_ENV").map(String::as_str) != Some("1")
                    || pane.is_empty()
                    || env.get("CODEX_THREAD_ID").map_or(false, |v| !v.is_empty())
                    || env.get("LEFT_UNDONE_ANALYZER").map_or(false, |v| !v.is_empty())
                {
                    return Ok(None);
                }
                Ok(Some((pane, pid.parse().map_err(|_| ())?)))
            };
            if let Ok(Some((pane, pid))) = check() {
                out.entry(pane).or_insert(pid);
            }
        }
        out
    }

    fn codex_daemon_running(&self, account: &str) -> bool {
        self.pids().iter().any(|pid| {
            let check = || -> Result<bool, ()> {
                if self.read_text(pid, "comm")?.trim() != "codex" {
                    return Ok(false);
                }
                if self.stat_fields(pid)?.get(4).map(String::as_str) != Some("0") {
                    return Ok(false);
                }
                let cmdline = std::fs::read(self.proc_root.join(pid).join("cmdline")).map_err(|_| ())?;
                if !cmdline.split(|b| *b == 0).any(|a| a == b"app-server") {
                    return Ok(false);
                }
                let env = self.environment(pid)?;
                let home = env.get("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| self.context.home.join(".codex"));
                Ok(pathx::resolve(&home).to_string_lossy() == account)
            };
            check().unwrap_or(false)
        })
    }

    fn uses_codex_daemon(&self, pid: i64, account: &str) -> bool {
        match std::fs::read(self.proc_root.join(pid.to_string()).join("cmdline")) {
            Ok(cmdline) => !cmdline.split(|b| *b == 0).any(|a| a == b"--no-daemon") && self.codex_daemon_running(account),
            Err(_) => false,
        }
    }

    /// Transcript unico da sessao dentro da conta; ausente ou ambiguo e erro.
    pub fn resolve_history(&self, kind: &str, account: &str, session: &str) -> Result<PathBuf, IdentityError> {
        if session.is_empty() || session.contains('/') || session.contains("..") {
            return Err(runtime("Invalid session ID"));
        }
        if session.contains(|c| matches!(c, '*' | '?' | '[')) {
            return Err(IdentityError::Unsupported("glob characters in a session id"));
        }
        let codex = kind == "codex";
        let root = pathx::resolve(&Path::new(account).join(if codex { "sessions" } else { "projects" }));
        let mut found: Vec<PathBuf> = vec![];
        for path in history_candidates(&root, codex, session) {
            let path = pathx::resolve(&path);
            if !path.starts_with(&root) {
                continue;
            }
            if history_matches(&path, session) && !found.contains(&path) {
                found.push(path);
            }
        }
        if found.len() != 1 {
            return Err(runtime("Session history is missing or ambiguous for this account"));
        }
        Ok(found.remove(0))
    }

    /// Conversas candidatas e, por pane, o motivo de nao haver uma.
    pub fn candidates(&self) -> Result<(Vec<Binding>, Vec<String>), IdentityError> {
        let live = self.herdr(&["agent", "list"])?;
        let live = live.get("agents").and_then(Value::as_array).ok_or_else(|| key("agents"))?.clone();
        let procs = self.processes();
        let reporters = self.detached_codex_reporters();
        let (mut out, mut errors) = (vec![], vec![]);
        for a in &live {
            let agent = a.get("agent").and_then(text).unwrap_or("");
            if agent != "codex" && agent != "claude" {
                continue;
            }
            let pane = a.get("pane_id").and_then(text).ok_or_else(|| key("pane_id"))?;
            let matches: Vec<&ProcInfo> = procs.iter().filter(|p| p.pane.as_deref() == Some(pane) && p.kind == agent).collect();
            if agent == "codex" && reporters.contains_key(pane) {
                errors.push(format!("{pane}: {DAEMON_ORIGIN}"));
                continue;
            }
            let session = a.get("agent_session").filter(|s| s.is_object());
            let sid = session.and_then(|s| s.get("value")).and_then(text).filter(|s| !s.is_empty());
            let id_kind = session.and_then(|s| s.get("kind")).and_then(text);
            let Some(sid) = sid.filter(|_| id_kind == Some("id")) else {
                let daemon = agent == "codex" && matches.len() == 1 && self.uses_codex_daemon(matches[0].pid, &matches[0].account);
                errors.push(format!("{pane}{}", if daemon { format!(": {DAEMON_CLIENT}") } else { ": session not yet identified by Herdr".into() }));
                continue;
            };
            if matches.len() != 1 {
                errors.push(format!("{pane}: ambiguous process or account"));
                continue;
            }
            let p = matches[0];
            let history = match self.resolve_history(agent, &p.account, sid) {
                Ok(h) => h,
                Err(IdentityError::Runtime(m)) => {
                    errors.push(format!("{pane}: {m}"));
                    continue;
                }
                Err(other) => return Err(other),
            };
            let field = |name: &str| a.get(name).and_then(text).map(String::from).ok_or_else(|| key(name));
            out.push(Binding {
                kind: agent.to_string(), session: sid.to_string(), account: p.account.clone(), pane: pane.to_string(),
                terminal: field("terminal_id")?, workspace: field("workspace_id")?,
                history: history.to_string_lossy().into_owned(), pid: p.pid, started: p.started.clone(),
            });
        }
        Ok((out, errors))
    }

    /// `verify`: tudo precisa continuar batendo (agente, terminal, sessao, processo, conta, transcript).
    pub fn verify(&self, binding: &Binding) -> Result<Value, IdentityError> {
        let live = self.herdr(&["agent", "get", &binding.pane])?;
        let live = live.get("agent").cloned().ok_or_else(|| key("agent"))?;
        let session = live.get("agent_session").filter(|s| s.is_object());
        let same = live.get("pane_id").and_then(text) == Some(&binding.pane)
            && live.get("terminal_id").and_then(text) == Some(&binding.terminal)
            && live.get("agent").and_then(text) == Some(&binding.kind)
            && session.and_then(|s| s.get("kind")).and_then(text) == Some("id")
            && session.and_then(|s| s.get("value")).and_then(text) == Some(&binding.session);
        if !same {
            return Err(runtime("Link changed or session unknown. Reopen and select the conversation."));
        }
        let info = self.herdr(&["pane", "process-info", "--pane", &binding.pane])?;
        let foreground = info
            .get("process_info").ok_or_else(|| key("process_info"))?
            .get("foreground_processes").and_then(Value::as_array).ok_or_else(|| key("foreground_processes"))?;
        if !foreground.iter().any(|p| p.get("pid").and_then(Value::as_i64) == Some(binding.pid)) {
            return Err(runtime("The verified process no longer occupies the pane"));
        }
        if binding.kind == "codex" && self.detached_codex_reporters().contains_key(&binding.pane) {
            return Err(runtime(
                "A Codex background server started from this pane can announce other conversations here. Nothing was sent.",
            ));
        }
        let pid = binding.pid.to_string();
        let current = self.process_info(&pid).map_err(|_| {
            os_error(&std::io::Error::from(std::io::ErrorKind::NotFound), &self.proc_root.join(&pid).join("stat").to_string_lossy())
        })?;
        match current {
            Some(p) if p.started == binding.started && p.kind == binding.kind
                && p.pane.as_deref() == Some(&binding.pane) && p.account == binding.account => {}
            _ => return Err(runtime("Process or account changed. Reopen the panel.")),
        }
        if self.resolve_history(&binding.kind, &binding.account, &binding.session)? != Path::new(&binding.history) {
            return Err(runtime("Session history changed"));
        }
        Ok(live)
    }
}

fn history_candidates(root: &Path, codex: bool, session: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    if codex {
        // `**/rollout-*<sessao>.jsonl`: qualquer profundidade, sem seguir links de pastas.
        let suffix = format!("{session}.jsonl");
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path();
                if name.len() >= "rollout-".len() + suffix.len() && name.starts_with("rollout-") && name.ends_with(&suffix) {
                    out.push(path.clone());
                }
                if std::fs::symlink_metadata(&path).map_or(false, |m| m.is_dir()) {
                    stack.push(path);
                }
            }
        }
    } else if let Ok(entries) = std::fs::read_dir(root) {
        // `*/<sessao>.jsonl`
        for entry in entries.flatten() {
            let path = entry.path().join(format!("{session}.jsonl"));
            if path.exists() {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Primeiras 50 linhas: alguma carrega o id da sessao? Linha que nao e JSON
/// descarta o arquivo todo (como no Python).
fn history_matches(path: &Path, session: &str) -> bool {
    use std::io::BufRead;
    let Ok(file) = std::fs::File::open(path) else { return false };
    let mut reader = std::io::BufReader::new(file);
    for _ in 0..50 {
        let mut line = Vec::new();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return false,
            Ok(_) => {}
        }
        let Ok(Value::Object(row)) = serde_json::from_slice::<Value>(&line) else { return false };
        let sid = if row.get("type").and_then(text) == Some("session_meta") {
            row.get("payload").and_then(|p| p.get("id")).and_then(text)
        } else {
            row.get("sessionId").and_then(text)
        };
        if sid == Some(session) {
            return true;
        }
    }
    false
}
