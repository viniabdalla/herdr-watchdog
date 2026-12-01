//! A conversa de um painel, provada de novo a cada uso (porta do caminho feliz de
//! `Session.for_panel` e `Session.verify`, `actions.py`).
//!
//! So le: o arquivo de vinculo, o Herdr e o registro do Left Undone. Tudo o que o
//! Python resolveria gravando (seguir um lider que foi trocado, reabrir a mesma
//! conversa em outro pane) volta como erro, e quem chama encaminha ao Python.
use crate::{engine::Engine, error::{os_error, runtime, IdentityError}, pathx, repository, verify, Binding};
use serde_json::Value;
use std::path::Path;

fn field<'a>(object: &'a Value, name: &str) -> Result<&'a Value, IdentityError> {
    object.get(name).ok_or_else(|| IdentityError::Key(name.to_string()))
}

fn text(object: &Value, name: &str) -> Result<String, IdentityError> {
    field(object, name)?.as_str().map(str::to_string).ok_or_else(|| runtime(format!("binding field {name} is not text")))
}

/// `Binding(**data['binding'])`: exatamente os nove campos, com os tipos do Python.
pub fn parse_binding(value: &Value) -> Result<Binding, IdentityError> {
    let object = value.as_object().ok_or_else(|| runtime("binding is not an object"))?;
    if object.len() != 9 {
        return Err(IdentityError::Unsupported("binding with unexpected fields"));
    }
    Ok(Binding {
        kind: text(value, "kind")?, session: text(value, "session")?, account: text(value, "account")?,
        pane: text(value, "pane")?, terminal: text(value, "terminal")?, workspace: text(value, "workspace")?,
        history: text(value, "history")?,
        pid: field(value, "pid")?.as_i64().ok_or_else(|| runtime("binding pid is not an integer"))?,
        started: text(value, "started")?,
    })
}

/// A conversa do arquivo de vinculo do painel, ainda viva e ainda deste projeto.
/// Qualquer desvio do caminho simples (posse liberada ou em transferencia, vinculo
/// reaberto em outro pane, identidade que mudou) e erro: nada foi gravado.
pub fn verify_panel_binding(file: &Path, repo: &Path, engine: &Engine) -> Result<Binding, IdentityError> {
    let name = file.to_string_lossy().into_owned();
    let raw = std::fs::read(file).map_err(|e| os_error(&e, &name))?;
    let data: Value = serde_json::from_slice(&raw).map_err(|e| runtime(e.to_string()))?;
    let same_repo = pathx::resolve(Path::new(text(&data, "repo")?.as_str())) == pathx::resolve(repo);
    if !same_repo {
        return Err(runtime("Binding belongs to another project"));
    }
    if matches!(data.get("ownership").and_then(Value::as_str), Some("released" | "transferring")) {
        return Err(IdentityError::Unsupported("released or transferring panel ownership"));
    }
    let stored = field(&data, "binding")?;
    let binding = parse_binding(stored)?;
    if &binding.to_json() != stored {
        return Err(IdentityError::Unsupported("binding stored with other types"));
    }
    verify(engine, &binding)?;
    let project = repository::binding_project(&binding, engine.context)
        .map(|p| pathx::resolve(&p));
    if project.as_deref() != Some(pathx::resolve(repo).as_path()) {
        return Err(runtime("Conversation project association changed; reopen Watchdog"));
    }
    Ok(binding)
}
