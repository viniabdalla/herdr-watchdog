//! Git e comandos externos para as gavetas de cima (DRAWERS.md, Base: "como rodar git, `gh`,
//! `notify-send` e processos"). Porta de `command` e `git` de `mission_launch.py`, que descem
//! da geracao 1. Nenhuma operacao aqui conhece tarefa, lider ou executor.
use crate::exec::{self, ExecError};
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub const TIMEOUT: Duration = Duration::from_secs(20);

/// `command()` do Python: erro com a mensagem de stderr (ou stdout) aparada; estouro de tempo
/// vira "resultado incerto", e nunca se repete.
pub fn command<S: AsRef<OsStr>>(argv: &[S], cwd: Option<&Path>, strip_git_env: bool) -> Result<String, String> {
    let mut process = Command::new(&argv[0]);
    process.args(&argv[1..]);
    if let Some(cwd) = cwd {
        process.current_dir(cwd);
    }
    if strip_git_env {
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                process.env_remove(key);
            }
        }
    }
    match exec::run(&mut process, TIMEOUT) {
        Err(ExecError::Timeout) => Err("Command timed out; outcome is uncertain and was not retried".into()),
        Err(ExecError::Spawn(error)) => Err(crate::disk::os_error_message(&error, Some(Path::new(argv[0].as_ref())))),
        Ok(out) => {
            let text = |b: &[u8]| crate::pytext::strip(&String::from_utf8_lossy(b)).to_string();
            if out.code != Some(0) {
                let (err, stdout) = (text(&out.stderr), text(&out.stdout));
                return Err(if !err.is_empty() { err } else if !stdout.is_empty() { stdout } else { "Command failed".into() });
            }
            Ok(text(&out.stdout))
        }
    }
}

/// `git -C <repo> <args>` sem as variaveis `GIT_*` do ambiente.
pub fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let mut argv: Vec<&OsStr> = vec![OsStr::new("git"), OsStr::new("-C"), repo.as_os_str()];
    argv.extend(args.iter().map(OsStr::new));
    command(&argv, None, true)
}

/// `notify-send` com a mesma mensagem de erro que o Python daria (`str(error)`).
pub fn notify_send(title: &str, body: &str) -> Result<(), String> {
    let argv = ["notify-send", "--app-name=Herdr Watchdog", "--", title, body];
    let mut process = Command::new(argv[0]);
    process.args(&argv[1..]);
    let listing = || format!("[{}]", argv.iter().map(|a| crate::pytext::repr(a)).collect::<Vec<_>>().join(", "));
    match exec::run(&mut process, Duration::from_secs(5)) {
        Err(ExecError::Timeout) => Err(format!("Command '{}' timed out after 5 seconds", listing())),
        Err(ExecError::Spawn(error)) => Err(crate::disk::os_error_message(&error, Some(Path::new(argv[0])))),
        Ok(out) if out.code == Some(0) => Ok(()),
        Ok(out) => Err(match out.code {
            Some(code) => format!("Command '{}' returned non-zero exit status {code}.", listing()),
            None => format!("Command '{}' died with a signal.", listing()),
        }),
    }
}

/// Read an issue's authoritative state or submit one evidence/close operation.
/// The caller checks the result before replacing its local copy; mutations are never retried.
pub fn issue_view(repo: &Path, issue: i64, complete: bool) -> Result<String, String> {
    command(&["gh", "issue", "view", &issue.to_string(), "--json",
        if complete { "number,title,body,labels,state,comments,url" } else { "number,state,comments" }], Some(repo), false)
}

pub fn issue_comment(repo: &Path, issue: i64, evidence: &Path) -> Result<(), String> {
    command(&[OsStr::new("gh"), OsStr::new("issue"), OsStr::new("comment"), OsStr::new(&issue.to_string()),
        OsStr::new("--body-file"), evidence.as_os_str()], Some(repo), false).map(|_| ())
}

pub fn issue_close(repo: &Path, issue: i64) -> Result<(), String> {
    command(&["gh", "issue", "close", &issue.to_string()], Some(repo), false).map(|_| ())
}

/// Git output with byte boundaries intact (porcelain `-z`, paths with spaces).
pub fn git_raw(repo: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(repo).args(args);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    match exec::run(&mut command, Duration::from_secs(30)) {
        Ok(out) if out.code == Some(0) => Ok(out.stdout),
        Ok(out) => Err(String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr })
            .trim()
            .to_string()),
        Err(_) => Err("Git failed or timed out; outcome is uncertain and was not retried".into()),
    }
}

/// Shared repository identity across linked worktrees. Non-repositories keep their own path.
pub fn repository_key(repo: &Path) -> std::path::PathBuf {
    git(repo, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .map(|s| crate::disk::resolve(Path::new(&s))).unwrap_or_else(|_| crate::disk::resolve(repo))
}
