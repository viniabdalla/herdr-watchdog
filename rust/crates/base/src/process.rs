//! O processo como a entrada o viu: ambiente, pasta atual, caminhos, tudo ja interpretado.
//! A entrada monta um `Process` uma vez e o entrega as gavetas; nenhuma gaveta le o ambiente.
use crate::disk::StateRoot;
use crate::env::Env;
use crate::panelock::PaneLocks;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Process {
    pub env: Env,
    /// Nome pelo qual o binario foi chamado (aparece nas mensagens de uso).
    pub prog: String,
    /// Este executavel, para reinvocar o vigia em segundo plano.
    pub exe: Option<PathBuf>,
    /// Raiz do Watchdog (a pasta com `watchdog` e `watchdog_app/`), resolvida; sem ela as telas nao abrem.
    pub root: Option<PathBuf>,
    /// Interpretador que os paineis usam (`WATCHDOG_PYTHON`, senao `python3` achado no PATH).
    pub python: String,
}

impl Process {
    fn raw_os(&self, name: &str) -> Option<&OsStr> {
        self.env.raw(name).map(OsStr::new)
    }

    /// A pasta de estado do Watchdog (`WATCHDOG_STATE_DIR`, `XDG_STATE_HOME`, `HOME`).
    pub fn state_root(&self) -> StateRoot {
        StateRoot::from_env_values(self.raw_os("WATCHDOG_STATE_DIR"), self.raw_os("XDG_STATE_HOME"), self.raw_os("HOME"))
    }

    /// As travas por pane (`XDG_STATE_HOME`, `HOME`, `HERDR_SOCKET_PATH`).
    pub fn pane_locks(&self) -> PaneLocks {
        PaneLocks::from_env_values(self.raw_os("XDG_STATE_HOME"), self.raw_os("HOME"), self.raw_os("HERDR_SOCKET_PATH"))
    }

    /// `HERDR_BIN_PATH`, ou `herdr` quando ausente (a forma bruta que a Entrega e o kit sempre usaram).
    pub fn herdr_bin(&self) -> OsString {
        self.raw_os("HERDR_BIN_PATH").map(OsStr::to_os_string).unwrap_or_else(|| OsString::from("herdr"))
    }
}
