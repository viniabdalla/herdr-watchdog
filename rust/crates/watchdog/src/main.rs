//! Binario `watchdog`. Serve `list` e `status` (T29, via `watchdog-ui`); toda
//! outra invocacao, e todo caminho que ainda so existe no Python, e repassada
//! ao Watchdog Python com os mesmos argumentos,
//! ambiente, stdin/stdout/stderr e codigo de saida (o processo Python
//! substitui este via exec, entao nada e copiado nem reinterpretado).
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

fn main() -> ExitCode {
    let argv: Vec<String> = match env::args_os().skip(1).map(|a| a.into_string()).collect() {
        Ok(argv) => argv,
        Err(_) => return forward(),
    };
    let environment = watchdog_ui::env::Env::from_process();
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    match watchdog_ui::run(&argv, &environment, &mut out, &mut err) {
        watchdog_ui::Outcome::Exit(code) => {
            let _ = std::io::Write::flush(&mut out);
            ExitCode::from(code as u8)
        }
        watchdog_ui::Outcome::Forward => forward(),
    }
}

fn forward() -> ExitCode {
    let Some(entry) = find_entry() else {
        eprintln!("watchdog: Python Watchdog nao encontrado; defina WATCHDOG_PY_ENTRY");
        return ExitCode::from(127);
    };
    let python = env::var_os("WATCHDOG_PYTHON").unwrap_or_else(|| "python3".into());
    let err = Command::new(python).arg(&entry).args(env::args_os().skip(1)).exec();
    eprintln!("watchdog: nao foi possivel executar o Python: {err}");
    ExitCode::from(127)
}
