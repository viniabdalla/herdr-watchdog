//! Os comandos de recuperacao do lider (`pane resume|reconcile|queue-snapshot|resolve-queue|
//! recover-notice` de `pane_delivery.py`, T31): destravam uma fila sobre os registros que o Python
//! OU o Rust gravaram (spec #49, historia 26). Cada um segura a trava do pane e nunca cola de novo.
//!
//! Nunca faz (alem do que a Entrega ja nao faz): marcar uma entrega `uncertain` como consumida sem
//! o operador, inferir recibo de um compositor vazio, retirar o aviso da trava, ou digitar no pane
//! a partir de uma decisao (so arquiva, reabre ou fecha o registro).
use crate::composer::matches;
use crate::delivery::{advance, identity, is_empty, live, oldest, rows_value, suspend, surface, agent_of};
use crate::job::*;
use crate::queue::*;
use crate::Entrega;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;
use watchdog_base::disk::resolve;
use watchdog_base::panelock::{sibling, HoldError, PaneLock};
use watchdog_base::pyjson::{dumps, PRETTY_UTF8};
use watchdog_base::pytext::strip;
use watchdog_base::sha256::sha256_hex;

fn hold(entrega: &Entrega, pane: &str, session: Option<&str>) -> Res<PaneLock> {
    match entrega.locks.hold(pane, session.filter(|s| !s.is_empty()), None) {
        Ok(guard) => Ok(guard),
        Err(HoldError::Busy) => err("Aguardando a entrega anterior ao mesmo pane"),
        Err(HoldError::Io(e)) => Err(Failure::Error(watchdog_base::disk::os_error_message(&e, None))),
    }
}

fn session_of(job: &Job) -> Option<String> {
    job.get("session").and_then(Value::as_str).map(str::to_string)
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn pinned(job: &Job) -> Vec<Value> {
    job.get("identity").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn status_of(state: &Map<String, Value>) -> Res<String> {
    Ok(str_of(state, "status")?.to_string())
}

/// `pane resume REGISTRO`: continua a etapa salva, nunca repete a colagem e nunca resolve `uncertain`.
pub fn resume(entrega: &Entrega, record: &Path) -> Res<i32> {
    let mut record = record.to_path_buf();
    let mut job = load_job(&record)?;
    loop {
        {
            let pane = text_field(&job, "pane")?;
            let guard = hold(entrega, &pane, session_of(&job).as_deref())?;
            let pending = guard.pending.clone();
            let state_path = queue_state_path(&pending);
            if state_path.exists() {
                let state = object(load(&state_path)?)?;
                if status_of(&state)? == "recovering-notice" {
                    finish_notice_recovery(&pending, &state_path, &state)?;
                }
            }
            let wait;
            if record != pending {
                let name = name_of(&pending);
                let prefix = format!("{}.queued.", name.strip_suffix(".pending.json").unwrap_or(&name));
                if record.parent() != pending.parent() || !name_of(&record).starts_with(&prefix) {
                    return err("Registro fora da trava do pane");
                }
                if !record.exists() {
                    return Ok(0);
                }
                if pending.exists() || state_path.exists() || !oldest(&record, &pending) {
                    wait = true;
                } else {
                    fs::rename(&record, &pending).map_err(|e| io(e, &record))?;
                    record = pending.clone();
                    wait = false;
                }
            } else {
                if !pending.exists() {
                    return Ok(0);
                }
                wait = false;
            }
            if !wait {
                job = load_job(&pending)?;
                let session = session_of(&job);
                let api = entrega.herdr(session.as_deref());
                return match advance(&api, &mut job, &pending, None) {
                    Ok(()) => Ok(0),
                    Err(failure) => {
                        suspend(&mut job, &pending, failure.message(), None)?;
                        Err(failure)
                    }
                };
            }
        }
        // Sem segurar a trava enquanto espera atras de outra entrega salva.
        sleep(Duration::from_millis(250));
    }
}

/// `pane reconcile REGISTRO --resolution R --evidence E`: decisao do operador, nunca consumo automatico.
pub fn reconcile(entrega: &Entrega, record: &Path, resolution: &str, evidence: &str) -> Res<i32> {
    let original = load_job(record)?;
    if strip(evidence).is_empty() {
        return err("Informe a evidência da reconciliação");
    }
    let pane = text_field(&original, "pane")?;
    let guard = hold(entrega, &pane, session_of(&original).as_deref())?;
    let pending = guard.pending.clone();
    if record != pending {
        return err("Reconcilie somente o registro pendente do pane");
    }
    let state_path = queue_state_path(&pending);
    if state_path.exists() && status_of(&object(load(&state_path)?)?)? == "recovering-notice" {
        return err("Recuperação em andamento; retome a decisão salva antes de reconciliar");
    }
    let mut job = load_job(&pending)?;
    if job != original {
        return err("O registro mudou durante a espera; releia antes de reconciliar");
    }
    if text_field(&job, "phase")? != "uncertain" {
        return err("Suspenda a entrega antes de reconciliar");
    }
    let session = session_of(&job);
    let api = entrega.herdr(session.as_deref());
    let job_pane = text_field(&job, "pane")?;
    let observed = agent_of(&api, &job_pane)?;
    let observed_identity = identity(&observed)?;
    let rows = surface(&api, &job_pane)?;
    let same = observed_identity == pinned(&job);
    match resolution {
        "materialized" => {
            if !same {
                return err("Identidade mudou; somente retirada explícita é permitida");
            }
            let text = text_field(&job, "text")?;
            if job.get("uncertain_phase").and_then(Value::as_str) != Some("pasting") || !matches(&rows, &text) {
                return err("Continuação exige o texto próprio inteiro e suspensão durante paste");
            }
        }
        "consumed" => {
            if !truthy(job.get("stall_notice")) || !same || !is_empty(&rows) {
                return err("Confirmação manual exige aviso da trava, identidade e compositor vazio");
            }
        }
        "retired" => {}
        _ => return err("Resolução desconhecida"),
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let archive = sibling(&pending, &format!(".reconciled.{nanos}.json"));
    let mut record_archive = Map::new();
    record_archive.insert("job".into(), Value::Object(job.clone()));
    record_archive.insert("resolution".into(), s(resolution));
    record_archive.insert("evidence".into(), s(evidence));
    record_archive.insert("observed_composer".into(), rows_value(&rows));
    record_archive.insert("observed_identity".into(), Value::Array(observed_identity));
    record_archive.insert("reconciled_at".into(), number(now()));
    atomic(&archive, &Value::Object(record_archive))?;
    match resolution {
        "consumed" => {
            let callback = field(&job, "on_confirm")?.as_object().cloned().ok_or_else(|| Failure::Error("'path'".into()))?;
            let path = PathBuf::from(str_of(&callback, "path")?);
            if &load(&path)? == field(&callback, "expected")? {
                atomic(&path, field(&callback, "value")?)?;
            }
            fs::remove_file(&pending).map_err(|e| io(e, &pending))?;
        }
        "retired" => {
            if truthy(job.get("stall_notice")) {
                return err("O aviso da trava exige confirmação explícita; não pode ser retirado");
            }
            // Cancelamento explicito nao e confirmacao: `on_confirm` nunca roda.
            fs::remove_file(&pending).map_err(|e| io(e, &pending))?;
        }
        _ => {
            set(&mut job, "phase", s("materialized"));
            set(&mut job, "confirmation_started_at", number(now()));
            set(&mut job, "reconciliation", s(&path_str(&archive)));
            atomic_job(&pending, &job)?;
        }
    }
    Ok(0)
}

/// `pane queue-snapshot --pane P [--session S]`: o JSON dos registros da fila travada, so leitura.
pub fn queue_snapshot(entrega: &Entrega, pane: &str, session: Option<&str>) -> Res<String> {
    let guard = hold(entrega, pane, session)?;
    let pending = guard.pending.clone();
    let state = object(load(&queue_state_path(&pending))?)?;
    let mut entries: Vec<(String, Value)> = vec![(path_str(&pending), field(&state, "front")?.clone())];
    let sources = field(&state, "queue_sources")?.as_array().cloned().unwrap_or_default();
    let queued = field(&state, "queued")?.as_array().cloned().unwrap_or_default();
    for (source, job) in sources.iter().zip(queued.iter()) {
        entries.push((source.as_str().unwrap_or_default().to_string(), job.clone()));
    }
    let mut out = vec![];
    for (source, job) in entries {
        let job = object(job)?;
        let mut item = Map::new();
        item.insert("id".into(), s(&reconciliation_id(&job, &source)));
        item.insert("job".into(), Value::Object(job));
        out.push(Value::Object(item));
    }
    Ok(dumps(&Value::Array(out), PRETTY_UTF8))
}

fn same_request(a: &Job, b: &Job) -> bool {
    ["text", "on_confirm", "identity", "enter"].iter().all(|k| a.get(*k).unwrap_or(&Value::Null) == b.get(*k).unwrap_or(&Value::Null))
}

/// `pane resolve-queue --pane P --keep IDS --evidence E`: decisao explicita do lider sobre a fila travada.
pub fn resolve_queue(entrega: &Entrega, pane: &str, keep: &[String], evidence: &str, session: Option<&str>) -> Res<i32> {
    if strip(evidence).is_empty() {
        return err("Informe a evidência da reconciliação");
    }
    let guard = hold(entrega, pane, session)?;
    let pending = guard.pending.clone();
    let state_path = queue_state_path(&pending);
    let mut state = object(load(&state_path)?)?;
    if status_of(&state)? != "confirmed" || pending.exists() {
        return err("Aguarde a confirmação do aviso ao líder");
    }
    let paths = queued_paths(&pending);
    let mut jobs = vec![object(field(&state, "front")?.clone())?];
    for path in &paths {
        jobs.push(load_job(path)?);
    }
    let mut sources = vec![path_str(&pending)];
    sources.extend(paths.iter().map(|p| path_str(p)));
    let ids: Vec<String> = jobs.iter().zip(&sources).map(|(job, source)| reconciliation_id(job, source)).collect();
    let mut snapshot = vec![reconciliation_id(&object(field(&state, "front")?.clone())?, &path_str(&pending))];
    let state_queued = field(&state, "queued")?.as_array().cloned().unwrap_or_default();
    let state_sources = field(&state, "queue_sources")?.as_array().cloned().unwrap_or_default();
    for (job, source) in state_queued.iter().zip(&state_sources) {
        snapshot.push(reconciliation_id(&object(job.clone())?, source.as_str().unwrap_or_default()));
    }
    let unique: std::collections::BTreeSet<&String> = ids.iter().collect();
    if unique.len() != ids.len() || keep.iter().any(|k| !ids.contains(k)) {
        return err("Decisão não corresponde à fila atual; releia os registros");
    }
    // So retira o que o lider viu no retrato travado; chegadas posteriores sobrevivem mesmo fora de --keep.
    let chosen: Vec<&Job> = jobs.iter().zip(&ids).filter(|(_, key)| keep.contains(key) || !snapshot.contains(key)).map(|(job, _)| job).collect();
    let selected: Vec<Job> = chosen.iter().enumerate().filter(|(i, job)| !chosen[i + 1..].iter().any(|later| same_request(later, job))).map(|(_, job)| (*job).clone()).collect();
    let api = entrega.herdr(session);
    for job in &selected {
        live(&api, pane, &pinned(job))?;
    }
    if !is_empty(&surface(&api, pane)?) {
        return err("Rascunho presente; preserve-o antes de liberar a fila");
    }
    let archive = PathBuf::from(str_of(&state, "archive")?);
    for path in &paths {
        archive_original(&archive.join(format!("decision-{}", name_of(path))), &read_text(path)?)?;
    }
    let mut decision = Map::new();
    decision.insert("evidence".into(), s(evidence));
    decision.insert("keep".into(), json!(keep));
    decision.insert("jobs".into(), Value::Array(jobs.iter().cloned().map(Value::Object).collect()));
    decision.insert("resolved_at".into(), number(now()));
    atomic(&archive.join("decision.json"), &Value::Object(decision))?;
    // Reusa os nomes da fila; retomar uma decisao parcial e idempotente (o retrato original ja foi salvo).
    set(&mut state, "status", s("resolving"));
    set(&mut state, "selected", Value::Array(selected.into_iter().map(Value::Object).collect()));
    set(&mut state, "paths", Value::Array(paths.iter().map(|p| s(&path_str(p))).collect()));
    atomic(&state_path, &Value::Object(state.clone()))?;
    finish_resolution(&pending, &state_path, &state)?;
    Ok(0)
}

/// Os argumentos de `pane recover-notice`.
pub struct NoticeRecovery<'a> {
    pub pane: &'a str,
    pub session: Option<&'a str>,
    pub incident: &'a str,
    pub action: &'a str,
    pub recovery_id: &'a str,
    pub evidence: &'a str,
    pub not_delivered: bool,
}

/// Decisao explicita de NAO entrega: nunca infere recibo de um campo vazio.
pub fn recover_notice(entrega: &Entrega, args: &NoticeRecovery) -> Res<i32> {
    if strip(args.evidence).is_empty() || strip(args.recovery_id).is_empty() {
        return err("Informe identificação e evidência da recuperação");
    }
    if !["rearm", "close"].contains(&args.action) {
        return err("Recuperação desconhecida");
    }
    let archive = resolve(Path::new(args.incident));
    let receipt_path = archive.join(format!("notice-recovery.{}.json", sha256_hex(args.recovery_id.as_bytes())));
    let mut request = Map::new();
    request.insert("pane".into(), s(args.pane));
    request.insert("session".into(), args.session.map(s).unwrap_or(Value::Null));
    request.insert("incident".into(), s(&path_str(&archive)));
    request.insert("action".into(), s(args.action));
    request.insert("recovery_id".into(), s(args.recovery_id));
    request.insert("evidence".into(), s(args.evidence));
    request.insert("not_delivered".into(), json!(args.not_delivered));
    let request = Value::Object(request);
    let guard = hold(entrega, args.pane, args.session)?;
    let pending = guard.pending.clone();
    let state_path = queue_state_path(&pending);
    let receipt = if receipt_path.exists() { Some(object(load(&receipt_path)?)?) } else { None };
    if let Some(receipt) = &receipt {
        if field(receipt, "request")? != &request {
            return err("ID de recuperação já usado por outra decisão");
        }
    }
    let state = if state_path.exists() { Some(object(load(&state_path)?)?) } else { None };
    if let Some(state) = &state {
        if status_of(state)? == "recovering-notice" {
            let recovery = object(field(state, "recovery")?.clone())?;
            if str_of(&recovery, "receipt")? != path_str(&receipt_path) {
                return err("Há outra recuperação em andamento; retome a decisão salva");
            }
            finish_notice_recovery(&pending, &state_path, state)?;
            return Ok(0);
        }
    }
    if let Some(receipt) = &receipt {
        if str_of(receipt, "status")? == "complete" {
            return Ok(0);
        }
    }
    let mut state = match state {
        Some(state) if str_of(&state, "archive")? == path_str(&archive) && status_of(&state)? == "awaiting" => state,
        _ => return err("Incidente mudou ou não aguarda recuperação; releia os registros"),
    };
    let notice = load_job(&pending)?;
    if !truthy(notice.get("stall_notice")) || text_field(&notice, "phase")? != "uncertain" {
        return err("Recuperação exige o próprio aviso suspenso");
    }
    let api = entrega.herdr(args.session);
    let agent = agent_of(&api, args.pane)?;
    let observed = identity(&agent)?;
    if observed[0].as_str() != Some(args.pane) {
        return err("Pane de destino mudou");
    }
    let rows = surface(&api, args.pane)?;
    if rows.is_none() {
        return err("Compositor não verificável; recuperação suspensa");
    }
    let same = observed == pinned(&notice);
    if args.action == "rearm" {
        if !same {
            return err("Identidade mudou; encerre documentalmente o incidente obsoleto");
        }
        if !args.not_delivered {
            return err("Confirme NÃO entrega no histórico e encerramento do paste anterior");
        }
        if matches(&rows, &text_field(&notice, "text")?) {
            return err("Aviso materializado; use a reconciliação R1, sem novo paste");
        }
    } else if same {
        return err("Encerramento documental exige identidade antiga obsoleta");
    }
    let paths = queued_paths(&pending);
    let mut jobs = vec![];
    for path in &paths {
        jobs.push(load_job(path)?);
    }
    // Fechar nunca reaponta pedidos obsoletos nem confirma seus retornos; os originais ficam arquivados.
    let (mut selected, mut retired) = (vec![], vec![]);
    if args.action == "close" {
        for job in &jobs {
            if pinned(job) == observed {
                selected.push(Value::Object(job.clone()));
            } else {
                retired.push(Value::Object(job.clone()));
            }
        }
    }
    let mut receipt = Map::new();
    if let Value::Object(request) = &request {
        receipt.insert("request".into(), Value::Object(request.clone()));
    }
    receipt.insert("status".into(), s("prepared"));
    receipt.insert("notice_serialized".into(), s(&read_text(&pending)?));
    receipt.insert("observed_identity".into(), Value::Array(observed.clone()));
    receipt.insert("observed_composer".into(), rows_value(&rows));
    receipt.insert("not_delivered".into(), json!(args.not_delivered));
    receipt.insert("retired".into(), Value::Array(retired));
    receipt.insert("prepared_at".into(), number(now()));
    let stem = name_of(&receipt_path);
    let stem = stem.strip_suffix(".json").unwrap_or(&stem).to_string();
    for path in &paths {
        archive_original(&archive.join(format!("recovery-{stem}-{}", name_of(path))), &read_text(path)?)?;
    }
    atomic(&receipt_path, &Value::Object(receipt))?;
    let mut rearmed = notice.clone();
    set(&mut rearmed, "phase", s("waiting"));
    set(&mut rearmed, "keys", json!([]));
    set(&mut rearmed, "last_progress_at", number(now()));
    for key in ["on_confirm", "confirmation_started_at", "uncertain_phase", "error", "observed_composer", "suspended_at", "last_key_at"] {
        pop(&mut rearmed, key);
    }
    let mut recovery = Map::new();
    recovery.insert("receipt".into(), s(&path_str(&receipt_path)));
    recovery.insert("action".into(), s(args.action));
    recovery.insert("notice".into(), Value::Object(rearmed));
    recovery.insert("paths".into(), Value::Array(paths.iter().map(|p| s(&path_str(p))).collect()));
    recovery.insert("selected".into(), Value::Array(selected));
    set(&mut state, "status", s("recovering-notice"));
    set(&mut state, "recovery", Value::Object(recovery));
    atomic(&state_path, &Value::Object(state.clone()))?;
    finish_notice_recovery(&pending, &state_path, &state)?;
    Ok(0)
}
