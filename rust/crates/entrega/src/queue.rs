//! Fila, travada e continuacao em segundo plano (`watch`, `check_stalled`, `finish_resolution`,
//! `finish_notice_recovery` de `pane_delivery.py`). Os subcomandos `pane resume|reconcile|
//! queue-snapshot|resolve-queue|recover-notice` sao o T31 e continuam no Python; os registros que
//! eles criam e que o vigia termina estao aqui.
use crate::delivery::{advance, suspend};
use crate::job::*;
use crate::Entrega;
use serde_json::{json, Map, Value};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};
use watchdog_base::disk::uuid4_hex;
use watchdog_base::panelock::{sibling, HoldError};
use watchdog_base::pyjson::dumps;
use watchdog_base::pytext;
use watchdog_base::sha256::sha256_hex;

pub const STALL_TIMEOUT: f64 = 120.0;

pub fn queue_state_path(pending: &Path) -> PathBuf {
    sibling(pending, ".stalled.json")
}

/// `pending.parent.glob(key + '.queued.*.json')`, ordenado.
pub fn queued_paths(pending: &Path) -> Vec<PathBuf> {
    let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let prefix = format!("{}.queued.", name.strip_suffix(".pending.json").unwrap_or(&name));
    let mut found: Vec<PathBuf> = match fs::read_dir(pending.parent().unwrap_or(Path::new("."))) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with(&prefix) && n.ends_with(".json") && n.len() >= prefix.len() + 5
            })
            .map(|e| e.path())
            .collect(),
        Err(_) => vec![],
    };
    found.sort();
    found
}

pub(crate) fn object(value: Value) -> Res<Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map),
        _ => err("registro invalido"),
    }
}

/// `archive_original`: grava, fsync, 0600 e troca, sem fsync da pasta.
pub(crate) fn archive_original(path: &Path, raw: &str) -> Res<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => name,
    };
    let temporary = path.with_file_name(format!("{stem}.original.tmp"));
    let write = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary)?;
        file.write_all(raw.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
        fs::rename(&temporary, path)
    })();
    write.map_err(|e| io(e, path))
}

/// Ids de registros antigos ficam na visao de decisao; o original nao muda.
pub(crate) fn reconciliation_id(job: &Map<String, Value>, source: &str) -> String {
    if let Some(id) = job.get("delivery_id").filter(|v| truthy(Some(v))).and_then(Value::as_str) {
        return id.to_string();
    }
    let digest = sha256_hex(format!("{source}\0{}", dumps(&Value::Object(job.clone()), SORTED)).as_bytes());
    format!("legacy-{}", &digest[..24])
}

pub(crate) fn mkdir_archive(path: &Path) -> Res<()> {
    match std::fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        Err(e) => Err(io(e, path)),
    }
}

pub(crate) fn str_of<'a>(map: &'a Map<String, Value>, key: &str) -> Res<&'a str> {
    Ok(field(map, key)?.as_str().unwrap_or_default())
}

pub(crate) fn with_status(state: &Map<String, Value>, status: &str) -> Value {
    let mut copy = state.clone();
    set(&mut copy, "status", s(status));
    Value::Object(copy)
}

/// Sob a trava do pane. Grava a intencao antes de trocar a frente da fila.
fn check_stalled(pending: &Path) -> Res<()> {
    if sibling(pending, ".relink.json").exists() {
        return Ok(());
    }
    let state_path = queue_state_path(pending);
    let state: Map<String, Value>;
    if state_path.exists() {
        let loaded = object(load(&state_path)?)?;
        if str_of(&loaded, "status")? != "prepared" {
            return Ok(());
        }
        state = loaded;
    } else {
        if !pending.exists() {
            return Ok(());
        }
        let job = object(load(pending)?)?;
        if truthy(job.get("stall_notice")) {
            return Ok(()); // sem escalonamento recursivo
        }
        let now = now();
        let progress_at = match job.get("last_progress_at").filter(|v| !v.is_null()) {
            Some(v) => v.as_f64().unwrap_or(0.0),
            None => {
                // Registros antigos nao tem horario: observados num arquivo ao lado.
                let observed_path = sibling(pending, ".progress.json");
                let fingerprint = reconciliation_id(&job, &path_str(pending));
                let observed = if observed_path.exists() { object(load(&observed_path)?)? } else { Map::new() };
                if observed.get("fingerprint").and_then(Value::as_str) != Some(fingerprint.as_str()) {
                    atomic(&observed_path, &json!({"fingerprint": fingerprint, "at": number(now)}))?;
                    return Ok(());
                }
                field(&observed, "at")?.as_f64().unwrap_or(0.0)
            }
        };
        let elapsed = now - progress_at;
        if elapsed <= STALL_TIMEOUT {
            return Ok(());
        }
        let sources = queued_paths(pending);
        let mut queued = vec![];
        for path in &sources {
            queued.push(object(load(path)?)?);
        }
        let summary = |item: &Map<String, Value>| -> Res<String> {
            let joined = str_of(item, "text")?.split(pytext::is_space).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
            Ok(joined.chars().take(180).collect())
        };
        let behind = if queued.is_empty() {
            "nenhuma entrega".to_string()
        } else {
            queued.iter().map(&summary).collect::<Res<Vec<_>>>()?.join("; ")
        };
        let text = format!(
            "Fila travada no seu pane {}: a entrega da frente ({}) está parada há {} s. Atrás dela: {}. Siga \"Fila travada\" no padrão do dispatch e me diga o que precisa da atenção do Vini.",
            str_of(&job, "pane")?,
            summary(&job)?,
            elapsed as i64,
            behind
        );
        let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let archive = pending.with_file_name(format!("{}.stalled.{}", name.strip_suffix(".pending.json").unwrap_or(&name), uuid4_hex()));
        let mut notice = Map::new();
        notice.insert("version".into(), json!(1));
        notice.insert("delivery_id".into(), s(&uuid4_hex()));
        notice.insert("pane".into(), field(&job, "pane")?.clone());
        notice.insert("session".into(), field(&job, "session")?.clone());
        notice.insert("identity".into(), field(&job, "identity")?.clone());
        notice.insert("text".into(), s(&text));
        notice.insert("phase".into(), s("waiting"));
        notice.insert("enter".into(), s("Enter"));
        notice.insert("stall_notice".into(), json!(true));
        notice.insert("last_progress_at".into(), number(now));
        let mut built = Map::new();
        built.insert("status".into(), s("prepared"));
        built.insert("archive".into(), s(&path_str(&archive)));
        built.insert("front".into(), Value::Object(job));
        built.insert("queued".into(), Value::Array(queued.into_iter().map(Value::Object).collect()));
        built.insert("queue_sources".into(), Value::Array(sources.iter().map(|p| s(&path_str(p))).collect()));
        built.insert("front_serialized".into(), s(&read_text(pending)?));
        let mut serialized = vec![];
        for path in &sources {
            serialized.push(s(&read_text(path)?));
        }
        built.insert("queue_serialized".into(), Value::Array(serialized));
        built.insert("notice".into(), Value::Object(notice));
        atomic(&state_path, &Value::Object(built.clone()))?;
        state = built;
    }
    let archive = PathBuf::from(str_of(&state, "archive")?);
    mkdir_archive(&archive)?;
    archive_original(&archive.join("front.json"), str_of(&state, "front_serialized")?)?;
    for (i, raw) in field(&state, "queue_serialized")?.as_array().cloned().unwrap_or_default().iter().enumerate() {
        archive_original(&archive.join(format!("queued-{i:08}.json")), raw.as_str().unwrap_or_default())?;
    }
    atomic(&archive.join("queue.json"), field(&state, "queued")?)?;
    // "prepared" e um registro de intencao recuperavel, protegido pela mesma trava.
    let awaiting = with_status(&state, "awaiting");
    let confirmed = with_status(&state, "confirmed");
    let mut notice = object(field(&state, "notice")?.clone())?;
    set(&mut notice, "on_confirm", json!({"path": path_str(&state_path), "expected": awaiting, "value": confirmed}));
    atomic(pending, &Value::Object(notice))?;
    atomic(&state_path, &awaiting)
}

pub(crate) fn finish_resolution(pending: &Path, state_path: &Path, state: &Map<String, Value>) -> Res<()> {
    for path in field(state, "paths")?.as_array().cloned().unwrap_or_default() {
        let _ = fs::remove_file(path.as_str().unwrap_or_default());
    }
    let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let prefix = name.strip_suffix(".pending.json").unwrap_or(&name).to_string();
    for (i, job) in field(state, "selected")?.as_array().cloned().unwrap_or_default().into_iter().enumerate() {
        let mut job = object(job)?;
        set(&mut job, "phase", s("waiting"));
        set(&mut job, "keys", json!([]));
        set(&mut job, "last_progress_at", number(now()));
        for key in ["confirmation_started_at", "uncertain_phase", "error", "observed_composer", "suspended_at"] {
            pop(&mut job, key);
        }
        atomic_job(&pending.with_file_name(format!("{prefix}.queued.0000000000000000000.recovered.{i:08}.json")), &job)?;
    }
    fs::remove_file(state_path).map_err(|e| io(e, state_path))
}

/// Sob a trava: conclui uma decisao duravel antes de qualquer entrada no pane.
pub(crate) fn finish_notice_recovery(pending: &Path, state_path: &Path, state: &Map<String, Value>) -> Res<()> {
    let plan = object(field(state, "recovery")?.clone())?;
    let receipt_path = PathBuf::from(str_of(&plan, "receipt")?);
    let receipt = object(load(&receipt_path)?)?;
    let complete = |mut receipt: Map<String, Value>| {
        set(&mut receipt, "status", s("complete"));
        set(&mut receipt, "completed_at", number(now()));
        Value::Object(receipt)
    };
    if str_of(&plan, "action")? == "rearm" {
        let mut awaiting = state.clone();
        set(&mut awaiting, "status", s("awaiting"));
        pop(&mut awaiting, "recovery");
        let mut recoveries = awaiting.get("notice_recoveries").and_then(Value::as_array).cloned().unwrap_or_default();
        recoveries.push(s(&path_str(&receipt_path)));
        set(&mut awaiting, "notice_recoveries", Value::Array(recoveries));
        let confirmed = with_status(&awaiting, "confirmed");
        let mut notice = object(field(&plan, "notice")?.clone())?;
        set(&mut notice, "on_confirm", json!({"path": path_str(state_path), "expected": Value::Object(awaiting.clone()), "value": confirmed}));
        atomic(pending, &Value::Object(notice))?;
        // Interrompido aqui, o marcador "recovering" bloqueia todo escritor do pane.
        atomic(&receipt_path, &complete(receipt))?;
        atomic(state_path, &Value::Object(awaiting))
    } else {
        // Nenhuma tecla, colagem ou retorno: cancelamento, nao recibo de entrega.
        let _ = fs::remove_file(pending);
        atomic(&receipt_path, &complete(receipt))?;
        let mut merged = state.clone();
        set(&mut merged, "paths", field(&plan, "paths")?.clone());
        set(&mut merged, "selected", field(&plan, "selected")?.clone());
        finish_resolution(pending, state_path, &merged)
    }
}

/// Um passo do vigia, sob a trava do pane. `Ok(false)` quando nao ha mais nada a fazer.
fn tick(entrega: &Entrega, pending: &Path) -> Res<bool> {
    let state_path = queue_state_path(pending);
    if state_path.exists() {
        let state = object(load(&state_path)?)?;
        match str_of(&state, "status")? {
            "resolving" => finish_resolution(pending, &state_path, &state)?,
            "recovering-notice" => finish_notice_recovery(pending, &state_path, &state)?,
            _ => {}
        }
    }
    check_stalled(pending)?;
    if !pending.exists() && !state_path.exists() {
        let paths = queued_paths(pending);
        let Some(first) = paths.first() else { return Ok(false) };
        let mut front = load_job(first)?;
        set(&mut front, "last_progress_at", number(now()));
        atomic_job(first, &front)?;
        fs::rename(first, pending).map_err(|e| io(e, first))?;
    }
    if pending.exists() {
        let mut front = load_job(pending)?;
        if front.get("phase").and_then(Value::as_str) != Some("uncertain") {
            let session = front.get("session").and_then(Value::as_str).map(str::to_string);
            let api = entrega.herdr(session.as_deref());
            match advance(&api, &mut front, pending, Some(Instant::now() + Duration::from_secs(1))) {
                Ok(()) | Err(Failure::Pending(_)) => {}
                Err(Failure::Error(message)) => suspend(&mut front, pending, &message, None)?,
            }
        }
    }
    Ok(true)
}

/// Vigia duravel do pane: a incerteza nao mata o unico processo que espera. Retorna o codigo de saida.
pub fn watch(entrega: &Entrega, record: &Path) -> i32 {
    let job = match load_job(record) {
        Ok(j) => j,
        Err(Failure::Error(m)) if m.starts_with("[Errno 2]") => return 0,
        Err(e) => {
            eprintln!("Watchdog: {}", e.message());
            return 1;
        }
    };
    let (pane, session) = match (text_field(&job, "pane"), job.get("session").and_then(Value::as_str)) {
        (Ok(p), s) => (p, s.map(str::to_string)),
        (Err(e), _) => {
            eprintln!("Watchdog: {}", e.message());
            return 1;
        }
    };
    loop {
        match entrega.locks.hold(&pane, session.as_deref(), None) {
            Ok(guard) => {
                let step = tick(entrega, &guard.pending);
                drop(guard);
                match step {
                    Ok(true) => {}
                    Ok(false) => return 0,
                    Err(e) => {
                        eprintln!("Watchdog: {}", e.message());
                        return 1;
                    }
                }
            }
            Err(HoldError::Busy) => {}
            Err(HoldError::Io(e)) => {
                eprintln!("Watchdog: {}", watchdog_base::disk::os_error_message(&e, None));
                return 1;
            }
        }
        sleep(Duration::from_millis(250));
    }
}
