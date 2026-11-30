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
use crate::{instructions, migrate, plans, Error, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use watchdog_base::disk::{self, py_path_str, StateRoot};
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

/// Leitura estrita de argumentos para `project-instructions` e `project-plan`. So o
/// formato comum (`--opcao valor`, sem abreviacao nem `=`) e servido aqui; ajuda,
/// erro de uso e qualquer forma incomum voltam ao Python, que as responde com o `argparse`.
struct Simple {
    values: std::collections::HashMap<&'static str, String>,
    flags: std::collections::HashSet<&'static str>,
    action: Option<String>,
}

fn simple(args: &[String], valued: &[&'static str], flags: &[&'static str], actions: &[&str]) -> Option<Simple> {
    let mut out = Simple { values: Default::default(), flags: Default::default(), action: None };
    let mut i = 0;
    while i < args.len() {
        let token = args[i].as_str();
        if let Some(name) = valued.iter().find(|n| **n == token) {
            let value = args.get(i + 1)?;
            if value.is_empty() || value.starts_with('-') || out.values.insert(name, value.clone()).is_some() {
                return None;
            }
            i += 2;
        } else if let Some(name) = flags.iter().find(|n| **n == token) {
            if !out.flags.insert(name) {
                return None;
            }
            i += 1;
        } else if !actions.is_empty() && actions.contains(&token) && out.action.is_none() {
            out.action = Some(token.to_string());
            i += 1;
        } else {
            return None;
        }
    }
    Some(out)
}

fn print_json(value: &Value) -> Vec<u8> {
    format!("{}\n", pyjson::dumps(value, pyjson::PRETTY_UTF8)).into_bytes()
}

/// `watchdog project-instructions ...` (T28). `args` vem depois do subcomando.
pub fn run_instructions(args: &[String], cwd: &Path, root: &StateRoot) -> Outcome {
    let Some(opts) = simple(args, &["--repo", "--preview-file"], &["--confirm", "--human"], &["preview", "check", "apply"]) else {
        return Outcome::Forward;
    };
    let (Some(action), Some(repo)) = (opts.action.clone(), opts.values.get("--repo")) else { return Outcome::Forward };
    let human = opts.flags.contains("--human");
    let mut stderr = String::new();
    let result: Result<Value> = (|| {
        if action == "apply" {
            let Some(file) = opts.values.get("--preview-file") else {
                return Err(Error::new("Supply the exact previously displayed --preview-file"));
            };
            let given = PathBuf::from(file);
            let full = if given.is_absolute() { given.clone() } else { cwd.join(&given) };
            let raw = disk::read_strict(&full, instructions::PREVIEW_LIMIT, false)
                .map_err(|r| Error(r.message(&given)))?
                .unwrap_or_default();
            let Ok(plan) = serde_json::from_slice::<Value>(&raw) else { return Err(Error::new("\0forward")) };
            let Some(files) = plan.get("files").and_then(Value::as_array) else {
                return Err(Error::new("Invalid instruction preview"));
            };
            for entry in files {
                let Some(map) = entry.as_object() else { return Err(Error::new("Invalid instruction preview entry")) };
                match map.get("diff") {
                    None => {}
                    Some(Value::String(diff)) => stderr.push_str(diff),
                    Some(_) => return Err(Error::new("\0forward")),
                }
            }
            instructions::apply(Path::new(repo), &plan, opts.flags.contains("--confirm"), root, cwd)
        } else {
            let project = instructions::project(Path::new(repo), cwd)?;
            if action == "check" { instructions::check(&project) } else { instructions::preview(&project).map(|p| p.value) }
        }
    })();
    match result {
        Err(e) if e.0 == "\0forward" => Outcome::Forward,
        Err(e) => done(1, "", format!("{stderr}Watchdog: {e}\n")),
        Ok(value) => {
            let stdout = if human { instructions::render_human(&value).into_bytes() } else { print_json(&value) };
            done(0, stdout, stderr)
        }
    }
}

/// `watchdog project-plan ...` (T28). `args` vem depois do subcomando.
pub fn run_plan(args: &[String], cwd: &Path) -> Outcome {
    let Some(opts) = simple(args, &["--repo", "--source", "--format", "--expected-digest"], &["--human"], &[]) else {
        return Outcome::Forward;
    };
    let (Some(repo), Some(source), Some(format)) = (opts.values.get("--repo"), opts.values.get("--source"), opts.values.get("--format"))
    else {
        return Outcome::Forward;
    };
    let result = match plans::preview(Path::new(repo), source, format, cwd) {
        Err(plans::Failure::Forward) => return Outcome::Forward,
        Err(plans::Failure::Error(e)) => Err(e),
        Ok(value) => match opts.values.get("--expected-digest") {
            Some(expected) if value["source_digest"].as_str() != Some(expected.as_str()) => Err(Error::new("Stale plan source")),
            _ => Ok(value),
        },
    };
    match result {
        Err(e) => failure(e),
        Ok(value) if opts.flags.contains("--human") => {
            done(0, format!("{}\n", value["preview"].as_str().unwrap_or("")), "")
        }
        Ok(value) => done(0, print_json(&value), ""),
    }
}
