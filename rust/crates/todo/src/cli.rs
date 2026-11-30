//! `watchdog todo`: ler, validar e renderizar a migracao (T27).
//!
//! Servido aqui: `validate` e `render`, e tambem toda a leitura de argumentos
//! (ajuda, erros de uso, codigo 2).
//!
//! Encaminhado ao Python (`Outcome::Forward`), porque so o registro de
//! execucoes da geracao 1 sabe responder, e esta gaveta nunca o abre:
//!  - `preview`: a lista `blocked_runs` da proposta vem desse registro;
//!  - `apply`: recusa a migracao enquanto houver execucoes inacabadas;
//!  - `render` quando o arquivo da proposta nao e JSON valido para o Rust
//!    (a mensagem de erro de analise e a do `json` do Python).
use crate::args::{parse, ParseOutcome, Parsed};
use crate::snapshot::Snapshot;
use crate::{migrate, Error, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use watchdog_base::disk::{self, py_path_str};
use watchdog_base::pyjson;
use watchdog_base::pytext::decode_utf8;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Resposta pronta: o chamador escreve e sai com o codigo.
    Done { code: i32, stdout: Vec<u8>, stderr: Vec<u8> },
    /// Este caminho precisa do Python: repassar a invocacao inteira.
    Forward,
}

fn done(code: i32, stdout: impl Into<Vec<u8>>, stderr: impl Into<Vec<u8>>) -> Outcome {
    Outcome::Done { code, stdout: stdout.into(), stderr: stderr.into() }
}

fn failure(error: Error) -> Outcome {
    done(1, "", format!("Watchdog: {error}\n"))
}

pub fn describe(snapshot: &Snapshot) -> Value {
    let open = snapshot.tasks.iter().filter(|t| !t.done).count();
    let done = snapshot.tasks.iter().filter(|t| t.done).count();
    json!({
        "repo": py_path_str(&snapshot.repo),
        "format_version": snapshot.format_version,
        "digest": snapshot.digest,
        "tasks": snapshot.tasks.len(),
        "open": open,
        "done": done,
        "historical": snapshot.tasks.iter().filter(|t| t.historical).count(),
    })
}

/// `args` sao os argumentos depois de `todo`; `cwd` e o diretorio atual.
pub fn run(args: &[String], prog: &str, columns_env: Option<&str>, cwd: &Path) -> Outcome {
    let parsed = match parse(args, prog, columns_env) {
        ParseOutcome::Help(text) => return done(0, text, ""),
        ParseOutcome::Error(text) => return done(2, "", text),
        ParseOutcome::Parsed(p) => p,
    };
    match parsed.action.as_str() {
        "preview" | "apply" => Outcome::Forward,
        _ => serve(&parsed, cwd).unwrap_or_else(failure),
    }
}

fn serve(parsed: &Parsed, cwd: &Path) -> Result<Outcome> {
    let repo = match &parsed.repo {
        Some(r) => PathBuf::from(r),
        None => cwd.to_path_buf(),
    };
    let snapshot = Snapshot::read(&repo)?;
    if parsed.action == "validate" {
        let text = pyjson::dumps(&describe(&snapshot), pyjson::PRETTY_UTF8);
        return Ok(done(0, format!("{text}\n"), ""));
    }
    let Some(proposal_arg) = &parsed.proposal else {
        return Err(Error::new("--proposal é obrigatório para render/apply"));
    };
    let proposal_path = PathBuf::from(proposal_arg);
    let full = if proposal_path.is_absolute() { proposal_path.clone() } else { cwd.join(&proposal_path) };
    let shown = py_path_str(&proposal_path);
    let bytes = disk::read_regular(&full, disk::MAX_READ).map_err(|e| Error::os(&e, Some(Path::new(&shown))))?;
    let text = decode_utf8(&bytes).map_err(Error)?;
    let Ok(proposal) = serde_json::from_str::<Value>(text) else {
        return Ok(Outcome::Forward);
    };
    let raw = migrate::render(&snapshot, &proposal)?;
    Ok(done(0, raw, ""))
}
