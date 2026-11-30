//! `watchdog artifacts --repo R --binding-file F` (porta de `artifacts.main`).
//!
//! A UI so roteia: a Identidade prova a conversa do painel e o Curador lista os
//! arquivos. O que o Python resolveria gravando (seguir um lider trocado, reabrir a
//! conversa em outro pane) ou que so ele interpreta volta como `Forward`, sem ter
//! escrito nada; o mesmo vale para qualquer erro, para o Python dar a resposta dele.
use crate::env::Env;
use crate::list_status::{lu_roots, lu_state, Outcome};
use std::io::Write;
use std::path::PathBuf;
use watchdog_base::herdr::Herdr;
use watchdog_base::pyjson::{dumps, STATE};
use watchdog_identidade::{engine, panel::verify_panel_binding, pathx, Context};

/// So as formas exatas `--repo X`, `--repo=X`, `--binding-file X` e `--binding-file=X`, uma vez cada.
fn parse(argv: &[String]) -> Option<(String, String)> {
    let (mut repo, mut file) = (None, None);
    let mut i = 0;
    while i < argv.len() {
        let token = &argv[i];
        let (slot, name) = if token.starts_with("--repo") { (&mut repo, "--repo") } else if token.starts_with("--binding-file") { (&mut file, "--binding-file") } else { return None };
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
    Some((repo?, file?))
}

pub fn run(argv: &[String], env: &Env, out: &mut dyn Write) -> Outcome {
    if !cfg!(target_os = "linux") {
        return Outcome::Forward;
    }
    let Some((repo, file)) = parse(argv) else { return Outcome::Forward };
    let home = env.home();
    let Some(_) = engine::locate(&lu_roots(env, &home)) else { return Outcome::Forward };
    let context = Context { home: home.clone(), left_undone_state: lu_state(env, &home) };
    let herdr = Herdr::new(env.get("HERDR_BIN_PATH").unwrap_or("herdr"), None);
    let motor = engine::Engine::new(&herdr, &context);
    let repo = pathx::resolve(&PathBuf::from(repo));
    let file = PathBuf::from(file);
    let verify = || verify_panel_binding(&file, &repo, &motor);
    // O Python prova a conversa tres vezes (abrir a sessao, comecar e terminar a listagem); o Herdr ve o mesmo.
    if verify().is_err() {
        return Outcome::Forward;
    }
    let Ok(result) = watchdog_curador::artifacts::discover(&repo, &mut || verify()) else { return Outcome::Forward };
    let _ = writeln!(out, "{}", dumps(&result, STATE));
    Outcome::Exit(0)
}
