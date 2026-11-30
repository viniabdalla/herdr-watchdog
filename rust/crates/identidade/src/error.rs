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

/// `OSError` como o Python escreve (a formatacao e a da Base).
pub fn os_error(error: &std::io::Error, path: &str) -> IdentityError {
    IdentityError::Os(watchdog_base::disk::os_error_message(error, Some(std::path::Path::new(path))))
}
