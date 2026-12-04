//! Executa um processo com limite de tempo, como `subprocess.run(..., timeout=)`:
//! no estouro o processo e morto e o chamador sabe que o resultado e incerto.
use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub struct Output {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug)]
pub enum ExecError {
    Spawn(std::io::Error),
    Timeout,
}

fn drain<R: Read + Send + 'static>(mut stream: R) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stream.read_to_end(&mut buf);
        buf
    })
}

pub fn run(command: &mut Command, timeout: Duration) -> Result<Output, ExecError> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(ExecError::Spawn)?;
    let out = drain(child.stdout.take().expect("piped"));
    let err = drain(child.stderr.take().expect("piped"));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(2)),
            Err(error) => return Err(ExecError::Spawn(error)),
        }
    };
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    match status {
        Some(status) => Ok(Output { code: status.code(), stdout, stderr }),
        None => Err(ExecError::Timeout),
    }
}

/// Processo em segundo plano, em sessao propria, sem stdin, com a saida anexada a `log`
/// (como `subprocess.Popen(..., start_new_session=True)` do vigia de entregas). Devolve o PID.
pub fn spawn_detached(program: &std::path::Path, args: &[std::ffi::OsString], log: &std::path::Path) -> std::io::Result<u32> {
    use std::os::unix::process::CommandExt;
    let output = std::fs::OpenOptions::new().create(true).append(true).open(log)?;
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(output.try_clone()?).stderr(output);
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    Ok(command.spawn()?.id())
}

/// Replace this launcher with its panel in the same terminal, preserving its PID.
pub fn replace_with_panel(argv: &[String]) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    Command::new(&argv[0]).args(&argv[1..]).exec()
}

/// Tool-free analyzer process: bounded lifetime, piped data, isolated process group.
/// Cancelling or timing out kills the whole group and always reaps it.
pub fn run_input(
    argv: &[String],
    cwd: &std::path::Path,
    input: &[u8],
    account: &std::path::Path,
    cancel: &std::sync::atomic::AtomicBool,
    timeout: Duration,
) -> Result<Output, String> {
    use std::{io::Write, os::unix::process::CommandExt, sync::atomic::Ordering};
    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy();
        if ["HERDR_", "CLAUDE_CODE_", "CODEX_", "AI_MEMORY_", "OPENAI_", "ANTHROPIC_"]
            .iter()
            .any(|p| name.starts_with(p))
            || name == "CLAUDECODE"
        {
            command.env_remove(key);
        }
    }
    command.env("LEFT_UNDONE_ANALYZER", "1").env("CODEX_HOME", account);
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let out = drain(child.stdout.take().unwrap());
    let err = drain(child.stderr.take().unwrap());
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let deadline = Instant::now() + timeout;
    let result = loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.wait();
            break Err(if cancel.load(Ordering::Relaxed) {
                "Review cancelled"
            } else {
                "Codex review timed out; no changes were made"
            }
            .to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status.code()),
            Ok(None) => thread::sleep(Duration::from_millis(25)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e.to_string());
            }
        }
    };
    let _ = writer.join();
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    result.map(|code| Output { code, stdout, stderr })
}

/// Temporary workspace for a subprocess, removed on every return path.
pub struct TempDir(pub std::path::PathBuf);
impl TempDir {
    pub fn new(prefix: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("{prefix}{}", crate::disk::uuid4_hex()));
        crate::disk::mkdir_private(&path)?;
        Ok(Self(path))
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
