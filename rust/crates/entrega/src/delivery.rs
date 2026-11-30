//! `send`, `advance` e `suspend` (porta de `pane_delivery.py`).
use crate::composer::{composer, matches};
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
    pub enter: String,
}

impl Default for SendOptions {
    fn default() -> Self {
        SendOptions { timeout: Duration::from_secs(30), background: true, enter: "Enter".into() }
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

fn pinned_of(job: &Job) -> Res<Vec<Value>> {
    Ok(field(job, "identity")?.as_array().cloned().unwrap_or_default())
}

pub(crate) fn live(api: &Herdr, pane: &str, pinned: &[Value]) -> Res<Value> {
    let agent = agent_of(api, pane)?;
    if identity(&agent)? != pinned {
        return err("Identidade do líder mudou; entrega suspensa");
    }
    Ok(agent)
}

/// `Some(linhas)` (vazio = compositor vazio) ou `None` (layout desconhecido).
pub(crate) fn surface(api: &Herdr, pane: &str) -> Res<Option<Vec<String>>> {
    let screen = api.output(["agent", "read", pane, "--source", "visible", "--format", "ansi"]).map_err(herdr_error)?;
    composer(&screen).map_err(Failure::Error)
}

pub(crate) fn is_empty(rows: &Option<Vec<String>>) -> bool {
    matches!(rows, Some(r) if r.is_empty())
}

pub(crate) fn rows_value(rows: &Option<Vec<String>>) -> Value {
    match rows {
        Some(r) => json!(r),
        None => Value::Null,
    }
}

pub fn suspend(job: &mut Job, pending: &Path, error: &str, rows: Option<&Option<Vec<String>>>) -> Res<()> {
    if job.get("phase").and_then(Value::as_str) != Some("uncertain") {
        let phase = job.get("phase").cloned().unwrap_or(Value::Null);
        set(job, "uncertain_phase", phase);
        set(job, "phase", s("uncertain"));
        set(job, "error", s(error));
        set(job, "observed_composer", rows.map(rows_value).unwrap_or(Value::Null));
        set(job, "suspended_at", number(now()));
        atomic_job(pending, job)?;
    }
    Ok(())
}

fn pause(deadline: Option<Instant>) {
    sleep(Duration::from_millis(if deadline.is_some() { 50 } else { 250 }));
}

fn check_timeout(job: &mut Job, pending: &Path, phase: &str, rows: &Option<Vec<String>>) -> Res<()> {
    if phase != "waiting" {
        let started = job.get("confirmation_started_at").and_then(Value::as_f64).unwrap_or(0.0);
        if now() - started >= CONFIRM_TIMEOUT {
            let error = "Confirmação ausente após colar; reconciliação explícita necessária";
            suspend(job, pending, error, Some(rows))?;
            return err(error);
        }
    }
    Ok(())
}

fn consumed(api: &Herdr, job: &Job, pending: &Path) -> Res<()> {
    live(api, field(job, "pane")?.as_str().unwrap_or_default(), &pinned_of(job)?)?;
    if let Some(callback) = job.get("on_confirm").filter(|c| truthy(Some(c))) {
        let path = PathBuf::from(field(callback.as_object().ok_or_else(|| Failure::Error("on_confirm".into()))?, "path")?.as_str().unwrap_or_default());
        let expected = callback.get("expected").ok_or_else(|| Failure::Error("'expected'".into()))?;
        if &load(&path)? == expected {
            atomic(&path, callback.get("value").ok_or_else(|| Failure::Error("'value'".into()))?)?;
        }
    }
    std::fs::remove_file(pending).map_err(|e| io(e, pending))
}

/// Avanca a entrega ate "consumida" (`Ok`), ate o prazo (`Pending`) ou ate falhar.
pub fn advance(api: &Herdr, job: &mut Job, pending: &Path, deadline: Option<Instant>) -> Res<()> {
    let pane = text_field(job, "pane")?;
    let text = text_field(job, "text")?;
    let relink = sibling(pending, ".relink.json");
    let mut stable = 0;
    loop {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(Failure::Pending(format!("Entrega guardada, aguardando confirmação em {}", path_str(pending))));
        }
        if relink.exists() {
            return Err(Failure::Pending("Religar protege este pane; entrega anterior preservada".into()));
        }
        let agent = live(api, &pane, &pinned_of(job)?)?;
        let mut rows = surface(api, &pane)?;
        let phase = text_field(job, "phase")?;
        let progress = (phase.clone(), keys_len(job));
        if phase == "uncertain" {
            return err(format!("Entrega suspensa; reconcilie explicitamente o registro {}", path_str(pending)));
        }
        // Registros antigos (R1) comecam uma janela de observacao persistida na primeira retomada.
        if phase != "waiting" && !job.contains_key("confirmation_started_at") {
            set(job, "confirmation_started_at", number(now()));
            atomic_job(pending, job)?;
        }
        let status = agent_map(&agent)?.get("agent_status").and_then(Value::as_str).unwrap_or_default().to_string();
        if !["idle", "done", "working"].contains(&status.as_str()) {
            check_timeout(job, pending, &phase, &rows)?;
            pause(deadline);
            continue;
        }
        match phase.as_str() {
            "waiting" => {
                if is_empty(&rows) {
                    // Confere identidade e superficie vazia imediatamente antes de colar.
                    live(api, &pane, &pinned_of(job)?)?;
                    if !is_empty(&surface(api, &pane)?) {
                        continue;
                    }
                    set(job, "phase", s("pasting"));
                    set(job, "confirmation_started_at", number(now()));
                    atomic_job(pending, job)?;
                    api.call(["pane", "send-text", pane.as_str(), text.as_str()]).map_err(herdr_error)?;
                }
            }
            "pasting" => {
                if matches(&rows, &text) {
                    set(job, "phase", s("materialized"));
                    set(job, "confirmation_started_at", number(now()));
                    atomic_job(pending, job)?;
                }
            }
            "materialized" | "submitting" => {
                if phase == "submitting" && is_empty(&rows) {
                    return consumed(api, job, pending);
                }
                if !matches(&rows, &text) {
                    let error = "O rascunho mudou; nenhum texto foi apagado ou reenviado";
                    suspend(job, pending, error, Some(&rows))?;
                    return err(error);
                }
                stable += 1;
                let keys: Vec<Value> = job.get("keys").and_then(Value::as_array).cloned().unwrap_or_default();
                let elapsed = now() - job.get("last_key_at").and_then(Value::as_f64).unwrap_or(0.0);
                if phase == "materialized" || (stable >= 2 && elapsed >= 0.25 && keys.len() < 2) {
                    let mut key = text_field(job, "enter")?;
                    let harness = agent_map(&agent)?.get("agent").and_then(Value::as_str).unwrap_or_default();
                    if !keys.is_empty() && harness == "codex" && status == "working" && !text.starts_with(['/', '$']) {
                        key = "Tab".into();
                    }
                    // Um recurso so age sobre a nossa mensagem exata, ainda materializada.
                    live(api, &pane, &pinned_of(job)?)?;
                    rows = surface(api, &pane)?;
                    if phase == "submitting" && is_empty(&rows) {
                        return consumed(api, job, pending);
                    }
                    if !matches(&rows, &text) {
                        let error = "O rascunho mudou antes da tecla; entrega suspensa";
                        suspend(job, pending, error, Some(&rows))?;
                        return err(error);
                    }
                    let mut all = keys;
                    all.push(s(&key));
                    set(job, "phase", s("submitting"));
                    set(job, "keys", Value::Array(all));
                    set(job, "last_key_at", number(now()));
                    set(job, "confirmation_started_at", number(now()));
                    atomic_job(pending, job)?;
                    api.call(["pane", "send-keys", pane.as_str(), key.as_str()]).map_err(herdr_error)?;
                    stable = 0;
                }
            }
            _ => return err(format!("Entrega suspensa; confira o registro {}", path_str(pending))),
        }
        // Depois de uma mutacao lenta, le o resultado antes de julgar o prazo.
        let after = (text_field(job, "phase")?, keys_len(job));
        if progress == after {
            check_timeout(job, pending, &phase, &rows)?;
        } else {
            set(job, "last_progress_at", number(now()));
            atomic_job(pending, job)?;
        }
        pause(deadline);
    }
}

/// `oldest`: o registro da fila e o primeiro, ou nao ha fila.
pub fn oldest(queued: &Path, pending: &Path) -> bool {
    let jobs = crate::queue::queued_paths(pending);
    jobs.is_empty() || jobs[0] == queued
}

fn background_waiter(entrega: &Entrega, pending: &Path) -> Res<u32> {
    // O processo solto so continua este aperto de mao salvo; nunca cola uma segunda copia.
    let Some(watcher) = &entrega.watcher else { return err("vigia em segundo plano indisponivel") };
    let log = {
        let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        pending.with_file_name(format!("{}.log", name.strip_suffix(".json").unwrap_or(&name)))
    };
    let mut args = watcher.prefix.clone();
    args.push(pending.as_os_str().to_os_string());
    watchdog_base::exec::spawn_detached(&watcher.program, &args, &log).map_err(|e| io(e, &log))
}

/// Entrega `text` ao `pane`, fixando a identidade que o pane tem agora.
pub fn send(entrega: &Entrega, pane: &str, text: &str, session: Option<&str>, options: &SendOptions) -> Result<Outcome, SendError> {
    let api = entrega.herdr(session);
    let session = session.filter(|s| !s.is_empty());
    let pending = match entrega.locks.pending_path(pane, session) {
        Ok(p) => p,
        Err(e) => return Err(SendError::Failed(disk_message(&e))),
    };
    let mut queued: Option<PathBuf> = None;
    let mut claimed = false;
    let mut job: Job = Job::new();
    let attempt = (|| -> Res<()> {
        let agent = agent_of(&api, pane)?;
        let pinned = identity(&agent)?;
        if pinned[0].as_str() != Some(pane) {
            return err("Pane de destino mudou");
        }
        job.insert("version".into(), json!(1));
        job.insert("delivery_id".into(), s(&watchdog_base::disk::uuid4_hex()));
        job.insert("pane".into(), s(pane));
        job.insert("session".into(), session.map(s).unwrap_or(Value::Null));
        job.insert("identity".into(), Value::Array(pinned));
        job.insert("text".into(), s(text));
        job.insert("phase".into(), s("waiting"));
        job.insert("on_confirm".into(), Value::Null);
        job.insert("enter".into(), s(&options.enter));
        job.insert("last_progress_at".into(), number(now()));
        let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let prefix = name.strip_suffix(".pending.json").unwrap_or(&name).to_string();
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = pending.with_file_name(format!("{prefix}.queued.{nanos}.{}.json", watchdog_base::disk::uuid4_hex()));
        // Salva antes de esperar a trava: um B concorrente sobrevive enquanto A espera um rascunho humano.
        atomic_job(&path, &job)?;
        queued = Some(path.clone());
        let deadline = Instant::now() + options.timeout;
        let guard = match entrega.locks.hold(pane, session, Some(deadline)) {
            Ok(g) => g,
            Err(HoldError::Busy) => return Err(Failure::Pending("Aguardando a entrega anterior ao mesmo pane".into())),
            Err(HoldError::Io(e)) => return Err(Failure::Error(disk_message(&e))),
        };
        let _held = &guard;
        if pending.exists() || crate::queue::queue_state_path(&pending).exists() || !oldest(&path, &pending) {
            return Err(Failure::Pending(format!("Entrega guardada atrás da anterior em {}", path_str(&path))));
        }
        std::fs::rename(&path, &pending).map_err(|e| io(e, &path))?;
        claimed = true;
        advance(&api, &mut job, &pending, Some(deadline))
    })();
    match attempt {
        Ok(()) => Ok(Outcome::Consumed),
        Err(Failure::Pending(message)) => {
            let record = if claimed { pending.clone() } else { queued.clone().unwrap_or_else(|| pending.clone()) };
            if options.background {
                return match background_waiter(entrega, &record) {
                    Ok(pid) => Err(SendError::Pending(format!("{message} · registro {} · espera em segundo plano PID {pid}", path_str(&record)))),
                    Err(e) => Err(SendError::Failed(e.message().to_string())),
                };
            }
            Err(SendError::Pending(message))
        }
        Err(Failure::Error(message)) => {
            if claimed && pending.exists() {
                let _ = suspend(&mut job, &pending, &message, None);
                if options.background {
                    let _ = background_waiter(entrega, &pending);
                }
            }
            Err(SendError::Failed(format!("Envio não confirmado ao pane {pane}; nada foi apagado ou reenviado: {message}")))
        }
    }
}

fn disk_message(error: &std::io::Error) -> String {
    watchdog_base::disk::os_error_message(error, None)
}
