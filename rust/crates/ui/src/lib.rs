//! Gaveta `ui` (DRAWERS.md, secao 2, L4): o comando `watchdog` e, enquanto o
//! port nao termina, a decisao de qual subcomando e servido por Rust e qual e
//! encaminhado ao Python (estrangulamento; some quando o port acabar).
//!
//! Nunca faz: editar o TODO.md, digitar num pane ou decidir uma regra; so
//! roteia. Cada subcomando portado entra na tabela de `route`.
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use watchdog_todo::cli::Outcome;

pub mod env;
pub mod list_status;

/// O que o binario deve fazer depois do roteamento.
#[derive(Debug, PartialEq, Eq)]
pub enum Routed {
    /// Ja respondido (stdout, stderr escritos): sair com este codigo.
    Handled(i32),
    /// Nao e servido aqui: repassar a invocacao inteira ao Python.
    ForwardToPython,
}

/// Subcomandos servidos por Rust. Tudo o mais e encaminhado.
pub const SERVED: [&str; 5] = ["todo", "project-instructions", "project-plan", "list", "status"];

/// Valores de ambiente que o roteamento precisa; quem chama le o ambiente (a Base nao o le por ninguem).
#[derive(Default, Clone, Debug)]
pub struct Env {
    pub columns: Option<String>,
    pub watchdog_state_dir: Option<OsString>,
    pub xdg_state_home: Option<OsString>,
    pub home: Option<OsString>,
}

fn answered(outcome: Outcome) -> Routed {
    match outcome {
        Outcome::Forward => Routed::ForwardToPython,
        Outcome::Done { code, stdout, stderr } => {
            let _ = std::io::stdout().write_all(&stdout);
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().write_all(&stderr);
            Routed::Handled(code)
        }
    }
}

/// Roteamento com o ambiente completo (`project-instructions` grava na pasta de estado em conflito).
pub fn route_env(args: &[OsString], prog: &str, env: &Env, cwd: &Path) -> Routed {
    let Some(strings) = args.iter().map(|a| a.to_str().map(str::to_string)).collect::<Option<Vec<String>>>() else {
        return Routed::ForwardToPython;
    };
    match strings.first().map(String::as_str) {
        Some("project-instructions") => {
            watchdog_base::disk::set_private_umask();
            let root = watchdog_base::disk::StateRoot::from_env_values(
                env.watchdog_state_dir.as_deref(),
                env.xdg_state_home.as_deref(),
                env.home.as_deref(),
            );
            answered(watchdog_todo::cli::run_instructions(&strings[1..], cwd, &root))
        }
        Some("project-plan") => {
            watchdog_base::disk::set_private_umask();
            answered(watchdog_todo::cli::run_plan(&strings[1..], cwd))
        }
        _ => route(args, prog, env.columns.as_deref(), cwd),
    }
}

pub fn route(args: &[OsString], prog: &str, columns_env: Option<&str>, cwd: &Path) -> Routed {
    // Argumento que nao e UTF-8: o Python o le por substituicao; deixe com ele.
    let Some(strings) = args.iter().map(|a| a.to_str().map(str::to_string)).collect::<Option<Vec<String>>>() else {
        return Routed::ForwardToPython;
    };
    match strings.first().map(String::as_str) {
        Some("todo") => {
            watchdog_base::disk::set_private_umask();
            match watchdog_todo::cli::run(&strings[1..], prog, columns_env, cwd) {
                Outcome::Forward => Routed::ForwardToPython,
                Outcome::Done { code, stdout, stderr } => {
                    let _ = std::io::stdout().write_all(&stdout);
                    let _ = std::io::stdout().flush();
                    let _ = std::io::stderr().write_all(&stderr);
                    Routed::Handled(code)
                }
            }
        }
        _ => {
            // `list` e `status` (T29), tambem com opcoes antes do comando; o que o `argparse` trata fica com o Python.
            let environment = env::Env::from_process();
            let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
            match list_status::run(&strings, &environment, &mut out, &mut err) {
                list_status::Outcome::Exit(code) => {
                    let _ = out.flush();
                    Routed::Handled(code)
                }
                list_status::Outcome::Forward => Routed::ForwardToPython,
            }
        }
    }
}
