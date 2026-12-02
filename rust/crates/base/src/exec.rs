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
