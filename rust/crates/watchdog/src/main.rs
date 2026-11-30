//! Binario `watchdog`. A gaveta `ui` decide o que e servido por Rust (hoje:
//! `watchdog todo`, T27; `project-instructions` e `project-plan`, T28); todo o resto, e os caminhos de `todo` que precisam do
//! registro da geracao 1, sao repassados ao Watchdog Python com os mesmos
//! argumentos, ambiente, stdin/stdout/stderr e codigo de saida (o processo
//! Python substitui este via exec, entao nada e copiado nem reinterpretado).
//!
//! Onde esta o Python (README, "Binario Rust"):
//!  1. `WATCHDOG_PY_ENTRY`: caminho do launcher `watchdog` (script Python);
//!  2. senao, sobe a partir do executavel (e do diretorio atual) procurando uma
//!     pasta que tenha `watchdog` ao lado de `watchdog_app/`;
//!  3. senao, a raiz do repo onde o binario foi compilado.
//! O interpretador e `WATCHDOG_PYTHON` ou `python3`.
use std::env;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn is_root(dir: &Path) -> bool {
    dir.join("watchdog").is_file() && dir.join("watchdog_app").is_dir()
}

fn find_entry() -> Option<PathBuf> {
    if let Some(p) = env::var_os("WATCHDOG_PY_ENTRY").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = env::current_exe() {
        starts.push(exe.canonicalize().unwrap_or(exe));
    }
    // raiz do repo no momento da compilacao: rust/crates/watchdog -> ../../..
    starts.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../x"));
    for s in starts {
        for dir in s.ancestors().skip(1) {
            if is_root(dir) {
                return Some(dir.join("watchdog"));
            }
        }
    }
    None
}

/// O interpretador dos paineis: `WATCHDOG_PYTHON`, senao o `python3` do PATH (caminho completo), senao `python3`.
fn python_path() -> String {
    if let Some(p) = env::var_os("WATCHDOG_PYTHON").filter(|v| !v.is_empty()) {
        return p.to_string_lossy().into_owned();
    }
    let found = env::var_os("PATH").and_then(|path| env::split_paths(&path).map(|dir| dir.join("python3")).find(|c| c.is_file()));
    found.map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "python3".into())
}

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = env::args_os().skip(1).collect();
    let prog = env::args_os()
        .next()
        .and_then(|a| Path::new(&a).file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "watchdog".into());
    let environment = watchdog_ui::Env {
        columns: env::var("COLUMNS").ok(),
        watchdog_state_dir: env::var_os("WATCHDOG_STATE_DIR"),
        xdg_state_home: env::var_os("XDG_STATE_HOME"),
        home: env::var_os("HOME"),
        herdr_bin: env::var_os("HERDR_BIN_PATH"),
        herdr_socket_path: env::var_os("HERDR_SOCKET_PATH"),
        exe: env::current_exe().ok(),
        root: find_entry().and_then(|entry| entry.parent().map(|dir| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf()))),
        python: Some(python_path()),
    };
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    if let watchdog_ui::Routed::Handled(code) = watchdog_ui::route_env(&args, &prog, &environment, &cwd) {
        return ExitCode::from(code as u8);
    }
    let Some(entry) = find_entry() else {
        eprintln!("watchdog: Python Watchdog nao encontrado; defina WATCHDOG_PY_ENTRY");
        return ExitCode::from(127);
    };
    let python = env::var_os("WATCHDOG_PYTHON").unwrap_or_else(|| "python3".into());
    let err = Command::new(python).arg(&entry).args(args).exec();
    eprintln!("watchdog: nao foi possivel executar o Python: {err}");
    ExitCode::from(127)
}
