//! O ambiente do processo, interpretado uma vez na entrada (e substituivel nos testes).
//! A Base so guarda os valores; quem le o ambiente do processo e o binario (`Env::new`).
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Env {
    vars: HashMap<String, String>,
    pub cwd: PathBuf,
    pub tty: bool,
}

impl Env {
    pub fn new(vars: HashMap<String, String>, cwd: PathBuf, tty: bool) -> Self {
        Env { vars, cwd, tty }
    }

    /// Valor nao vazio (`os.environ.get(x) or ...`).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str).filter(|v| !v.is_empty())
    }

    pub fn raw(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    pub fn home(&self) -> PathBuf {
        PathBuf::from(self.get("HOME").unwrap_or("/"))
    }

    /// `shutil.which`: primeiro executavel no PATH.
    pub fn which(&self, program: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        let path = self.raw("PATH")?;
        for dir in path.split(':') {
            let dir = if dir.is_empty() { self.cwd.clone() } else { PathBuf::from(dir) };
            let candidate = dir.join(program);
            if let Ok(meta) = std::fs::metadata(&candidate) {
                if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                    return Some(candidate);
                }
            }
        }
        None
    }
}
