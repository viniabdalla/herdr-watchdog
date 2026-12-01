//! `watchdog artifacts --repo R (--pane ID | --binding-file F)` (porta de `artifacts.main`).
//!
//! O Curador responde: a Identidade diz quem esta no pane agora (spec #66; ticket #71) e o Curador lista os
//! arquivos dessa conversa. Nenhuma sessao guardada e condicao da leitura: o arquivo de vinculo so diz
//! qual e o pane. O que o Python resolveria gravando (seguir um lider trocado) ou que so ele interpreta
//! volta como `NotMine`, sem ter escrito nada; as duas recusas de uma frase (pane sumiu, pane sem agente)
//! sao respondidas aqui, com as mesmas chamadas ao Herdr que o Python faz.
use watchdog_base::env::Env;
use watchdog_base::route::Answer;
use watchdog_identidade::roots::{lu_roots, lu_state};
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use watchdog_base::herdr::Herdr;
use watchdog_base::pyjson::{dumps, STATE};
use watchdog_identidade::link::{agent_in, known_candidate, live_binding, synthesized, LeaderError};
use watchdog_identidade::{discover, engine, pathx, Binding, Context, IdentityError};

enum Target {
    Pane(String),
    File(String),
}

/// So as formas exatas `--repo X`, `--pane X`, `--binding-file X` (e `=`), uma vez cada, e um dos dois alvos.
fn parse(argv: &[String]) -> Option<(String, Target)> {
    let (mut repo, mut pane, mut file) = (None, None, None);
    let mut i = 0;
    while i < argv.len() {
        let token = &argv[i];
        let (slot, name) = if token.starts_with("--repo") {
            (&mut repo, "--repo")
        } else if token.starts_with("--pane") {
            (&mut pane, "--pane")
        } else if token.starts_with("--binding-file") {
            (&mut file, "--binding-file")
        } else {
            return None;
        };
        let value = if token == name {
            i += 1;
            argv.get(i).filter(|v| !v.starts_with('-') && !v.is_empty())?.clone()
        } else {
            token.strip_prefix(&format!("{name}="))?.to_string()
        };
        if slot.replace(value).is_some() {
            return None;
        }
        i += 1;
    }
    match (pane, file) {
        (Some(pane), None) => Some((repo?, Target::Pane(pane))),
        (None, Some(file)) => Some((repo?, Target::File(file))),
        _ => None,
    }
}

/// Uma recusa de uma frase, igual a `Watchdog: <frase>` do Python; qualquer outro erro vai ao Python.
fn refused(error: LeaderError, err: &mut dyn Write) -> Answer {
    match error {
        LeaderError::Gone(sentence) => {
            let _ = writeln!(err, "Watchdog: {sentence}");
            Answer::Exit(1)
        }
        LeaderError::Other(_) => Answer::NotMine,
    }
}

pub fn run(argv: &[String], env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> Answer {
    if !cfg!(target_os = "linux") {
        return Answer::NotMine;
    }
    let Some((repo, target)) = parse(argv) else { return Answer::NotMine };
    let home = env.home();
    let Some(_) = engine::locate(&lu_roots(env, &home)) else { return Answer::NotMine };
    let context = Context { home: home.clone(), left_undone_state: lu_state(env, &home) };
    let herdr = Herdr::new(env.get("HERDR_BIN_PATH").unwrap_or("herdr"), None);
    let motor = engine::Engine::new(&herdr, &context);
    let repo = pathx::resolve(&PathBuf::from(repo));
    // `Session.known_candidate`: o motor que nao enxerga a conversa (ainda sem transcript) nao e erro.
    let known = |binding: &Binding| {
        let candidates = discover(&motor, &repo).map(|(found, _)| found).unwrap_or_default();
        known_candidate(&candidates, binding)
    };
    let first = match target {
        Target::Pane(pane) => {
            // `Session.for_pane`: o agente agora, o que o Herdr diz do pane, o vinculo completo do motor se houver.
            let agent = match agent_in(&herdr, &pane) {
                Ok(agent) => agent,
                Err(error) => return refused(error, err),
            };
            let Ok(binding) = synthesized(&herdr, &pane, &agent) else { return Answer::NotMine };
            known(&binding).unwrap_or(binding)
        }
        Target::File(file) => {
            // `Session.for_panel(link=True)`: o arquivo so diz qual e o pane; a conversa e a de agora.
            let Ok(raw) = std::fs::read(&file) else { return Answer::NotMine };
            let Ok(data) = serde_json::from_slice::<Value>(&raw) else { return Answer::NotMine };
            let same_repo = data.get("repo").and_then(Value::as_str).map(|r| pathx::resolve(&PathBuf::from(r))) == Some(repo.clone());
            if !same_repo || data.get("ownership").and_then(Value::as_str) == Some("released") {
                return Answer::NotMine;
            }
            let Some(stored) = data.get("binding").and_then(|b| watchdog_identidade::panel::parse_binding(b).ok()) else {
                return Answer::NotMine;
            };
            if &stored.to_json() != data.get("binding").unwrap_or(&Value::Null) {
                return Answer::NotMine;
            }
            let agent = match agent_in(&herdr, &stored.pane) {
                Ok(agent) => agent,
                Err(error) => return refused(error, err),
            };
            let live = live_binding(&stored, &agent);
            // `Session.leader()`: uma conversa nova, ou sem transcript ainda, pergunta de novo ao motor.
            if live == stored && !live.history.is_empty() { live } else { known(&live).unwrap_or(live) }
        }
    };
    // A conversa do pane e lida de novo antes e depois da listagem (`Session.leader()`); se mudou nesse meio
    // tempo, o Python decide.
    let current = std::cell::RefCell::new(first);
    let verify = || -> Result<Binding, IdentityError> {
        let previous = current.borrow().clone();
        let agent = agent_in(&herdr, &previous.pane).map_err(IdentityError::from)?;
        let mut binding = live_binding(&previous, &agent);
        if binding != previous || binding.history.is_empty() {
            binding = known(&binding).unwrap_or(binding);
        }
        *current.borrow_mut() = binding.clone();
        Ok(binding)
    };
    let Ok(result) = crate::artifacts::discover(&repo, &mut || verify()) else { return Answer::NotMine };
    let _ = writeln!(out, "{}", dumps(&result, STATE));
    Answer::Exit(0)
}
