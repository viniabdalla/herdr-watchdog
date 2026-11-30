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

/// O que o binario deve fazer depois do roteamento.
#[derive(Debug, PartialEq, Eq)]
pub enum Routed {
    /// Ja respondido (stdout, stderr escritos): sair com este codigo.
    Handled(i32),
    /// Nao e servido aqui: repassar a invocacao inteira ao Python.
    ForwardToPython,
}

/// Subcomandos servidos por Rust. Tudo o mais e encaminhado.
pub const SERVED: [&str; 1] = ["todo"];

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
        _ => Routed::ForwardToPython,
    }
}
