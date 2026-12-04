//! O Vinculo e o pane do lider (spec #66, "Vinculo pelo pane"; ticket #70). Espelho de
//! `watchdog_app/pane_link.py`.
//!
//! Quem estiver rodando no pane e o lider: sessao limpa, conversa reaberta ou Claude trocado por Codex
//! nao mudam o vinculo. Aqui nada prova sessao, conta, processo ou pasta; so se pergunta, na hora de
//! ler, quem esta no pane. O arquivo de estado guarda o formato que as versoes antigas gravaram, entao um
//! vinculo antigo continua valendo: o pane dele e usado.
use crate::{Binding, IdentityError};
use serde_json::Value;
use std::path::{Path, PathBuf};
use watchdog_base::{disk, herdr::{Herdr, HerdrError}, sha256::sha256_hex};

pub const HARNESSES: [&str; 2] = ["claude", "codex"];

/// O pane do lider nao existe mais ou nao tem Claude nem Codex: uma frase.
#[derive(Debug, PartialEq)]
pub enum LeaderError {
    Gone(String),
    Other(IdentityError),
}

impl From<LeaderError> for IdentityError {
    fn from(error: LeaderError) -> Self {
        match error {
            LeaderError::Gone(sentence) => IdentityError::Runtime(sentence),
            LeaderError::Other(other) => other,
        }
    }
}

fn herdr_error(error: HerdrError) -> LeaderError {
    LeaderError::Other(IdentityError::Runtime(error.to_string()))
}

pub fn gone_text(pane: &str) -> String {
    format!("O pane {pane} não existe mais.")
}

pub fn no_agent_text(pane: &str) -> String {
    format!("O pane {pane} não tem Claude nem Codex rodando.")
}

/// `pane_link.key`: o vinculo de um projeto e um pane, qualquer que seja a conversa que rode nele.
pub fn key(repo: &Path, pane: &str) -> String {
    sha256_hex(format!("pane\0{}\0{}", disk::py_path_str(repo), pane).as_bytes())
}

pub fn canonical_stem(repo: &Path, pane: &str) -> String {
    format!("pane-{}", key(repo, pane))
}

/// `pane_link.agent_in`: o agente que esta no pane agora.
pub fn agent_in(herdr: &Herdr, pane: &str) -> Result<Value, LeaderError> {
    let reply = herdr.agent_get(pane).map_err(|error| {
        let message = error.to_string().to_lowercase();
        if ["unknown pane", "not found", "no such", "not exist"].iter().any(|needle| message.contains(needle)) {
            LeaderError::Gone(gone_text(pane))
        } else {
            herdr_error(error)
        }
    })?;
    let agent = reply.get("agent").cloned().ok_or_else(|| LeaderError::Other(IdentityError::Key("agent".into())))?;
    let same_pane = agent.get("pane_id").and_then(Value::as_str).map_or(true, |id| id == pane);
    let harness = agent.get("agent").and_then(Value::as_str).unwrap_or("");
    if !same_pane || !HARNESSES.contains(&harness) {
        return Err(LeaderError::Gone(no_agent_text(pane)));
    }
    Ok(agent)
}

pub fn session_of(agent: &Value) -> String {
    agent.get("agent_session").and_then(|s| s.get("value")).and_then(Value::as_str).unwrap_or("").to_string()
}

/// `pane_link.synthesized`: um pane que o motor nao anuncia; so o que o Herdr diz dele.
pub fn synthesized(herdr: &Herdr, pane: &str, agent: &Value) -> Result<Binding, LeaderError> {
    let live = herdr.pane_get(pane).map_err(herdr_error)?;
    let live = live.get("pane").cloned().ok_or_else(|| LeaderError::Other(IdentityError::Key("pane".into())))?;
    let text = |value: &Value, name: &str| value.get(name).and_then(Value::as_str).filter(|v| !v.is_empty()).map(String::from);
    Ok(Binding {
        kind: agent.get("agent").and_then(Value::as_str).unwrap_or("").to_string(),
        session: session_of(agent),
        account: String::new(),
        pane: pane.to_string(),
        terminal: text(agent, "terminal_id").or_else(|| text(&live, "terminal_id")).unwrap_or_default(),
        workspace: text(&live, "workspace_id").or_else(|| text(agent, "workspace_id")).unwrap_or_default(),
        history: String::new(),
        pid: 0,
        started: String::new(),
    })
}

/// `pane_link.leader_binding`: o vinculo do pane agora, o completo do motor quando ele anuncia exatamente
/// um, senao o que o Herdr diz. `LeaderError::Gone` quando o pane sumiu ou nao tem Claude nem Codex.
pub fn leader_binding(herdr: &Herdr, pane: &str, candidates: &[Binding]) -> Result<Binding, LeaderError> {
    let agent = agent_in(herdr, pane)?;
    let kind = agent.get("agent").and_then(Value::as_str).unwrap_or("");
    let session = session_of(&agent);
    let same: Vec<&Binding> = candidates.iter().filter(|b| b.pane == pane && b.kind == kind && b.session == session).collect();
    match same.as_slice() {
        [one] => Ok((*one).clone()),
        _ => synthesized(herdr, pane, &agent),
    }
}

/// `pane_link.find`: o arquivo de vinculo deste projeto e pane; o canonico, senao um que uma versao antiga
/// gravou (guardado pela sessao). Devolve o nome do arquivo sem `.json`.
pub fn find_stem(root: &Path, repo: &Path, pane: &str) -> Option<String> {
    let repo_text = disk::py_path_str(repo);
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().to_str().map(String::from))
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    let mut links: Vec<(String, String)> = vec![];
    for name in names {
        let path: PathBuf = root.join(&name);
        let Ok(raw) = std::fs::read(&path) else { continue };
        let Ok(data) = serde_json::from_slice::<Value>(&raw) else { continue };
        let Some(binding) = data.get("binding").filter(|b| b.is_object()) else { continue };
        let active = data.get("ownership").map_or(true, |o| o.as_str() == Some("active"));
        let pane_of = binding.get("pane").and_then(Value::as_str).unwrap_or("");
        if data.get("repo").and_then(Value::as_str) == Some(repo_text.as_str()) && active && !pane_of.is_empty() {
            links.push((name.trim_end_matches(".json").to_string(), pane_of.to_string()));
        }
    }
    let canonical = canonical_stem(repo, pane);
    if links.iter().any(|(stem, _)| *stem == canonical) {
        return Some(canonical);
    }
    links.into_iter().find(|(_, linked)| linked == pane).map(|(stem, _)| stem)
}

/// `pane_link.live_binding`: o vinculo guardado atualizado com o agente que esta no pane agora. Outra
/// conversa nao herda o transcript da anterior: ele fica desconhecido ate o motor anuncia-lo.
pub fn live_binding(binding: &Binding, agent: &Value) -> Binding {
    let kind = agent.get("agent").and_then(Value::as_str).unwrap_or("").to_string();
    let session = session_of(agent);
    let terminal = agent.get("terminal_id").and_then(Value::as_str).unwrap_or(&binding.terminal).to_string();
    if (kind.as_str(), session.as_str(), terminal.as_str()) == (binding.kind.as_str(), binding.session.as_str(), binding.terminal.as_str()) {
        return binding.clone();
    }
    let mut live = binding.clone();
    live.terminal = terminal;
    if (kind.as_str(), session.as_str()) != (binding.kind.as_str(), binding.session.as_str()) {
        live.account = if kind == binding.kind { binding.account.clone() } else { String::new() };
        live.kind = kind;
        live.session = session;
        live.history = String::new();
    }
    live
}

/// `Session.known_candidate`: o vinculo completo do motor para exatamente este pane e esta conversa.
pub fn known_candidate(candidates: &[Binding], binding: &Binding) -> Option<Binding> {
    let same: Vec<&Binding> = candidates.iter().filter(|b| {
        (&b.kind, &b.session, &b.pane, &b.terminal) == (&binding.kind, &binding.session, &binding.pane, &binding.terminal)
    }).collect();
    match same.as_slice() {
        [one] => Some((*one).clone()),
        _ => None,
    }
}


/// Resolve a saved panel link against the pane now, without session/account proof.
/// The saved schema is read here so callers never interpret identity state.
pub fn linked_leader(file: &Path, repo: &Path, herdr: &Herdr) -> Result<Binding, IdentityError> {
    let raw = disk::read_regular(file, disk::MAX_READ).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    let data: Value = serde_json::from_slice(&raw).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    if data["repo"].as_str().map(|r| disk::resolve(Path::new(r))) != Some(disk::resolve(repo)) {
        return Err(IdentityError::Runtime("Binding belongs to another project".into()));
    }
    let binding = crate::panel::parse_binding(&data["binding"])?;
    let agent = agent_in(herdr, &binding.pane).map_err(IdentityError::from)?;
    Ok(live_binding(&binding, &agent))
}

/// Refresh a conversation against its pane, consulting the identity engine only when needed.
/// Saved session/account/process fields never gate a read (#66 stories 23–25).
pub fn refresh_leader(binding: &Binding, repo: &Path, motor: &crate::engine::Engine) -> Result<Binding, IdentityError> {
    let agent = agent_in(motor.herdr, &binding.pane).map_err(IdentityError::from)?;
    let live = live_binding(binding, &agent);
    if &live == binding && !live.history.is_empty() {
        return Ok(live);
    }
    let candidates = crate::discover(motor, repo).map(|(c, _)| c).unwrap_or_default();
    Ok(known_candidate(&candidates, &live).unwrap_or(live))
}

/// Current conversation of a panel, enriched from the read-only identity engine.
pub fn panel_leader(file: &Path, repo: &Path, motor: &crate::engine::Engine) -> Result<Binding, IdentityError> {
    let raw = disk::read_regular(file, disk::MAX_READ).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    let data: Value = serde_json::from_slice(&raw).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    if data["repo"].as_str().map(|r| disk::resolve(Path::new(r))) != Some(disk::resolve(repo)) {
        return Err(IdentityError::Runtime("Binding belongs to another project".into()));
    }
    let stored = crate::panel::parse_binding(&data["binding"])?;
    refresh_leader(&stored, repo, motor)
}

/// Workspace-local choices for the explicit leader picker (spec #66 story 20).
pub fn choices(herdr: &Herdr, workspace: &str) -> Result<Vec<Value>, IdentityError> {
    let reply = herdr.agent_list().map_err(|e| IdentityError::Runtime(e.to_string()))?;
    Ok(reply["agents"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a["workspace_id"].as_str() == Some(workspace) && HARNESSES.contains(&a["agent"].as_str().unwrap_or("")))
        .collect())
}

/// Re-read the pane now, then atomically replace only the shared link fields.
pub fn choose(file: &Path, repo: &Path, pane: &str, herdr: &Herdr, candidates: &[Binding]) -> Result<Binding, IdentityError> {
    let binding = leader_binding(herdr, pane, candidates).map_err(IdentityError::from)?;
    let _lock = disk::lock_exclusive(&file.with_extension("lock")).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    let raw = disk::read_regular(file, disk::MAX_READ).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    let mut data: Value = serde_json::from_slice(&raw).map_err(|e| IdentityError::Runtime(e.to_string()))?;
    if data["repo"].as_str().map(|r| disk::resolve(Path::new(r))) != Some(disk::resolve(repo)) {
        return Err(IdentityError::Runtime("Binding belongs to another project".into()));
    }
    data["binding"] = binding.to_json();
    data["conversation"] = herdr.pane_get(pane).map_err(|e| IdentityError::Runtime(e.to_string()))?["pane"].clone();
    crate::store::atomic(file, &data).map_err(IdentityError::Runtime)?;
    Ok(binding)
}

/// Resolve transcript details anew, never carrying a previous session's source.
pub fn complete_link(file: &Path, repo: &Path, herdr: &Herdr, context: &crate::Context) -> Result<Binding, IdentityError> {
    let live = linked_leader(file, repo, herdr)?;
    let engine = crate::engine::Engine::new(herdr, context);
    let candidates = crate::discover(&engine, repo).map(|(items, _)| items).unwrap_or_default();
    Ok(known_candidate(&candidates, &live).unwrap_or(live))
}
