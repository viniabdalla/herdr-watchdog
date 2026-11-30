//! O Religar com prova por marcador (porta de `watchdog_app/relink.py`): o pedido e persistido aqui,
//! o texto do comando (`$religar <ref>`) e devolvido a quem vai envia-lo, e so o marcador de volta
//! (`LU-<ref>` num comentario recente da sessao real) confirma. O pane herdado por um comando
//! nunca e prova.
//!
//! Nunca faz: digitar em pane (quem envia o comando e o Despacho, pela Entrega; aqui so ha leituras
//! do Herdr e a unica mutacao e `pane report-agent-session`, que anuncia a sessao ja provada, nao
//! digita); confirmar sem o marcador; tratar o pane herdado como prova; gravar no estado do Left Undone.
//!
//! Os registros em `<estado>/relink/` e o vinculo sao os mesmos do Python, campo a campo: um Religar
//! aberto por um lado pode ser confirmado pelo outro.
use crate::engine::Engine;
use crate::repository::project_root;
use crate::store::{atomic, key_error, read_json, Res, Store};
use crate::Binding;
use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use watchdog_base::disk::{lock_exclusive, os_error_message, py_path_str, resolve, uuid4_hex};
use watchdog_base::herdr::Herdr;
use watchdog_base::sha256::sha256_hex;

pub const TERMINAL: [&str; 3] = ["confirmed", "failed", "cancelled"];

pub type Op = Map<String, Value>;

/// A sessao do lider a partir da qual o Religar nasce (`Session` do Python, so o que `begin` le).
pub struct Origin {
    pub binding: Binding,
    pub file: PathBuf,
    pub repo: PathBuf,
}

/// O que o Religar precisa do mundo, ja interpretado por quem chama (esta gaveta nao le o ambiente).
pub struct Relink<'a> {
    pub state_root: PathBuf,
    pub engine: &'a Engine<'a>,
    /// `CODEX_THREAD_ID` do contexto real do Codex que roda `watchdog religar`.
    pub codex_thread_id: Option<String>,
    /// `HERDR_BIN_PATH`, `HERDR_SOCKET_PATH` e `HERDR_SESSION` do processo, na ordem em que o Python os guarda.
    pub sources: Vec<(String, String)>,
}

/// O pedido persistido e o texto exato que o Despacho deve enviar.
#[derive(Debug, PartialEq)]
pub struct Started {
    pub reference: String,
    pub text: String,
}

/// O texto exato que o Despacho envia ao pane do alvo.
pub fn command_text(reference: &str) -> String {
    format!("$religar {reference}")
}

fn is_reference(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_session_id(value: &str) -> bool {
    let groups: Vec<&str> = value.split('-').collect();
    let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    groups.len() == 5 && hex(groups[0], 8) && hex(groups[1], 4) && hex(groups[2], 4) && hex(groups[3], 4) && hex(groups[4], 12)
}

pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn number(value: f64) -> Value {
    serde_json::Number::from_f64(value).map(Value::Number).unwrap_or(Value::Null)
}

fn str_of<'a>(map: &'a Map<String, Value>, name: &str) -> Res<&'a str> {
    match map.get(name) {
        Some(Value::String(s)) => Ok(s),
        Some(_) => Err(format!("o campo '{name}' do Religar não é texto")),
        None => key_error(name),
    }
}

fn state_of(op: &Op) -> &str {
    op.get("state").and_then(Value::as_str).unwrap_or("")
}

/// `(?<![A-Za-z0-9-])marker(?![A-Za-z0-9-])`.
fn has_marker(text: &str, marker: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '-';
    text.match_indices(marker).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(word) && !text[i + marker.len()..].chars().next().is_some_and(word)
    })
}

/// `re.sub(r'\r?\n[ \t]*', '', text)`: o pane quebra linhas e recua; o marcador pode ser partido ao meio.
fn join_wrapped(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let newline_at = if chars[i] == '\n' {
            Some(i)
        } else if chars[i] == '\r' && chars.get(i + 1) == Some(&'\n') {
            Some(i + 1)
        } else {
            None
        };
        match newline_at {
            Some(at) => {
                i = at + 1;
                while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
                    i += 1;
                }
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

/// `datetime.fromisoformat(text.replace('Z', '+00:00')).timestamp()` para o formato estendido.
fn iso_epoch(text: &str) -> Option<f64> {
    let text = text.replace('Z', "+00:00");
    let (date, rest) = text.split_once(['T', ' '])?;
    let mut d = date.split('-');
    let (year, month, day): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    if d.next().is_some() || date.len() != 10 {
        return None;
    }
    let (clock, offset) = match rest.rfind(['+', '-']) {
        Some(at) => (&rest[..at], Some(&rest[at..])),
        None => (rest, None),
    };
    let (hms, fraction) = match clock.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (clock, None),
    };
    let mut t = hms.split(':');
    let (hour, minute, second): (i64, i64, i64) = (t.next()?.parse().ok()?, t.next()?.parse().ok()?, t.next().unwrap_or("0").parse().ok()?);
    if t.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let fraction = match fraction {
        Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => format!("0.{f}").parse::<f64>().ok()?,
        Some(_) => return None,
        None => 0.0,
    };
    let seconds = match offset {
        Some(o) => {
            let sign = if o.starts_with('-') { -1 } else { 1 };
            let (oh, om) = o[1..].split_once(':').map(|(a, b)| (a, b)).unwrap_or((&o[1..], "0"));
            let shift = oh.parse::<i64>().ok()? * 3600 + om.parse::<i64>().ok()? * 60;
            days_from_civil(year, month, day) * 86400 + hour * 3600 + minute * 60 + second - sign * shift
        }
        None => {
            // Sem fuso: hora local, como o `datetime` ingenuo do Python.
            watchdog_base::clock::local_epoch(year, month, day, hour, minute, second)
        }
    };
    Some(seconds as f64 + fraction)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

impl<'a> Relink<'a> {
    fn root(&self) -> PathBuf {
        self.state_root.join("relink")
    }

    pub fn path(&self, reference: &str) -> Res<PathBuf> {
        if !is_reference(reference) {
            return Err("Referência de Religar inválida".into());
        }
        Ok(self.root().join(format!("{reference}.json")))
    }

    pub fn read(&self, reference: &str) -> Res<Op> {
        match read_json(&self.path(reference)?)? {
            Value::Object(op) => Ok(op),
            _ => Err("registro de Religar inválido".into()),
        }
    }

    fn index(&self, file: &Path) -> PathBuf {
        self.root().join(format!("origin-{}.json", sha256_hex(py_path_str(&resolve(file)).as_bytes())))
    }

    pub fn pending_for(&self, binding_file: &Path) -> Res<Option<String>> {
        let path = self.index(binding_file);
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            _ => {}
        }
        match read_json(&path)? {
            Value::Object(map) => Ok(Some(str_of(&map, "ref")?.to_string())),
            _ => key_error("ref"),
        }
    }

    fn lock(&self, file: &Path) -> Res<Store> {
        // Chave separada: `Store.transfer` e dono das travas reais do vinculo.
        let store = Store::new(&self.state_root);
        let _ = file;
        Ok(store)
    }

    fn hold(&self, file: &Path) -> Res<watchdog_base::disk::FileLock> {
        let key = format!("relink-{}", sha256_hex(py_path_str(&resolve(file)).as_bytes()));
        let _ = self.lock(file)?;
        watchdog_base::disk::mkdir_private(&self.state_root).map_err(|e| os_error_message(&e, Some(&self.state_root)))?;
        let path = self.state_root.join(format!("{key}.lock"));
        lock_exclusive(&path).map_err(|e| os_error_message(&e, Some(&path)))
    }

    /// `_save`: grava o registro (so o que mudou) e atualiza `op` com o que ficou em disco.
    fn save(&self, op: &mut Op, state: Option<&str>, notice: Option<&str>) -> Res<()> {
        let mut value = op.clone();
        if let Some(state) = state {
            value.insert("state".into(), json!(state));
        }
        if let Some(notice) = notice {
            value.insert("notice".into(), json!(notice));
        }
        value.insert("updated".into(), number(now()));
        atomic(&self.path(str_of(&value, "ref")?)?, &Value::Object(value.clone()))?;
        for (k, v) in value {
            op.insert(k, v);
        }
        Ok(())
    }

    /// `_TargetHerdr`: o servidor que o painel capturou, nao o herdado pelo processo.
    fn api(&self, op: &Op) -> Res<Herdr> {
        let sources = op.get("sources").and_then(Value::as_object).ok_or_else(|| "'sources'".to_string())?;
        let bin = sources.get("HERDR_BIN_PATH").and_then(Value::as_str).unwrap_or("herdr");
        let environment: Vec<(OsString, OsString)> = sources
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|v| (OsString::from(k), OsString::from(v))))
            .collect();
        Ok(Herdr::new(bin, None).with_environment(environment))
    }

    /// Abre o pedido e devolve a referencia e o texto que o Despacho vai enviar.
    pub fn begin(&self, session: &Origin, candidate: &Binding) -> Res<Started> {
        if candidate.kind != "codex" {
            return Err("Religar pela skill exige um alvo Codex".into());
        }
        let file = resolve(&session.file);
        let _held = self.hold(&file)?;
        if let Some(previous) = self.pending_for(&file)? {
            let mut op = self.read(&previous)?;
            if state_of(&op) == "transferring" {
                return Err("Transferência interrompida; retome a tentativa existente".into());
            }
            if !TERMINAL.contains(&state_of(&op)) {
                self.save(&mut op, Some("cancelled"), Some("Tentativa substituída"))?;
            }
        }
        let source = read_json(&file)?;
        let changed = source.get("binding") != Some(&session.binding.to_json())
            || matches!(source.get("ownership").and_then(Value::as_str), Some("released") | Some("transferring"));
        if changed {
            return Err("A origem mudou; reabra o Tasks".into());
        }
        let reference = uuid4_hex();
        let mut sources = Map::new();
        for (k, v) in &self.sources {
            sources.insert(k.clone(), json!(v));
        }
        let mut op = Map::new();
        op.insert("ref".into(), json!(reference));
        op.insert("state".into(), json!("pending"));
        op.insert("pane".into(), json!(candidate.pane));
        op.insert("notice".into(), json!("Aguardando a skill no pane escolhido"));
        op.insert("binding_file".into(), json!(py_path_str(&file)));
        op.insert("repo".into(), json!(py_path_str(&resolve(&session.repo))));
        op.insert("origin".into(), session.binding.to_json());
        op.insert("candidate".into(), candidate.to_json());
        op.insert("created".into(), number(now()));
        op.insert("successor".into(), Value::Null);
        op.insert("sources".into(), Value::Object(sources));
        self.target(&op, candidate, false)?;
        self.save(&mut op, None, None)?;
        atomic(&self.index(&file), &json!({"ref": reference}))?;
        Ok(Started { text: command_text(&reference), reference })
    }

    pub fn guard(&self, binding_file: &Path) -> Res<()> {
        if let Some(reference) = self.pending_for(binding_file)? {
            if !TERMINAL.contains(&state_of(&self.read(&reference)?)) {
                return Err("Religar em andamento; aguarde a prova ou cancele a tentativa".into());
            }
        }
        Ok(())
    }

    pub fn cancel(&self, reference: &str) -> Res<Op> {
        let op = self.read(reference)?;
        let _held = self.hold(Path::new(str_of(&op, "binding_file")?))?;
        let mut op = self.read(reference)?;
        if state_of(&op) == "transferring" {
            return Err("Transferência em curso; retome para concluir com segurança".into());
        }
        if !TERMINAL.contains(&state_of(&op)) {
            self.save(&mut op, Some("cancelled"), Some("Religar cancelado"))?;
        }
        Ok(op)
    }

    /// O alvo real, por /proc: nunca a ascendencia de quem chamou o comando.
    fn process_proof(&self, candidate: &Binding, repo: &Path) -> Res<()> {
        let pid = candidate.pid.to_string();
        let dir = self.engine.proc_root.join(&pid);
        let read = |name: &str| std::fs::read(dir.join(name));
        let gone = |e: std::io::Error| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("Não foi possível conferir o processo do alvo: process no longer exists (pid={pid})")
            } else {
                format!("Não foi possível conferir o processo do alvo: {e} (pid={pid})")
            }
        };
        let comm = String::from_utf8_lossy(&read("comm").map_err(gone)?).trim_end_matches('\n').to_string();
        let environ = read("environ").map_err(gone)?;
        let cmdline = read("cmdline").map_err(gone)?;
        let argv: Vec<String> = cmdline.split(|b| *b == 0).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
        let mut env = std::collections::BTreeMap::new();
        for item in String::from_utf8_lossy(&environ).split('\0') {
            if let Some((k, v)) = item.split_once('=') {
                env.insert(k.to_string(), v.to_string());
            }
        }
        let name = Path::new(&comm).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name != "codex" || argv.iter().any(|a| a == "app-server") {
            return Err("O alvo não é o Codex interativo".into());
        }
        let home = self.engine.context.home.join(".codex");
        let account = resolve(&env.get("CODEX_HOME").map(PathBuf::from).unwrap_or(home));
        if account != resolve(Path::new(&candidate.account)) || env.get("HERDR_PANE_ID").map(String::as_str) != Some(candidate.pane.as_str()) {
            return Err("Processo, pane ou conta do alvo mudou".into());
        }
        let replaced = || "O processo do alvo foi substituído".to_string();
        let current = self.engine.process_info(&pid).map_err(|_| replaced())?.ok_or_else(replaced)?;
        let same = current.pid == candidate.pid
            && current.started == candidate.started
            && current.kind == candidate.kind
            && current.pane.as_deref() == Some(candidate.pane.as_str())
            && current.account == candidate.account;
        if !same {
            return Err(replaced());
        }
        let cwd = std::fs::read_link(dir.join("cwd")).map_err(gone)?;
        let context = self.engine.context;
        let (a, b) = (project_root(&cwd, context).map_err(|e| e.to_string())?, project_root(repo, context).map_err(|e| e.to_string())?);
        if a != b {
            return Err("O processo do alvo está em outro projeto".into());
        }
        Ok(())
    }

    fn history_proof(&self, path: &Path, session: &str, repo: &Path, marker: &str, created: f64) -> Res<()> {
        use std::io::{BufRead, Read, Seek, SeekFrom};
        let fail = |e: std::io::Error| os_error_message(&e, Some(path));
        let mut stream = std::fs::File::open(path).map_err(fail)?;
        let mut first = Vec::new();
        {
            let mut limited = std::io::BufReader::new((&mut stream).take(1024 * 1024));
            limited.read_until(b'\n', &mut first).map_err(fail)?;
        }
        let size = stream.seek(SeekFrom::End(0)).map_err(fail)?;
        let offset = size.saturating_sub(4 * 1024 * 1024);
        stream.seek(SeekFrom::Start(offset)).map_err(fail)?;
        let mut tail = Vec::new();
        stream.read_to_end(&mut tail).map_err(fail)?;
        if offset > 0 {
            // Descarta a linha cortada ao meio no inicio da cauda.
            let cut = tail.iter().position(|b| *b == b'\n').map_or(tail.len(), |i| i + 1);
            tail.drain(..cut);
        }
        let mut lines: Vec<Vec<u8>> = vec![first.clone()];
        // `bytes.splitlines()`: \n, \r e \r\n.
        let mut start = 0;
        let mut i = 0;
        while i < tail.len() {
            if tail[i] == b'\n' || tail[i] == b'\r' {
                lines.push(tail[start..i].to_vec());
                if tail[i] == b'\r' && tail.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            i += 1;
        }
        if start < tail.len() {
            lines.push(tail[start..].to_vec());
        }
        let (mut metadata, mut fresh) = (false, false);
        let moment = now();
        let context = self.engine.context;
        let wanted = project_root(repo, context).map_err(|e| e.to_string())?;
        for line in &lines {
            let Ok(Value::Object(row)) = serde_json::from_slice::<Value>(line) else { continue };
            let payload = match row.get("payload") {
                None => Map::new(),
                Some(Value::Object(p)) => p.clone(),
                Some(_) => continue,
            };
            if row.get("type").and_then(Value::as_str) == Some("session_meta") {
                let cwd = payload.get("cwd").filter(|v| crate::store::truthy(Some(v))).and_then(Value::as_str);
                if payload.get("id").and_then(Value::as_str) == Some(session) {
                    if let Some(cwd) = cwd {
                        metadata |= project_root(Path::new(cwd), context).map_err(|e| e.to_string())? == wanted;
                    }
                }
            }
            let phase = payload.get("phase").or_else(|| payload.get("channel"));
            if row.get("type").and_then(Value::as_str) != Some("response_item")
                || payload.get("type").and_then(Value::as_str) != Some("message")
                || payload.get("role").and_then(Value::as_str) != Some("assistant")
                || phase.and_then(Value::as_str) != Some("commentary")
            {
                continue;
            }
            let Some(stamp) = row.get("timestamp").and_then(Value::as_str).and_then(iso_epoch) else { continue };
            if !(created.max(moment - 300.0) <= stamp && stamp <= moment + 1.0) {
                continue;
            }
            if let Some(Value::Array(parts)) = payload.get("content") {
                for part in parts {
                    if part.get("type").and_then(Value::as_str) == Some("output_text")
                        && has_marker(part.get("text").and_then(Value::as_str).unwrap_or(""), marker)
                    {
                        fresh = true;
                    }
                }
            }
        }
        if !metadata {
            return Err("Histórico não comprova a sessão e o projeto do alvo".into());
        }
        if !fresh {
            return Err("Marcador ausente em comentário recente da sessão real".into());
        }
        Ok(())
    }

    /// O destino ainda e o mesmo agente, no mesmo pane e terminal, em primeiro plano; com `marker`,
    /// o marcador esta visivel so nele.
    fn target(&self, op: &Op, new: &Binding, marker: bool) -> Res<Value> {
        let api = self.api(op)?;
        let herdr = |e: watchdog_base::herdr::HerdrError| e.to_string();
        self.process_proof(new, Path::new(str_of(op, "repo")?))?;
        api.checked(&new.pane, &new.terminal).map_err(herdr)?;
        let live = api.call(["agent", "get", new.pane.as_str()]).map_err(herdr)?;
        let live = live.get("agent").cloned().ok_or_else(|| "'agent'".to_string())?;
        let field = |name: &str| live.get(name).and_then(Value::as_str);
        if (field("pane_id"), field("terminal_id"), field("workspace_id"), field("agent"))
            != (Some(new.pane.as_str()), Some(new.terminal.as_str()), Some(new.workspace.as_str()), Some("codex"))
        {
            return Err("A identidade do alvo Herdr mudou".into());
        }
        let info = api.call(["pane", "process-info", "--pane", new.pane.as_str()]).map_err(herdr)?;
        let foreground = info
            .get("process_info").and_then(|p| p.get("foreground_processes")).and_then(Value::as_array)
            .ok_or_else(|| "'process_info'".to_string())?;
        if !foreground.iter().any(|p| p.get("pid").and_then(Value::as_i64) == Some(new.pid)) {
            return Err("Codex escolhido não está em primeiro plano".into());
        }
        if !marker {
            return Ok(live);
        }
        let reference = str_of(op, "ref")?;
        let wanted = format!("LU-{reference}");
        let visible = api.output(["pane", "read", new.pane.as_str(), "--source", "visible", "--format", "text"]).map_err(herdr)?;
        if !has_marker(&join_wrapped(&visible), &wanted) {
            return Err("O marcador não está visível no pane escolhido".into());
        }
        let agents = api.call(["agent", "list"]).map_err(herdr)?;
        for other in agents.get("agents").and_then(Value::as_array).ok_or_else(|| "'agents'".to_string())? {
            let pane = other.get("pane_id").and_then(Value::as_str);
            if other.get("agent").and_then(Value::as_str) != Some("codex") || pane == Some(new.pane.as_str()) {
                continue;
            }
            let Some(pane) = pane else { return key_error("pane_id") };
            let text = api.output(["pane", "read", pane, "--source", "visible", "--format", "text"]).map_err(herdr)?;
            if has_marker(&join_wrapped(&text), &wanted) {
                return Err("Marcador ambíguo: visível em mais de um pane Codex".into());
            }
        }
        Ok(live)
    }

    /// Confirma o Religar quando o marcador volta; repetir o comando de um confirmado nao faz nada.
    pub fn complete(&self, reference: &str) -> Res<Op> {
        let op = self.read(reference)?;
        let binding_file = PathBuf::from(str_of(&op, "binding_file")?);
        let _held = self.hold(&binding_file)?;
        let mut op = self.read(reference)?;
        if state_of(&op) == "confirmed" {
            return Ok(op);
        }
        let binding_file = PathBuf::from(str_of(&op, "binding_file")?);
        if matches!(state_of(&op), "cancelled" | "failed") || self.pending_for(&binding_file)?.as_deref() != Some(reference) {
            return Err("Tentativa de Religar encerrada ou substituída".into());
        }
        match self.prove_and_transfer(&mut op, reference, &binding_file) {
            Ok(()) => Ok(op),
            Err(error) => {
                // So uma transferencia que abriu mao ou renovou o dono precisa de retomada;
                // um destino recusado deixa a origem intacta e livre para tentar de novo.
                let mut recoverable = state_of(&op) == "transferring";
                if recoverable {
                    if let Ok(source) = read_json(&binding_file) {
                        recoverable = source.get("outgoing_transfer_operation").and_then(Value::as_str) == Some(reference)
                            || source.get("last_refresh_operation").and_then(Value::as_str) == Some(reference);
                    }
                }
                self.save(&mut op, if recoverable { None } else { Some("failed") }, Some(&error))?;
                Err(error)
            }
        }
    }

    fn prove_and_transfer(&self, op: &mut Op, reference: &str, binding_file: &Path) -> Res<()> {
        let candidate = Binding::from_json(op.get("candidate").ok_or_else(|| "'candidate'".to_string())?)?;
        let session = self.codex_thread_id.clone().unwrap_or_default();
        if !is_session_id(&session) {
            return Err("Execute watchdog religar no contexto real do Codex (CODEX_THREAD_ID)".into());
        }
        let transferring = state_of(op) == "transferring";
        let new = if transferring {
            let new = Binding::from_json(op.get("proven").ok_or_else(|| "'proven'".to_string())?)?;
            if new.session != session {
                return Err("Retomada pertence a outra sessão Codex".into());
            }
            new
        } else {
            let history = self.engine.resolve_history("codex", &candidate.account, &session).map_err(|e| e.to_string())?;
            let new = Binding { session: session.clone(), history: history.to_string_lossy().into_owned(), ..candidate.clone() };
            let created = op.get("created").and_then(Value::as_f64).ok_or_else(|| "'created'".to_string())?;
            self.history_proof(&history, &session, Path::new(str_of(op, "repo")?), &format!("LU-{reference}"), created)?;
            new
        };
        let api = self.api(op)?;
        let herdr = |e: watchdog_base::herdr::HerdrError| e.to_string();
        let mut live = self.target(op, &new, !transferring)?;
        let advertised = |live: &Value| -> (Option<String>, Option<String>) {
            let s = live.get("agent_session").filter(|v| v.is_object());
            (
                s.and_then(|s| s.get("kind")).and_then(Value::as_str).map(String::from),
                s.and_then(|s| s.get("value")).and_then(Value::as_str).map(String::from),
            )
        };
        let (kind, value) = advertised(&live);
        if kind.as_deref() != Some("id") || value.as_deref() != Some(session.as_str()) {
            if transferring {
                return Err("O registro nativo mudou durante a transferência".into());
            }
            if kind.as_deref() == Some("id") && value.as_deref() != Some(candidate.session.as_str()) {
                return Err("A sessão anunciada do alvo mudou durante a tentativa".into());
            }
            // Um marcador novo prova a substituicao neste exato processo e terminal.
            let mut report: Vec<String> = ["pane", "report-agent-session", new.pane.as_str(), "--source", "herdr:codex", "--agent", "codex", "--seq"]
                .iter().map(|s| s.to_string()).collect();
            report.push(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0).to_string());
            report.push("--agent-session-id".into());
            report.push(session.clone());
            if kind.as_deref() == Some("id") {
                report.push("--session-start-source".into());
                report.push("clear".into());
            }
            api.call(&report).map_err(herdr)?;
        }
        live = self.target(op, &new, !transferring)?;
        let (kind, value) = advertised(&live);
        if kind.as_deref() != Some("id") || value.as_deref() != Some(session.as_str()) {
            return Err("O registro nativo ainda não anuncia a sessão comprovada".into());
        }
        self.engine.verify(&new).map_err(|e| e.to_string())?;
        op.insert("proven".into(), new.to_json());
        self.save(op, Some("transferring"), Some("Gravando e conferindo o vínculo"))?;
        let old = Binding::from_json(op.get("origin").ok_or_else(|| "'origin'".to_string())?)?;
        let parent = binding_file.parent().unwrap_or(Path::new("."));
        let repo = PathBuf::from(str_of(op, "repo")?);
        let target = Store::new(parent).transfer(binding_file, &old, &new, &repo, reference, &api)?;
        let saved = read_json(Path::new(&target))?;
        let active = saved.get("ownership").map_or(true, |v| v.as_str() == Some("active"));
        if saved.get("binding") != Some(&new.to_json()) || !active {
            return Err("O vínculo reaberto diverge da sessão comprovada".into());
        }
        self.engine.verify(&new).map_err(|e| e.to_string())?;
        op.insert("successor".into(), json!(target));
        let notice = format!("Líder ligado · {} · {}", new.pane, session.chars().take(8).collect::<String>());
        self.save(op, Some("confirmed"), Some(&notice))
    }
}
