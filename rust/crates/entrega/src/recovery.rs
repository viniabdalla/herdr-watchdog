//! Os comandos do lider sobre uma fila salva (`pane resume|queue-snapshot` de `pane_delivery.py`):
//! retomam registros que o Python OU o Rust gravaram (spec #49, historia 26). Cada um segura a trava do
//! pane e nunca cola de novo. `reconcile`, `resolve-queue` e `recover-notice` sairam com o estado
//! incerto que eles tratavam (spec #66, "Comandos de recuperacao").
use crate::delivery::{advance, fail, oldest, Stop};
use crate::job::*;
use crate::queue::{archive_legacy, queued_paths};
use crate::Entrega;
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;
use watchdog_base::panelock::{HoldError, PaneLock};
use watchdog_base::pyjson::{dumps, PRETTY_UTF8};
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

/// `pane resume REGISTRO`: continua o registro salvo, nunca cola de novo.
pub fn resume(entrega: &Entrega, record: &Path) -> Res<i32> {
    let mut record = record.to_path_buf();
    let mut job = load_job(&record)?;
    let _ = archive_legacy(entrega.locks.root());
    loop {
        {
            let pane = text_field(&job, "pane")?;
            let guard = hold(entrega, &pane, session_of(&job).as_deref())?;
            let pending = guard.pending.clone();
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
                if pending.exists() || !oldest(&record, &pending) {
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
                    Err(Stop::Failure(failure)) => Err(failure),
                    Err(Stop::Refused(message)) => {
                        fail(&job, &pending, &message, &pending)?;
                        err(message)
                    }
                };
            }
        }
        // Sem segurar a trava enquanto espera atras de outra entrega salva.
        sleep(Duration::from_millis(250));
    }
}

/// Registros antigos nao tem ID: ele sai do conteudo, e o original nao muda.
pub(crate) fn delivery_id(job: &Map<String, Value>, source: &str) -> String {
    if let Some(id) = job.get("delivery_id").filter(|v| truthy(Some(v))).and_then(Value::as_str) {
        return id.to_string();
    }
    let digest = sha256_hex(format!("{source}\0{}", dumps(&Value::Object(job.clone()), SORTED)).as_bytes());
    format!("legacy-{}", &digest[..24])
}

/// `pane queue-snapshot --pane P [--session S]`: a entrega da frente e a fila salva atras dela, so leitura.
pub fn queue_snapshot(entrega: &Entrega, pane: &str, session: Option<&str>) -> Res<String> {
    let guard = hold(entrega, pane, session)?;
    let pending = guard.pending.clone();
    let mut paths = vec![];
    if pending.exists() {
        paths.push(pending.clone());
    }
    paths.extend(queued_paths(&pending));
    let mut out = vec![];
    for path in paths {
        let job = load_job(&path)?;
        let mut item = Map::new();
        item.insert("id".into(), s(&delivery_id(&job, &path_str(&path))));
        item.insert("job".into(), Value::Object(job));
        out.push(Value::Object(item));
    }
    Ok(dumps(&Value::Array(out), PRETTY_UTF8))
}

/// `pane discard --pane P --id ID [--session S]`: remove o registro de uma entrega aguardando ou parada.
/// O pane nunca e tocado e a proxima entrega segue. Uma entrega ja sendo enviada (texto colado, Enter ainda
/// nao visto como consumido) e recusada: apagar o registro deixaria a proxima colar em cima do texto.
pub fn discard(entrega: &Entrega, pane: &str, delivery: &str, session: Option<&str>) -> Res<String> {
    let guard = hold(entrega, pane, session)?;
    let pending = guard.pending.clone();
    let mut paths = vec![];
    if pending.exists() {
        paths.push(pending.clone());
    }
    paths.extend(queued_paths(&pending));
    for path in paths {
        let job = load_job(&path)?;
        if delivery_id(&job, &path_str(&path)) != delivery {
            continue;
        }
        if !matches!(job.get("phase").and_then(Value::as_str), Some("waiting") | Some("held")) {
            return err(format!("A entrega {delivery} já está sendo enviada; só aguardando ou parada pode ser descartada"));
        }
        fs::remove_file(&path).map_err(|e| io(e, &path))?;
        return Ok(delivery.to_string());
    }
    err(format!("Entrega {delivery} não encontrada no pane {pane}"))
}
