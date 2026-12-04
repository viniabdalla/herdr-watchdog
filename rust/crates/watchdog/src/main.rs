//! Binario `watchdog`: a entrada. Le o ambiente uma vez, localiza o Watchdog Python uma vez e entrega
//! as gavetas um `Process` com valores ja interpretados. Cada gaveta declara as palavras que serve
//! (`routes`); o que nenhuma serve, e as formas que uma gaveta devolve como "nao e meu", sao repassados
//! ao Python com os mesmos argumentos, ambiente, stdin/stdout/stderr e codigo de saida (o processo
//! Python substitui este via exec, entao nada e copiado nem reinterpretado). Este e o unico lugar que
//! sabe que existe um Python para onde repassar.
//!
//! Onde esta o Python (README, "Binario Rust"):
//!  1. `WATCHDOG_PY_ENTRY`: caminho do launcher `watchdog` (script Python);
//!  2. senao, sobe a partir do executavel (e do diretorio atual) procurando uma
//!     pasta que tenha `watchdog` ao lado de `watchdog_app/`;
//!  3. senao, a raiz do repo onde o binario foi compilado.
//! The interpreter is `WATCHDOG_PYTHON`, the adjacent `.watchdog-runtime`, or `python3`.
mod routes;
mod template_digest;
mod template_guard;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use watchdog_base::env::Env;
use watchdog_base::process::Process;
use watchdog_base::route::Answer;

fn is_root(dir: &Path) -> bool {
    dir.join("watchdog").is_file() && dir.join("watchdog_app").is_dir()
}

/// O launcher Python (`watchdog`), localizado uma vez.
fn find_entry(vars: &HashMap<String, String>) -> Option<PathBuf> {
    if let Some(p) = vars.get("WATCHDOG_PY_ENTRY").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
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

/// Resolve the explicit interpreter, adjacent installed runtime, then Python on PATH.
fn panel_python(vars: &HashMap<String, String>, entry: Option<&Path>) -> String {
    if let Some(p) = vars.get("WATCHDOG_PYTHON").filter(|v| !v.is_empty()) {
        return p.clone();
    }
    if let Some(root) = entry.and_then(Path::parent) {
        let relative = if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" };
        let runtime = root.join(".watchdog-runtime").join(relative);
        if runtime.is_file() {
            return runtime.to_string_lossy().into_owned();
        }
    }
    let found = vars.get("PATH").and_then(|path| std::env::split_paths(path).map(|dir| dir.join("python3")).find(|c| c.is_file()));
    found.map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "python3".into())
}

/// Repassa a invocacao inteira ao Python; so volta se nao foi possivel executa-lo.
fn forward(entry: Option<&Path>, python: &str, args: Vec<OsString>) -> ExitCode {
    let Some(entry) = entry else {
        eprintln!("watchdog: Python Watchdog nao encontrado; defina WATCHDOG_PY_ENTRY");
        return ExitCode::from(127);
    };
    let err = Command::new(python).arg(entry).args(args).exec();
    eprintln!("watchdog: nao foi possivel executar o Python: {err}");
    ExitCode::from(127)
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // O ambiente e lido aqui, uma vez; variaveis que nao sao UTF-8 nao entram nos valores interpretados.
    let vars: HashMap<String, String> =
        std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
    let prog = std::env::args_os()
        .next()
        .and_then(|a| Path::new(&a).file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "watchdog".into());
    let entry = find_entry(&vars);
    let forward_python = panel_python(&vars, entry.as_deref());
    let process = Process {
        env: Env::new(
            vars.clone(),
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        ),
        prog,
        exe: std::env::current_exe().ok(),
        root: entry.as_deref().and_then(Path::parent).map(|dir| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())),
        python: forward_python.clone(),
    };
    if template_guard::refuses(&args, process.root.as_deref()) {
        return ExitCode::from(1);
    }
    // Argumento que nao e UTF-8: o Python o le por substituicao; deixe com ele.
    let strings: Option<Vec<String>> = args.iter().map(|a| a.to_str().map(str::to_string)).collect();
    let answer = match strings {
        Some(strings) => routes::route(&strings, &process),
        None => Answer::NotMine,
    };
    match answer {
        Answer::Exit(code) => ExitCode::from(code as u8),
        Answer::Done { code, stdout, stderr } => {
            let _ = std::io::stdout().write_all(&stdout);
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().write_all(&stderr);
            ExitCode::from(code as u8)
        }
        Answer::NotMine => forward(entry.as_deref(), &forward_python, args),
    }
}
