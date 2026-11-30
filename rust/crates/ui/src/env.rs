//! O ambiente do processo, interpretado uma vez (e substituivel nos testes).
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Env {
    vars: HashMap<String, String>,
    pub cwd: PathBuf,
    pub tty: bool,
}

impl Env {
    pub fn new(vars: HashMap<String, String>, cwd: PathBuf, tty: bool) -> Self {
        Env { vars, cwd, tty }
    }

    pub fn from_process() -> Self {
        use std::io::IsTerminal;
        Env {
            vars: std::env::vars().collect(),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            tty: std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        }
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
