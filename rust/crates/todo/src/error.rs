//! Erro da gaveta: o texto e o `str(RuntimeError)` do Python, porque a CLI o imprime igual.
use std::fmt;
use std::io;
use std::path::Path;
use watchdog_base::disk::os_error_message;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error(message.into())
    }

    pub fn os(error: &io::Error, path: Option<&Path>) -> Error {
        Error(os_error_message(error, path))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// `.map_err(io_at(path))` para erros de disco com o nome do arquivo.
pub fn io_at(path: &Path) -> impl Fn(io::Error) -> Error + '_ {
    move |e| Error::os(&e, Some(path))
}
