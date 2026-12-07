//! O filtro por projeto, so uma vista: nunca substitui a verificacao da
//! sessao (porta de `left_undone/repository.py`). Le o banco do Left Undone
//! somente leitura e, sem registro, o `cwd` inicial gravado no transcript.
use crate::error::{os_error, IdentityError};
use crate::{pathx, sqlite, Binding, Context};
use serde_json::Value;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use watchdog_base::exec::{self, ExecError};

/// Raiz do repositorio git de `directory` (ou a propria pasta). Ambiente `GIT_*` herdado e ignorado.
pub fn project_root(directory: &Path, context: &Context) -> Result<PathBuf, IdentityError> {
    let path = pathx::resolve(&pathx::expanduser(directory, &context.home));
    if !path.is_dir() {
        return Ok(path);
    }
    let mut command = Command::new("git");
    command.env_clear();
    for (k, v) in std::env::vars_os() {
        if !k.to_string_lossy().starts_with("GIT_") {
            command.env(k, v);
        }
    }
    command.args(["-C"]).arg(&path).args(["rev-parse", "--show-toplevel"]);
    match exec::run(&mut command, Duration::from_secs(5)) {
        Ok(out) if out.code == Some(0) => {
            let top = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(pathx::resolve(Path::new(&top)))
        }
        Ok(_) => Ok(path),
        Err(ExecError::Spawn(e)) => Err(os_error(&e, "git")),
        Err(ExecError::Timeout) => Err(IdentityError::Os("Command 'git rev-parse' timed out after 5 seconds".into())),
    }
}

/// `cwd` inicial gravado para esta sessao exata no transcript (limite de 1000 linhas e 4 MiB).
pub fn session_project(binding: &Binding, context: &Context) -> Option<PathBuf> {
    let file = std::fs::File::open(&binding.history).ok()?;
    let mut reader = std::io::BufReader::new(file);
    let mut remaining: i64 = 4 * 1024 * 1024;
    for _ in 0..1000 {
        let mut line = Vec::new();
        reader.by_ref().take(remaining as u64 + 1).read_until(b'\n', &mut line).ok()?;
        remaining -= line.len() as i64;
        if line.is_empty() || remaining < 0 {
            break;
        }
        let Ok(Value::Object(row)) = serde_json::from_slice::<Value>(&line) else {
            // linha que nao e JSON, ou nao e objeto: segue; bytes invalidos encerram (como o Python)
            if std::str::from_utf8(&line).is_err() {
                return None;
            }
            continue;
        };
        let meta = if binding.kind == "codex" {
            if row.get("type").and_then(Value::as_str) != Some("session_meta") {
                continue;
            }
            match row.get("payload") {
                Some(Value::Object(meta)) if meta.get("id").and_then(Value::as_str) == Some(&binding.session) => meta.clone(),
                _ => continue,
            }
        } else {
            if row.get("sessionId").and_then(Value::as_str) != Some(&binding.session) {
                continue;
            }
            row
        };
        if let Some(cwd) = meta.get("cwd").and_then(Value::as_str) {
            if Path::new(cwd).is_absolute() {
                return project_root(Path::new(cwd), context).ok();
            }
        }
    }
    None
}

/// Registro do Left Undone (`project_sessions`), sem abrir para escrita; senao o transcript.
pub fn binding_project(binding: &Binding, context: &Context) -> Option<PathBuf> {
    let db = context.left_undone_state.join("state.db");
    if db.exists() {
        let db = pathx::resolve(&db);
        if let Some(project) = sqlite::query_text(&db, "SELECT project FROM project_sessions WHERE session=?", &binding.key()) {
            return Some(PathBuf::from(project));
        }
    }
    session_project(binding, context)
}

pub fn repository_sessions(bindings: Vec<Binding>, repository: &Path, context: &Context) -> Result<Vec<Binding>, IdentityError> {
    Ok(repository_sessions_with_paths(bindings, repository, context)?.0)
}

/// Directory identity survives bind mounts, unlike canonical path text.
pub fn same_project(left: &Path, right: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (std::fs::metadata(left), std::fs::metadata(right)) {
            return a.dev() == b.dev() && a.ino() == b.ino();
        }
    }
    pathx::resolve(left) == pathx::resolve(right)
}

pub fn repository_sessions_with_paths(
    bindings: Vec<Binding>, repository: &Path, context: &Context,
) -> Result<(Vec<Binding>, Vec<String>), IdentityError> {
    let root = project_root(repository, context)?;
    let had_candidates = !bindings.is_empty();
    let mut selected = Vec::new();
    let mut compared = Vec::new();
    for binding in bindings {
        if let Some(project) = binding_project(&binding, context) {
            compared.push(project.display().to_string());
            if same_project(&project, &root) {
                selected.push(binding);
            }
        }
    }
    let mut errors = Vec::new();
    if had_candidates && selected.is_empty() {
        let paths = if compared.is_empty() { "unknown".into() } else { compared.join(", ") };
        errors.push(format!("Project paths compared: requested {}; conversations {}.", root.display(), paths));
    }
    Ok((selected, errors))
}
