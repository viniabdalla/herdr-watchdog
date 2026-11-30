use std::fmt;

/// Os erros que o Python deixa passar como `RuntimeError`, `OSError` e `KeyError`
/// (todos viram `Watchdog: <mensagem>` e codigo 1), mais `Unsupported`: um
/// caminho que ainda so existe no Python e que o binario deve encaminhar.
#[derive(Debug, Clone, PartialEq)]
pub enum IdentityError {
    Runtime(String),
    Os(String),
    Key(String),
    Unsupported(&'static str),
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdentityError::Runtime(m) | IdentityError::Os(m) => f.write_str(m),
            IdentityError::Key(k) => write!(f, "'{k}'"),
            IdentityError::Unsupported(why) => write!(f, "unsupported: {why}"),
        }
    }
}

impl std::error::Error for IdentityError {}

pub fn runtime(message: impl Into<String>) -> IdentityError {
    IdentityError::Runtime(message.into())
}

/// `OSError` como o Python escreve: `[Errno 2] No such file or directory: 'x'`.
pub fn os_error(error: &std::io::Error, path: &str) -> IdentityError {
    let text = error.to_string();
    let reason = text.split(" (os error").next().unwrap_or(&text).to_string();
    let reason = match error.kind() {
        std::io::ErrorKind::NotFound => "No such file or directory".to_string(),
        _ => reason,
    };
    IdentityError::Os(format!("[Errno {}] {}: '{}'", error.raw_os_error().unwrap_or(0), reason, path))
}
