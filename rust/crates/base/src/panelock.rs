//! Trava por pane (`pane_lock` do Python): o mesmo arquivo, o mesmo `flock`,
//! entao Python e Rust se esperam e nunca digitam ao mesmo tempo no mesmo pane.
//!
//! Caminho: `$XDG_STATE_HOME/herdr-watchdog/pane-locks/<sha256(endpoint NUL pane)>.{lock,pending.json,...}`
//! (nao a `WATCHDOG_STATE_DIR`: o espaco e compartilhado por todos os projetos). O endpoint e o
//! socket da sessao (`~/.config/herdr/sessions/<s>/herdr.sock`) ou `HERDR_SOCKET_PATH`. Os valores
//! de ambiente chegam prontos; esta gaveta nao os le.
use crate::disk::{mkdir_private, py_path_str, try_lock_exclusive, FileLock};
use crate::sha256::sha256_hex;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct PaneLocks {
    root: PathBuf,
    home: PathBuf,
    socket_env: Option<OsString>,
}

#[derive(Debug)]
pub enum HoldError {
    /// Outro escritor segura o pane e o prazo acabou (`DeliveryPending` do Python).
    Busy,
    Io(io::Error),
}

pub struct PaneLock {
    pub pending: PathBuf,
    _lock: FileLock,
}

impl PaneLocks {
    pub fn from_env_values(xdg_state_home: Option<&OsStr>, home: Option<&OsStr>, herdr_socket_path: Option<&OsStr>) -> PaneLocks {
        let home = PathBuf::from(home.unwrap_or_else(|| OsStr::new("/")));
        let base = match xdg_state_home {
            Some(x) => PathBuf::from(x),
            None => home.join(".local/state"),
        };
        PaneLocks { root: base.join("herdr-watchdog/pane-locks"), home, socket_env: herdr_socket_path.map(OsStr::to_os_string) }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `pending_path`: cria a pasta (0700) e devolve `<chave>.pending.json`.
    pub fn pending_path(&self, pane: &str, session: Option<&str>) -> io::Result<PathBuf> {
        mkdir_private(&self.root)?;
        let endpoint = match session.filter(|s| !s.is_empty()) {
            Some(s) => py_path_str(&self.home.join(".config/herdr/sessions").join(s).join("herdr.sock")),
            None => match &self.socket_env {
                Some(p) => p.to_string_lossy().into_owned(),
                None => py_path_str(&self.home.join(".config/herdr/herdr.sock")),
            },
        };
        let key = sha256_hex(format!("{endpoint}\0{pane}").as_bytes());
        Ok(self.root.join(format!("{key}.pending.json")))
    }

    /// Segura a trava ate soltar o valor. Sem `deadline` espera para sempre (a cada 50 ms, como o Python).
    pub fn hold(&self, pane: &str, session: Option<&str>, deadline: Option<Instant>) -> Result<PaneLock, HoldError> {
        let pending = self.pending_path(pane, session).map_err(HoldError::Io)?;
        let lock = lock_path(&pending);
        loop {
            match try_lock_exclusive(&lock).map_err(HoldError::Io)? {
                Some(guard) => return Ok(PaneLock { pending, _lock: guard }),
                None => {
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        return Err(HoldError::Busy);
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

/// `<chave>.lock` ao lado de `<chave>.pending.json`.
pub fn lock_path(pending: &Path) -> PathBuf {
    sibling(pending, ".lock")
}

/// `pending.with_name(name.removesuffix('.pending.json') + suffix)`.
pub fn sibling(pending: &Path, suffix: &str) -> PathBuf {
    let name = pending.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    pending.with_file_name(format!("{}{suffix}", name.strip_suffix(".pending.json").unwrap_or(&name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_sha256_of_endpoint_nul_pane() {
        let dir = std::env::temp_dir().join(format!("wd-panelock-{}", std::process::id()));
        let locks = PaneLocks::from_env_values(Some(dir.as_os_str()), Some(OsStr::new("/h")), Some(OsStr::new("/s/herdr.sock")));
        let path = locks.pending_path("w1:p1", None).unwrap();
        let key = sha256_hex(b"/s/herdr.sock\0w1:p1");
        assert_eq!(path, dir.join(format!("herdr-watchdog/pane-locks/{key}.pending.json")));
        let session = locks.pending_path("w1:p1", Some("alpha")).unwrap();
        assert_eq!(session.file_name().unwrap().to_string_lossy(), format!("{}.pending.json", sha256_hex(b"/h/.config/herdr/sessions/alpha/herdr.sock\0w1:p1")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn second_holder_waits_until_the_deadline_then_reports_busy() {
        let dir = std::env::temp_dir().join(format!("wd-panelock2-{}", std::process::id()));
        let locks = PaneLocks::from_env_values(Some(dir.as_os_str()), Some(OsStr::new("/h")), None);
        let first = locks.hold("p", None, None).unwrap();
        let waited = locks.hold("p", None, Some(Instant::now() + Duration::from_millis(120)));
        assert!(matches!(waited, Err(HoldError::Busy)));
        drop(first);
        assert!(locks.hold("p", None, Some(Instant::now())).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
