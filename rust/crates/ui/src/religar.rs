//! `watchdog religar <ref>` (porta de `relink.main`): confirma o Religar quando o marcador volta.
//! A UI so roteia e imprime; a prova e a Identidade, o envio do comando e o Despacho (nao e daqui).
//!
//! Encaminha ao Python, sem ter escrito nada, o que o `argparse` trataria de outro jeito (outros
//! argumentos, ajuda, abreviacoes) e o motor portatil (sem Left Undone, so existe no Python).
use crate::list_status::{lu_roots, lu_state};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use watchdog_base::disk::StateRoot;
use watchdog_base::herdr::Herdr;
use watchdog_identidade::engine::{locate, Engine};
use watchdog_identidade::relink::Relink;
use watchdog_identidade::Context;

pub enum Outcome {
    Exit(i32),
    Forward,
}

/// O ambiente do processo que o Religar usa, ja interpretado.
pub struct Process {
    pub env: crate::env::Env,
    pub state_dir: Option<OsString>,
    pub xdg_state_home: Option<OsString>,
    pub home: PathBuf,
}

impl Process {
    pub fn from_env(env: &crate::Env, cwd: &Path) -> Process {
        let mut process = crate::env::Env::from_process();
        process.cwd = cwd.to_path_buf();
        Process {
            home: process.home(),
            env: process,
            state_dir: env.watchdog_state_dir.clone(),
            xdg_state_home: env.xdg_state_home.clone(),
        }
    }
}

fn reference(args: &[String]) -> Option<&String> {
    match args {
        [one] if !one.starts_with('-') => Some(one),
        _ => None,
    }
}

pub fn run(args: &[String], process: &Process) -> Outcome {
    if !cfg!(target_os = "linux") {
        return Outcome::Forward;
    }
    let Some(reference) = reference(args) else { return Outcome::Forward };
    let env = &process.env;
    let home = process.home.clone();
    if locate(&lu_roots(env, &home)).is_none() {
        return Outcome::Forward;
    }
    watchdog_base::disk::set_private_umask();
    let context = Context { home: home.clone(), left_undone_state: lu_state(env, &home) };
    let herdr = Herdr::new(env.get("HERDR_BIN_PATH").unwrap_or("herdr"), None);
    let engine = Engine::new(&herdr, &context);
    let state = StateRoot::from_env_values(process.state_dir.as_deref(), process.xdg_state_home.as_deref(), Some(home.as_os_str()));
    let sources = ["HERDR_BIN_PATH", "HERDR_SOCKET_PATH", "HERDR_SESSION"]
        .iter()
        .filter_map(|k| env.raw(k).map(|v| (k.to_string(), v.to_string())))
        .collect();
    let relink = Relink {
        state_root: state.path().to_path_buf(),
        engine: &engine,
        codex_thread_id: env.raw("CODEX_THREAD_ID").map(String::from),
        sources,
    };
    match relink.complete(reference) {
        Ok(op) => {
            let notice = op.get("notice").and_then(|v| v.as_str()).unwrap_or("");
            let _ = writeln!(std::io::stdout(), "{notice}");
            Outcome::Exit(0)
        }
        Err(message) => {
            let _ = writeln!(std::io::stderr(), "Religar: {message}");
            Outcome::Exit(1)
        }
    }
}
