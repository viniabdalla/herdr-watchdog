//! `watchdog religar <ref>` (porta de `relink.main`): confirma o Religar quando o marcador volta.
//! O Despacho imprime; a prova e a Identidade, o envio do comando e o Despacho (`relink`).
//!
//! Responde `NotMine`, sem ter escrito nada, ao que o `argparse` trataria de outro jeito (outros
//! argumentos, ajuda, abreviacoes) e o motor portatil (sem Left Undone, so existe no Python).
use std::ffi::OsStr;
use std::io::Write;
use watchdog_base::disk::StateRoot;
use watchdog_base::herdr::Herdr;
use watchdog_base::process::Process;
use watchdog_base::route::Answer;
use watchdog_identidade::engine::{locate, Engine};
use watchdog_identidade::relink::Relink;
use watchdog_identidade::roots::{lu_roots, lu_state};
use watchdog_identidade::Context;

fn reference(args: &[String]) -> Option<&String> {
    match args {
        [one] if !one.starts_with('-') => Some(one),
        _ => None,
    }
}

pub fn run(args: &[String], process: &Process) -> Answer {
    if !cfg!(target_os = "linux") {
        return Answer::NotMine;
    }
    let Some(reference) = reference(args) else { return Answer::NotMine };
    let env = &process.env;
    let home = env.home();
    if locate(&lu_roots(env, &home)).is_none() {
        return Answer::NotMine;
    }
    watchdog_base::disk::set_private_umask();
    let context = Context { home: home.clone(), left_undone_state: lu_state(env, &home) };
    let herdr = Herdr::new(env.get("HERDR_BIN_PATH").unwrap_or("herdr"), None);
    let engine = Engine::new(&herdr, &context);
    // O Religar sempre usou o HOME interpretado (`/` quando ausente) para a pasta de estado.
    let state = StateRoot::from_env_values(env.raw("WATCHDOG_STATE_DIR").map(OsStr::new), env.raw("XDG_STATE_HOME").map(OsStr::new), Some(home.as_os_str()));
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
            Answer::Exit(0)
        }
        Err(message) => {
            let _ = writeln!(std::io::stderr(), "Religar: {message}");
            Answer::Exit(1)
        }
    }
}
