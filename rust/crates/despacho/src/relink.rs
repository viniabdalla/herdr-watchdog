//! O envio do Religar (porta de `watchdog_app/relink_delivery.py`): a Identidade abre o pedido e devolve
//! o texto (`$religar <ref>`); aqui o Despacho o envia pelo pane do alvo, sob a trava comum do pane,
//! por meio da Entrega, e so a Identidade confirma, quando o marcador volta.
//!
//! Sem reenvio em segundo plano: cada `step` avanca uma invocacao duravel no maximo um passo. A cerca
//! (`<pane>.relink.json`) impede que filas antigas passem na frente enquanto a identidade nao foi provada.
//! O registro `relink-deliveries/<ref>.json` e o do Python, campo a campo.
//!
//! Nunca faz: digitar sem a Entrega (colar e Enter saem de `watchdog_entrega::religar_steps`, a unica excecao nomeada);
//! repetir uma invocacao incerta; confirmar um Religar (isso e do marcador, na Identidade).
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use watchdog_base::disk::{mkdir_private, py_path_str, read_regular, resolve, write_atomic_at, MAX_READ};
use watchdog_base::herdr::Herdr;
use watchdog_base::panelock::{sibling, HoldError};
use watchdog_base::pyjson::{dumps, STATE};
use watchdog_entrega::composer::matches;
use watchdog_entrega::religar_steps::{composer_rows, paste, press};
use watchdog_entrega::{agent_identity, queue_state_path, queued_paths, Entrega, CONFIRM_TIMEOUT};
use watchdog_identidade::engine::Engine;
use watchdog_identidade::relink::{command_text, Origin, Relink};
use watchdog_identidade::repository::{binding_project, project_root};
use watchdog_identidade::Binding;

pub type Res<T> = Result<T, String>;
pub type Job = Map<String, Value>;

/// O estado que a Identidade conhece do pedido (`relink.read(ref)`).
#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub state: String,
    pub notice: Option<String>,
}

pub struct Delivery<'a> {
    pub entrega: &'a Entrega,
    pub engine: &'a Engine<'a>,
    pub state_root: PathBuf,
    pub home: PathBuf,
}

const UNRESOLVED_STATES: [&str; 4] = ["pasting", "materialized", "submitting", "uncertain"];
const BUSY: &str = "Aguardando a entrega anterior ao mesmo pane";
const PROTECTED: &str = "Religar anterior ainda protege este pane; confira a entrega pendente";

fn put(path: &Path, value: &Value) -> Res<()> {
    write_atomic_at(path, dumps(value, STATE).as_bytes()).map_err(|e| watchdog_base::disk::os_error_message(&e, Some(path)))
}

fn load(path: &Path) -> Res<Value> {
    let raw = read_regular(path, MAX_READ).map_err(|e| watchdog_base::disk::os_error_message(&e, Some(path)))?;
    serde_json::from_slice(&raw).map_err(|e| e.to_string())
}

fn text_of<'a>(map: &'a Map<String, Value>, name: &str) -> Res<&'a str> {
    match map.get(name) {
        Some(Value::String(s)) => Ok(s),
        Some(_) => Err(format!("o campo '{name}' não é texto")),
        None => Err(format!("'{name}'")),
    }
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn number(value: f64) -> Value {
    serde_json::Number::from_f64(value).map(Value::Number).unwrap_or(Value::Null)
}

fn is_reference(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn herdr(e: watchdog_base::herdr::HerdrError) -> String {
    e.to_string()
}

pub fn fence_path(pending: &Path) -> PathBuf {
    sibling(pending, ".relink.json")
}

impl<'a> Delivery<'a> {
    pub fn record_path(&self, reference: &str) -> Res<PathBuf> {
        if !is_reference(reference) {
            return Err("Referência de Religar inválida".into());
        }
        Ok(self.state_root.join("relink-deliveries").join(format!("{reference}.json")))
    }

    fn api(&self, session: Option<&str>) -> Herdr {
        Herdr::new(self.entrega.herdr_bin.clone(), session.map(str::to_string))
    }

    fn hold(&self, pane: &str, session: Option<&str>, wait: Duration) -> Res<watchdog_base::panelock::PaneLock> {
        self.entrega.locks.hold(pane, session, Some(Instant::now() + wait)).map_err(|e| match e {
            HoldError::Busy => BUSY.to_string(),
            HoldError::Io(e) => e.to_string(),
        })
    }

    pub fn skill_available(&self, repo: &Path, candidate: &Binding) -> bool {
        let account = watchdog_identidade::pathx::expanduser(Path::new(&candidate.account), &self.home);
        let mut roots = vec![account.join("skills"), self.home.join(".agents/skills")];
        let repo = resolve(repo);
        roots.extend(repo.ancestors().map(|p| p.join(".agents/skills")));
        roots.iter().any(|p| p.join("religar/SKILL.md").is_file())
    }

    /// O destino vivo ainda e o alvo: pane, terminal, harness, processo, conta, primeiro plano e projeto.
    /// A sessao anunciada pode estar obsoleta (e justamente o que o Religar conserta).
    pub fn validate(&self, candidate: &Binding, repo: &Path, api: &Herdr) -> Res<Value> {
        let agent = api.call(["agent", "get", candidate.pane.as_str()]).map_err(herdr)?;
        let agent = agent.get("agent").cloned().ok_or_else(|| "'agent'".to_string())?;
        let identity = agent_identity(&agent)?;
        let expected = [json!(candidate.pane), json!(candidate.terminal), json!(candidate.kind), json!(candidate.session)];
        if identity != expected {
            return Err("O líder mudou; confira o vínculo antes de enviar".into());
        }
        let moved = || "Processo ou conta do destino mudou".to_string();
        let process = self.engine.process_info(&candidate.pid.to_string()).map_err(|_| moved())?.ok_or_else(moved)?;
        if process.kind != candidate.kind
            || process.account != candidate.account
            || process.pane.as_deref() != Some(candidate.pane.as_str())
            || process.started != candidate.started
        {
            return Err(moved());
        }
        let info = api.call(["pane", "process-info", "--pane", candidate.pane.as_str()]).map_err(herdr)?;
        let foreground = info
            .get("process_info").and_then(|p| p.get("foreground_processes")).and_then(Value::as_array)
            .ok_or_else(|| "'process_info'".to_string())?;
        if !foreground.iter().any(|p| p.get("pid").and_then(Value::as_i64) == Some(candidate.pid)) {
            return Err("Agente do destino não está em primeiro plano".into());
        }
        let live = api.checked(&candidate.pane, &candidate.terminal).map_err(herdr)?;
        let cwd = ["foreground_cwd", "cwd"].iter().find_map(|k| live.get(*k).and_then(Value::as_str).filter(|v| !v.is_empty()));
        let context = self.engine.context;
        let root = |p: &Path| project_root(p, context).map_err(|e| e.to_string());
        match cwd {
            Some(cwd) => {
                if root(Path::new(cwd))? != root(repo)? {
                    return Err("Projeto do destino mudou".into());
                }
            }
            None => {
                let unknown = || "Projeto do destino não identificado".to_string();
                let project = binding_project(candidate, context).ok_or_else(unknown)?;
                if root(&project)? != root(repo)? {
                    return Err(unknown());
                }
            }
        }
        Ok(agent)
    }

    /// Pausa escritores anteriores e so entao abre a janela de prova da Identidade; devolve a referencia.
    pub fn start(&self, relink: &Relink, origin: &Origin, candidate: &Binding, session: Option<&str>) -> Res<String> {
        let api = self.api(session);
        if !self.skill_available(&origin.repo, candidate) {
            return Err(format!("Skill $religar indisponível no destino {}", candidate.pane));
        }
        let lock = self.hold(&candidate.pane, session, Duration::from_secs(2))?;
        let fence = fence_path(&lock.pending);
        if fence.exists() {
            let previous = text_of(load(&fence)?.as_object().ok_or("cerca inválida")?, "ref")?.to_string();
            let old_path = self.record_path(&previous)?;
            let old = if old_path.exists() { load(&old_path)? } else { json!({}) };
            let state = old.get("state").and_then(Value::as_str);
            let unresolved = watchdog_identidade::store::truthy(old.get("unresolved"));
            if !matches!(state, Some("failed") | Some("cancelled") | Some("confirmed")) || unresolved {
                return Err(PROTECTED.into());
            }
        }
        self.validate(candidate, &origin.repo, &api)?;
        let started = relink.begin(origin, candidate)?;
        put(&fence, &json!({"ref": started.reference}))?;
        self.prepare(&started.reference, candidate, &origin.repo, session, Some(&lock.pending))?;
        Ok(started.reference)
    }

    pub fn prepare(&self, reference: &str, candidate: &Binding, repo: &Path, session: Option<&str>, held: Option<&Path>) -> Res<()> {
        let api = self.api(session);
        if !self.skill_available(repo, candidate) {
            return Err(format!("Skill $religar indisponível no destino {}", candidate.pane));
        }
        self.validate(candidate, repo, &api)?;
        let lease;
        let pending = match held {
            Some(path) => path.to_path_buf(),
            None => {
                lease = self.hold(&candidate.pane, session, Duration::from_secs(2))?;
                lease.pending.clone()
            }
        };
        let fence = fence_path(&pending);
        if fence.exists() && text_of(load(&fence)?.as_object().ok_or("cerca inválida")?, "ref").ok() != Some(reference) {
            return Err(PROTECTED.into());
        }
        let path = self.record_path(reference)?;
        if path.exists() {
            return Ok(());
        }
        // A cerca vem antes da autorizacao: um preparo interrompido falha fechado.
        put(&fence, &json!({"ref": reference}))?;
        put(
            &path,
            &json!({"ref": reference, "candidate": candidate.to_json(), "repo": py_path_str(repo),
                    "session": session, "state": "waiting", "notice": format!("Aguardando destino · {}", candidate.pane)}),
        )
    }

    /// Avanca a invocacao um passo. `attempt` e o que a Identidade sabe; `read_attempt` o relê sob a trava.
    pub fn step(&self, reference: &str, attempt: Attempt, read_attempt: Option<&dyn Fn(&str) -> Res<Attempt>>) -> Res<Job> {
        let path = self.record_path(reference)?;
        if !path.exists() {
            let mut job = Job::new();
            job.insert("state".into(), json!("uncertain"));
            job.insert("notice".into(), json!("Envio não preparado; invocação não será repetida"));
            return Ok(job);
        }
        let first = load(&path)?;
        let first = first.as_object().ok_or("registro inválido")?;
        let session = first.get("session").and_then(Value::as_str).map(String::from);
        let api = self.api(session.as_deref());
        let candidate = Binding::from_json(first.get("candidate").ok_or("'candidate'")?)?;
        let lock = self.hold(&candidate.pane, session.as_deref(), Duration::from_millis(50))?;
        let pending = lock.pending.clone();
        let mut job: Job = load(&path)?.as_object().cloned().ok_or("registro inválido")?;
        let attempt = match read_attempt {
            Some(read) => read(reference)?,
            None => attempt,
        };
        let state_of = |job: &Job| job.get("state").and_then(Value::as_str).unwrap_or("").to_string();
        let save = |job: &mut Job, state: &str, notice: &str| -> Res<Job> {
            if UNRESOLVED_STATES.contains(&state) {
                job.insert("unresolved".into(), json!(true));
            } else if state == "sent" || state == "confirmed" {
                job.insert("unresolved".into(), json!(false));
            }
            job.insert("state".into(), json!(state));
            job.insert("notice".into(), json!(notice));
            put(&path, &Value::Object(job.clone()))?;
            Ok(job.clone())
        };
        let old = pending.exists() || queue_state_path(&pending).exists() || !queued_paths(&pending).is_empty();
        if matches!(attempt.state.as_str(), "cancelled" | "failed" | "confirmed") {
            // Nunca solta um trabalho antigo na identidade nativa ainda obsoleta.
            let unresolved = match job.get("unresolved") {
                Some(v) => watchdog_identidade::store::truthy(Some(v)),
                None => UNRESOLVED_STATES.contains(&state_of(&job).as_str()),
            };
            if (!old && !unresolved) || attempt.state == "confirmed" {
                let fence = fence_path(&pending);
                if fence.exists() && load(&fence)?.get("ref").and_then(Value::as_str) == Some(reference) {
                    std::fs::remove_file(&fence).map_err(|e| e.to_string())?;
                }
            }
            let notice = attempt.notice.clone().unwrap_or_else(|| attempt.state.clone());
            return save(&mut job, &attempt.state, &notice);
        }
        if matches!(state_of(&job).as_str(), "sent" | "uncertain" | "cancelled" | "failed" | "confirmed") {
            return Ok(job);
        }
        if old {
            let mut paths: Vec<PathBuf> = if pending.exists() { vec![pending.clone()] } else { vec![] };
            paths.extend(queued_paths(&pending));
            let mut safe = !queue_state_path(&pending).exists();
            for p in &paths {
                let value = load(p)?;
                safe &= value.get("phase").and_then(Value::as_str) == Some("waiting")
                    && !watchdog_identidade::store::truthy(value.get("keys"))
                    && !watchdog_identidade::store::truthy(value.get("confirmation_started_at"));
            }
            if !safe {
                let state = state_of(&job);
                return save(&mut job, &state, "Aguardando entrega anterior em voo ou incerta; confira a fila antes de Religar");
            }
            let held = path.with_extension("held");
            mkdir_private(&held).map_err(|e| e.to_string())?;
            for item in &paths {
                let name = item.file_name().ok_or("nome")?;
                std::fs::rename(item, held.join(name)).map_err(|e| e.to_string())?;
            }
            job.insert("held".into(), json!(py_path_str(&held)));
            put(&path, &Value::Object(job.clone()))?;
        }
        match self.advance(&api, &candidate, &path, &mut job, &save) {
            Ok(done) => Ok(done),
            Err(error) => {
                let state = if state_of(&job) != "waiting" { "uncertain" } else { "failed" };
                save(&mut job, state, &error)
            }
        }
    }

    fn advance(&self, api: &Herdr, candidate: &Binding, path: &Path, job: &mut Job, save: &dyn Fn(&mut Job, &str, &str) -> Res<Job>) -> Res<Job> {
        let repo = PathBuf::from(text_of(job, "repo")?);
        let agent = self.validate(candidate, &repo, api)?;
        let rows = composer_rows(api, &candidate.pane)?;
        let text = command_text(text_of(job, "ref")?);
        let state = text_of(job, "state")?.to_string();
        let idle = |agent: &Value| -> Res<bool> {
            let status = agent.get("agent_status").and_then(Value::as_str).ok_or("'agent_status'")?;
            Ok(status == "idle" || status == "done")
        };
        let free = |rows: &Option<Vec<String>>| matches!(rows, Some(r) if r.is_empty());
        let pane = candidate.pane.as_str();
        match state.as_str() {
            "waiting" => {
                if !self.skill_available(&repo, candidate) {
                    return save(job, "failed", &format!("Skill $religar indisponível no destino {pane}"));
                }
                if !idle(&agent)? {
                    return save(job, &state, &format!("Aguardando agente ocupado · {pane}"));
                }
                if !free(&rows) {
                    return save(job, &state, &format!("Aguardando rascunho livre · {pane}"));
                }
                // Reconfere imediatamente antes da unica colagem.
                self.validate(candidate, &repo, api)?;
                if !free(&composer_rows(api, pane)?) {
                    return save(job, &state, &format!("Aguardando rascunho livre · {pane}"));
                }
                save(job, "pasting", &format!("Aguardando materialização · {pane}"))?;
                job.insert("started_at".into(), number(now()));
                put(path, &Value::Object(job.clone()))?;
                paste(api, pane, &text)?;
            }
            "pasting" => {
                if matches(&rows, &text) {
                    save(job, "materialized", &format!("Invocação visível · {pane}"))?;
                } else if matches!(&rows, Some(r) if !r.is_empty()) {
                    return save(job, "uncertain", "Entrega incerta: rascunho alterado; sem repetição");
                } else if now() - job.get("started_at").and_then(Value::as_f64).ok_or("'started_at'")? > CONFIRM_TIMEOUT {
                    return save(job, "uncertain", "Entrega incerta: materialização não confirmada; sem repetição");
                }
            }
            "materialized" => {
                if !matches(&rows, &text) {
                    return save(job, "uncertain", "Entrega incerta: rascunho alterado; sem repetição");
                }
                if !idle(&agent)? {
                    return save(job, &state, &format!("Aguardando agente ocupado · {pane}"));
                }
                self.validate(candidate, &repo, api)?;
                if !matches(&composer_rows(api, pane)?, &text) {
                    return save(job, "uncertain", "Entrega incerta antes de Enter; sem repetição");
                }
                save(job, "submitting", &format!("Aguardando consumo · {pane}"))?;
                job.insert("started_at".into(), number(now()));
                put(path, &Value::Object(job.clone()))?;
                press(api, pane, "Enter")?;
            }
            "submitting" => {
                if free(&rows) {
                    return save(job, "sent", &format!("Invocação enviada · {pane} · aguardando confirmação da skill"));
                }
                if !matches(&rows, &text) || now() - job.get("started_at").and_then(Value::as_f64).ok_or("'started_at'")? > CONFIRM_TIMEOUT {
                    return save(job, "uncertain", "Entrega incerta após Enter; sem repetição");
                }
            }
            _ => {}
        }
        Ok(job.clone())
    }
}
