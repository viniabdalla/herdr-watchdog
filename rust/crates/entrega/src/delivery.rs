//! `send` e `advance` (porta de `pane_delivery.py`): a entrega faz ao compositor uma pergunta so, "esta vazio?".
use crate::composer::{composer, state, State};
use crate::job::*;
use crate::Entrega;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};
use watchdog_base::herdr::Herdr;
use watchdog_base::panelock::{sibling, HoldError};

/// So limita a confirmacao depois de um efeito colateral, nao a espera legitima por um rascunho.
pub const CONFIRM_TIMEOUT: f64 = 2.0;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Consumed,
}

#[derive(Debug, PartialEq)]
pub enum SendError {
    /// Guardada; segue em segundo plano (codigo 2 no `aviso`).
    Pending(String),
    Failed(String),
}

pub struct SendOptions {
    /// 30 s no `aviso`.
    pub timeout: Duration,
    pub background: bool,
}

impl Default for SendOptions {
    fn default() -> Self {
        SendOptions { timeout: Duration::from_secs(30), background: true }
    }
}

pub fn herdr_error(e: watchdog_base::herdr::HerdrError) -> Failure {
    Failure::Error(e.to_string())
}

/// `api.call(...)['agent']`.
pub(crate) fn agent_of(api: &Herdr, pane: &str) -> Res<Value> {
    let result = api.call(["agent", "get", pane]).map_err(herdr_error)?;
    field(result.as_object().ok_or_else(|| Failure::Error("'agent'".into()))?, "agent").cloned()
}

fn agent_map(agent: &Value) -> Res<&serde_json::Map<String, Value>> {
    agent.as_object().ok_or_else(|| Failure::Error("agent invalido".into()))
}

/// `identity(agent)`: pane, terminal, harness e sessao nativa.
pub fn identity(agent: &Value) -> Res<Vec<Value>> {
    let map = agent_map(agent)?;
    let session = field(map, "agent_session")?;
    let harness = field(map, "agent")?;
    let kind = session.get("kind");
    let value = session.get("value");
    if !truthy(Some(harness)) || !truthy(Some(session)) || kind.and_then(Value::as_str) != Some("id") || !truthy(value) {
        return err("Identidade nativa indisponível");
    }
    Ok(vec![field(map, "pane_id")?.clone(), field(map, "terminal_id")?.clone(), harness.clone(), value.cloned().unwrap_or(Value::Null)])
}


/// Uma frase, sem sessao, terminal ou conta (spec #66, "Recusas de envio").
#[derive(Debug)]
pub struct Refused(pub String);

pub const HARNESSES: [&str; 2] = ["claude", "codex"];
// docs/composer-captures.md, "Recommended send sequence (T43)".
pub const PASTE_PAUSE: Duration = Duration::from_millis(300);
pub const CONSUME_POLL: Duration = Duration::from_millis(250);
pub const CONSUME_AFTER: f64 = 0.4;
pub const ENTER_WINDOW: f64 = 1.5;
pub const ENTER_RETRIES: usize = 2;
pub const WAIT_POLL: Duration = Duration::from_millis(500);
pub const HELD_POLL: Duration = Duration::from_millis(500);

pub(crate) enum Stop {
    Failure(Failure),
    Refused(String),
}

impl From<Failure> for Stop {
    fn from(f: Failure) -> Stop {
        Stop::Failure(f)
    }
}

type Step<T> = Result<T, Stop>;

/// `composer_of`: `empty`, `busy` ou `unknown` (desconhecido conta como ocupado).
pub(crate) fn composer_of(api: &Herdr, pane: &str) -> Res<State> {
    let screen = api.output(["agent", "read", pane, "--source", "visible", "--format", "ansi"]).map_err(herdr_error)?;
    state(&screen).map_err(Failure::Error)
}

fn gone(message: &str) -> bool {
    let low = message.to_lowercase();
    ["unknown pane", "not found", "no such", "not exist"].iter().any(|k| low.contains(k))
}

/// O agente do pane, ou a recusa de uma frase.
pub(crate) fn pane_agent(api: &Herdr, pane: &str) -> Step<Value> {
    let result = match api.call(["agent", "get", pane]) {
        Ok(r) => r,
        Err(e) => {
            let message = e.to_string();
            return Err(if gone(&message) { Stop::Refused(format!("O pane {pane} não existe mais.")) } else { Stop::Failure(Failure::Error(message)) });
        }
    };
    let agent = field(result.as_object().ok_or_else(|| Failure::Error("'agent'".into()))?, "agent")?.clone();
    let map = agent_map(&agent)?;
    let harness = map.get("agent").and_then(Value::as_str).unwrap_or_default();
    if map.get("pane_id").and_then(Value::as_str).is_some_and(|p| p != pane) || !HARNESSES.contains(&harness) {
        return Err(Stop::Refused(format!("O pane {pane} não tem Claude nem Codex rodando.")));
    }
    Ok(agent)
}


/// O compositor visivel do pane: `Some(linhas)` (vazio = sem rascunho) ou `None` (layout desconhecido).
pub(crate) fn surface(api: &Herdr, pane: &str) -> Res<Option<Vec<String>>> {
    let screen = api.output(["agent", "read", pane, "--source", "visible", "--format", "ansi"]).map_err(herdr_error)?;
    composer(&screen).map_err(Failure::Error)
}

pub(crate) fn prefix_of(pending: &Path) -> String {
    let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.strip_suffix(".pending.json").unwrap_or(&name).to_string()
}

/// O compositor esvaziou: roda o callback de confirmacao e fecha o registro.
pub(crate) fn consume(job: &Job, pending: &Path) -> Res<()> {
    if let Some(callback) = job.get("on_confirm").filter(|c| truthy(Some(c))) {
        let path = PathBuf::from(field(callback.as_object().ok_or_else(|| Failure::Error("on_confirm".into()))?, "path")?.as_str().unwrap_or_default());
        let expected = callback.get("expected").ok_or_else(|| Failure::Error("'expected'".into()))?;
        if &load(&path)? == expected {
            atomic(&path, callback.get("value").ok_or_else(|| Failure::Error("'value'".into()))?)?;
        }
    }
    std::fs::remove_file(pending).map_err(|e| io(e, pending))
}

/// O registro termina como falho e sai da fila, para a proxima entrega seguir.
pub(crate) fn fail(job: &Job, pending: &Path, error: &str, source: &Path) -> Res<()> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let failed = pending.with_file_name(format!("{}.failed.{nanos}.json", prefix_of(pending)));
    let mut record = job.clone();
    set(&mut record, "phase", s("failed"));
    set(&mut record, "error", s(error));
    set(&mut record, "failed_at", number(now()));
    atomic_job(&failed, &record)?;
    let _ = std::fs::remove_file(source);
    Ok(())
}

fn press_enter(api: &Herdr, job: &mut Job, pending: &Path, pane: &str) -> Res<()> {
    let mut keys: Vec<Value> = job.get("keys").and_then(Value::as_array).cloned().unwrap_or_default();
    keys.push(s("Enter"));
    set(job, "keys", Value::Array(keys));
    set(job, "last_key_at", number(now()));
    set(job, "last_progress_at", number(now()));
    atomic_job(pending, job)?; // gravado antes da tecla: um reinicio nunca a conta duas vezes
    api.call(["pane", "send-keys", pane, "Enter"]).map_err(herdr_error)?;
    Ok(())
}

fn float(job: &Job, key: &str) -> Option<f64> {
    job.get(key).and_then(Value::as_f64)
}

/// Uma entrega ate o fim: consumida (`Ok`), `Pending` ate o prazo (ou parada), ou recusada.
/// O pane existe com Claude/Codex -> espera `empty` -> cola -> pausa -> Enter -> consumida quando `empty` de novo
/// -> Enter outra vez (duas repeticoes) -> senao parada. Nada compara a tela com o texto enviado.
pub(crate) fn advance(api: &Herdr, job: &mut Job, pending: &Path, deadline: Option<Instant>) -> Step<()> {
    let pane = text_field(job, "pane")?;
    let relink = sibling(pending, ".relink.json");
    loop {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(Failure::Pending(format!("Entrega guardada, aguardando confirmação em {}", path_str(pending))).into());
        }
        if relink.exists() {
            return Err(Failure::Pending("Religar protege este pane; entrega anterior preservada".into()).into());
        }
        pane_agent(api, &pane)?;
        let phase = text_field(job, "phase")?;
        crate::held::announce(job, pending)?;
        match phase.as_str() {
            // Registro de versao antiga, no meio do caminho: a colagem nunca se repete; so espera `empty`.
            "pasting" | "materialized" | "submitting" => {
                let sent_at = job.get("sent_at").cloned().unwrap_or_else(|| number(now()));
                let keys = job.get("keys").cloned().unwrap_or_else(|| json!([]));
                set(job, "phase", s("sent"));
                set(job, "sent_at", sent_at);
                set(job, "keys", keys);
                atomic_job(pending, job)?;
            }
            "waiting" => {
                if composer_of(api, &pane)? != State::Empty || composer_of(api, &pane)? != State::Empty {
                    sleep(WAIT_POLL);
                    continue;
                }
                // Gravado antes da colagem: um reinicio nunca cola esta entrega duas vezes.
                set(job, "phase", s("sent"));
                set(job, "sent_at", number(now()));
                set(job, "keys", json!([]));
                set(job, "last_progress_at", number(now()));
                atomic_job(pending, job)?;
                let text = text_field(job, "text")?;
                api.call(["pane", "send-text", pane.as_str(), text.as_str()]).map_err(herdr_error)?;
                sleep(PASTE_PAUSE);
                press_enter(api, job, pending, &pane)?;
            }
            "sent" => {
                let screen = composer_of(api, &pane)?;
                let keys = job.get("keys").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
                let last = float(job, "last_key_at");
                if screen == State::Empty {
                    let since = match last {
                        Some(t) => Some(now() - t),
                        None => float(job, "sent_at").map(|t| now() - t),
                    };
                    if since.is_some_and(|d| d >= CONSUME_AFTER) {
                        consume(job, pending)?;
                        return Ok(());
                    }
                } else if last.is_none() {
                    press_enter(api, job, pending, &pane)?;
                } else if now() - last.unwrap_or(0.0) >= ENTER_WINDOW {
                    if keys <= ENTER_RETRIES {
                        press_enter(api, job, pending, &pane)?;
                    } else {
                        set(job, "phase", s("held"));
                        set(job, "held_at", number(now()));
                        set(job, "last_progress_at", number(now()));
                        atomic_job(pending, job)?;
                        return Err(Failure::Pending(format!("Entrega parada: o texto continua no compositor de {pane}; fecha sozinha quando ele esvaziar")).into());
                    }
                }
                sleep(CONSUME_POLL);
            }
            "held" => {
                if composer_of(api, &pane)? == State::Empty {
                    consume(job, pending)?;
                    return Ok(());
                }
                sleep(HELD_POLL);
            }
            other => return Err(Failure::Error(format!("Registro de entrega desconhecido (fase '{other}'): {}", path_str(pending))).into()),
        }
    }
}

/// `oldest`: o registro da fila e o primeiro, ou nao ha fila.
pub fn oldest(queued: &Path, pending: &Path) -> bool {
    let jobs = crate::queue::queued_paths(pending);
    jobs.is_empty() || jobs[0] == queued
}

fn background_waiter(entrega: &Entrega, pending: &Path) -> Res<u32> {
    // O processo solto so continua este registro salvo; nunca cola uma segunda copia.
    let Some(watcher) = &entrega.watcher else { return err("vigia em segundo plano indisponivel") };
    let log = {
        let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        pending.with_file_name(format!("{}.log", name.strip_suffix(".json").unwrap_or(&name)))
    };
    let mut args = watcher.prefix.clone();
    args.push(pending.as_os_str().to_os_string());
    watchdog_base::exec::spawn_detached(&watcher.program, &args, &log).map_err(|e| io(e, &log))
}

/// Entrega `text` ao `pane`. O destino e o pane: nenhuma sessao, terminal ou conta e conferida.
pub fn send(entrega: &Entrega, pane: &str, text: &str, session: Option<&str>, options: &SendOptions) -> Result<Outcome, SendError> {
    let api = entrega.herdr(session);
    let session = session.filter(|s| !s.is_empty());
    let pending = match entrega.locks.pending_path(pane, session) {
        Ok(p) => p,
        Err(e) => return Err(SendError::Failed(disk_message(&e))),
    };
    let _ = crate::queue::archive_legacy(pending.parent().unwrap_or(Path::new(".")));
    let mut queued: Option<PathBuf> = None;
    let mut claimed = false;
    let mut job: Job = Job::new();
    job.insert("version".into(), json!(2));
    job.insert("delivery_id".into(), s(&watchdog_base::disk::uuid4_hex()));
    job.insert("pane".into(), s(pane));
    job.insert("session".into(), session.map(s).unwrap_or(Value::Null));
    job.insert("text".into(), s(text));
    job.insert("phase".into(), s("waiting"));
    job.insert("on_confirm".into(), Value::Null);
    job.insert("created_at".into(), number(now()));
    job.insert("last_progress_at".into(), number(now()));
    let attempt = (|| -> Step<()> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = pending.with_file_name(format!("{}.queued.{nanos}.{}.json", prefix_of(&pending), watchdog_base::disk::uuid4_hex()));
        // Salva antes de esperar a trava: um B concorrente sobrevive enquanto A espera um rascunho humano.
        atomic_job(&path, &job)?;
        queued = Some(path.clone());
        pane_agent(&api, pane)?;
        let deadline = Instant::now() + options.timeout;
        let guard = match entrega.locks.hold(pane, session, Some(deadline)) {
            Ok(g) => g,
            Err(HoldError::Busy) => return Err(Failure::Pending("Aguardando a entrega anterior ao mesmo pane".into()).into()),
            Err(HoldError::Io(e)) => return Err(Failure::Error(disk_message(&e)).into()),
        };
        let _held = &guard;
        if pending.exists() || !oldest(&path, &pending) {
            return Err(Failure::Pending(format!("Entrega guardada atrás da anterior em {}", path_str(&path))).into());
        }
        std::fs::rename(&path, &pending).map_err(|e| io(e, &path))?;
        claimed = true;
        advance(&api, &mut job, &pending, Some(deadline))
    })();
    match attempt {
        Ok(()) => Ok(Outcome::Consumed),
        Err(Stop::Failure(Failure::Pending(message))) => {
            let record = if claimed { pending.clone() } else { queued.clone().unwrap_or_else(|| pending.clone()) };
            if options.background {
                return match background_waiter(entrega, &record) {
                    Ok(pid) => Err(SendError::Pending(format!("{message} · registro {} · espera em segundo plano PID {pid}", path_str(&record)))),
                    Err(e) => Err(SendError::Failed(e.message().to_string())),
                };
            }
            Err(SendError::Pending(message))
        }
        Err(Stop::Refused(message)) => {
            if let Some(source) = if claimed { Some(pending.clone()) } else { queued.clone() } {
                let _ = fail(&job, &pending, &message, &source);
            }
            Err(SendError::Failed(message))
        }
        Err(Stop::Failure(Failure::Error(message))) => {
            if claimed && pending.exists() && options.background {
                let _ = background_waiter(entrega, &pending); // a entrega salva segue, sem segunda colagem
            }
            Err(SendError::Failed(format!("Envio não confirmado ao pane {pane}; nada foi apagado ou reenviado: {message}")))
        }
    }
}

fn disk_message(error: &std::io::Error) -> String {
    watchdog_base::disk::os_error_message(error, None)
}
