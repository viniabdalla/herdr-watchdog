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

pub mod artifacts;
pub mod env;
pub mod launcher;
pub mod layouts;
pub mod list_status;
pub mod pane_recovery;
pub mod picker;
pub mod religar;

/// O que o binario deve fazer depois do roteamento.
#[derive(Debug, PartialEq, Eq)]
pub enum Routed {
    /// Ja respondido (stdout, stderr escritos): sair com este codigo.
    Handled(i32),
    /// Nao e servido aqui: repassar a invocacao inteira ao Python.
    ForwardToPython,
}

/// Subcomandos servidos por Rust. Tudo o mais e encaminhado.
pub const SERVED: [&str; 13] = ["todo", "project-instructions", "project-plan", "list", "status", "aviso", "pane", "artifacts", "kit", "religar", "open", "layout", "pick"];

/// Subcomando escondido: o vigia em segundo plano da Entrega (o binario se reinvoca com ele).
pub const HIDDEN: [&str; 1] = [watchdog_entrega::WATCH_COMMAND];

/// Valores de ambiente que o roteamento precisa; quem chama le o ambiente (a Base nao o le por ninguem).
#[derive(Default, Clone, Debug)]
pub struct Env {
    pub columns: Option<String>,
    pub watchdog_state_dir: Option<OsString>,
    pub xdg_state_home: Option<OsString>,
    pub home: Option<OsString>,
    /// `HERDR_BIN_PATH` (padrao `herdr`) e `HERDR_SOCKET_PATH`, para a Entrega.
    pub herdr_bin: Option<OsString>,
    pub herdr_socket_path: Option<OsString>,
    /// Este executavel, para reinvocar o vigia em segundo plano.
    pub exe: Option<std::path::PathBuf>,
    /// Raiz do Watchdog Python (a pasta com `watchdog` e `watchdog_app/`), resolvida; sem ela o lancador fica com o Python.
    pub root: Option<std::path::PathBuf>,
    /// Interpretador que os paineis usam (`WATCHDOG_PYTHON`, senao `python3` achado no PATH).
    pub python: Option<String>,
}

impl Env {
    fn entrega(&self) -> watchdog_entrega::Entrega {
        watchdog_entrega::Entrega {
            locks: watchdog_base::panelock::PaneLocks::from_env_values(self.xdg_state_home.as_deref(), self.home.as_deref(), self.herdr_socket_path.as_deref()),
            herdr_bin: self.herdr_bin.clone().unwrap_or_else(|| OsString::from("herdr")),
            watcher: self.exe.clone().map(|program| watchdog_entrega::Watcher { program, prefix: vec![OsString::from(watchdog_entrega::WATCH_COMMAND)] }),
        }
    }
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
        Some("aviso") => match watchdog_despacho::aviso::parse(&strings[1..]) {
            // Forma canonica: o Despacho marca o registro e a Entrega entrega (T30).
            Some(aviso) => {
                watchdog_base::disk::set_private_umask();
                let code = watchdog_despacho::aviso::run(&env.entrega(), cwd, &aviso, &watchdog_entrega::SendOptions::default(), &mut std::io::stderr());
                Routed::Handled(code)
            }
            // Erro de uso, ajuda ou grafia que so o `argparse` decide: nada foi feito, o Python responde.
            None => Routed::ForwardToPython,
        },
        Some("religar") => match religar::run(&strings[1..], &religar::Process::from_env(env, cwd)) {
            religar::Outcome::Exit(code) => Routed::Handled(code),
            religar::Outcome::Forward => Routed::ForwardToPython,
        },
        // `pane <recuperacao>` (T31): so a forma canonica; o resto (papeis de painel, erro de uso) e do Python.
        Some("pane") => match pane_recovery::parse(&strings[1..]) {
            Some(command) => {
                watchdog_base::disk::set_private_umask();
                let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
                let code = pane_recovery::run(&env.entrega(), &command, &mut out, &mut err);
                let _ = out.flush();
                Routed::Handled(code)
            }
            None => Routed::ForwardToPython,
        },
        Some("artifacts") => {
            let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
            match artifacts::run(&strings[1..], &env::Env::from_process(), &mut out, &mut err) {
                list_status::Outcome::Exit(code) => {
                    let _ = out.flush();
                    Routed::Handled(code)
                }
                list_status::Outcome::Forward => Routed::ForwardToPython,
            }
        }
        Some("kit") => match (watchdog_despacho::kit_args::parse(&strings[1..]), &env.root) {
            (Some(kit), Some(root)) => {
                watchdog_base::disk::set_private_umask();
                let context = watchdog_despacho::kit::Context {
                    locks: env.entrega().locks,
                    state: watchdog_base::disk::StateRoot::from_env_values(env.watchdog_state_dir.as_deref(), env.xdg_state_home.as_deref(), env.home.as_deref()),
                    herdr_bin: env.herdr_bin.clone().unwrap_or_else(|| OsString::from("herdr")),
                    root: watchdog_base::disk::resolve(root),
                    cwd: cwd.to_path_buf(),
                    watcher: env.entrega().watcher,
                };
                match watchdog_despacho::kit::run(&context, &kit) {
                    watchdog_despacho::kit::Outcome::Forward => Routed::ForwardToPython,
                    watchdog_despacho::kit::Outcome::Done { code, stdout, stderr } => {
                        let _ = std::io::stdout().write_all(stdout.as_bytes());
                        let _ = std::io::stdout().flush();
                        let _ = std::io::stderr().write_all(stderr.as_bytes());
                        Routed::Handled(code)
                    }
                }
            }
            // Forma que so o `argparse` decide, ou raiz do Watchdog desconhecida: o Python responde.
            _ => Routed::ForwardToPython,
        },
        Some(watchdog_entrega::WATCH_COMMAND) if strings.len() == 2 => {
            watchdog_base::disk::set_private_umask();
            Routed::Handled(watchdog_entrega::watch(&env.entrega(), Path::new(&strings[1])))
        }
        _ => {
            // `watchdog`, `open|layout|pick [N]` (T36): o que o lancador nao serve segue para `route`.
            if let Some(root) = env.root.clone() {
                let environment = self::env::Env::from_process();
                let settings = launcher::Settings {
                    root,
                    python: env.python.clone().unwrap_or_else(|| "python3".into()),
                    state: watchdog_base::disk::StateRoot::from_env_values(env.watchdog_state_dir.as_deref(), env.xdg_state_home.as_deref(), env.home.as_deref()),
                };
                let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
                if let list_status::Outcome::Exit(code) = launcher::run(&strings, &environment, &settings, &mut out, &mut err) {
                    let _ = out.flush();
                    return Routed::Handled(code);
                }
            }
            route(args, prog, env.columns.as_deref(), cwd)
        }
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
