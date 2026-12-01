//! Fila e continuacao em segundo plano (`watch`, `archive_legacy` de `pane_delivery.py`). Os subcomandos
//! `pane resume|queue-snapshot` estao em `recovery`; o vigia e o `__entrega-watch` do binario.
use crate::delivery::{advance, fail, Stop};
use crate::job::*;
use crate::Entrega;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};
use watchdog_base::disk::try_lock_exclusive;
use watchdog_base::panelock::{lock_path, sibling, HoldError};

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

pub(crate) fn object(value: Value) -> Res<serde_json::Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map),
        _ => err("registro invalido"),
    }
}

/// Primeira execucao depois da mudanca: registros incertos ou travados de versoes antigas vao para uma
/// pasta propria do estado, sem reenvio e sem digitar em pane algum (spec #66, "Registros antigos").
/// Um pane cuja frente e `uncertain`, um aviso de trava, ou cuja fila tem estado travado perde a fila
/// salva inteira para o arquivo; os demais registros seguem.
pub fn archive_legacy(root: &Path) -> Res<()> {
    let Ok(entries) = fs::read_dir(root) else { return Ok(()) };
    let mut keys: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".pending.json") || n.ends_with(".stalled.json"))
        .map(|n| n.split('.').next().unwrap_or_default().to_string())
        .collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        let front = root.join(format!("{key}.pending.json"));
        let stalled = root.join(format!("{key}.stalled.json"));
        let job = if front.exists() { load_job(&front).ok() } else { None };
        let legacy = stalled.exists()
            || job.as_ref().is_some_and(|j| j.get("phase").and_then(Value::as_str) == Some("uncertain") || truthy(j.get("stall_notice")));
        if !legacy {
            continue;
        }
        let Ok(Some(_guard)) = try_lock_exclusive(&lock_path(&front)) else { continue };
        let folder = root.parent().unwrap_or(Path::new(".")).join("archived-deliveries");
        if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&folder) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(io(e, &folder));
            }
        }
        let mut names = vec![front.clone(), stalled.clone(), root.join(format!("{key}.progress.json"))];
        names.extend(queued_paths(&front));
        for path in names {
            if !path.exists() {
                continue;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut target = folder.join(&name);
            let mut n = 0;
            while target.exists() {
                n += 1;
                target = folder.join(format!("{name}.{n}"));
            }
            fs::rename(&path, &target).map_err(|e| io(e, &path))?;
        }
    }
    Ok(())
}

/// Um passo do vigia, sob a trava do pane. `Ok(false)` quando nao ha mais nada a fazer.
fn tick(entrega: &Entrega, pending: &Path) -> Res<bool> {
    if !pending.exists() {
        let paths = queued_paths(pending);
        let Some(first) = paths.first() else { return Ok(false) };
        let mut front = load_job(first)?;
        set(&mut front, "last_progress_at", number(now()));
        atomic_job(first, &front)?;
        fs::rename(first, pending).map_err(|e| io(e, first))?;
    }
    for path in queued_paths(pending) {
        if let Ok(mut waiting) = load_job(&path) {
            let _ = crate::held::announce(&mut waiting, &path);
        }
    }
    if pending.exists() {
        let mut front = load_job(pending)?;
        let session = front.get("session").and_then(Value::as_str).map(str::to_string);
        let api = entrega.herdr(session.as_deref());
        match advance(&api, &mut front, pending, Some(Instant::now() + Duration::from_secs(1))) {
            Ok(()) | Err(Stop::Failure(Failure::Pending(_))) => {}
            Err(Stop::Refused(message)) => fail(&front, pending, &message, pending)?,
            Err(Stop::Failure(Failure::Error(message))) => eprintln!("Watchdog: {message}"),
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
    let _ = archive_legacy(entrega.locks.root());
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
