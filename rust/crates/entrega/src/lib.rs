//! Gaveta `entrega` (DRAWERS.md, secao 2, L2): fazer uma mensagem chegar inteira ao pane de outro
//! agente e confirmar que foi lida. Porta de `watchdog_app/pane_delivery.py`.
//!
//! Maquina de estados: trava do pane -> espera compositor vazio -> cola -> confere o texto inteiro
//! -> Enter -> confere consumo -> solta a trava. O segundo Enter vira Tab so para aviso simples ao
//! Codex ocupado (nunca `/...` ou `$...`). Os registros `*.pending.json`, `*.queued.*.json`,
//! `*.stalled.json` sao os do Python, campo a campo: um registro escrito aqui pode ser retomado pelo
//! `pane resume/watch` do Python e o contrario.
//!
//! Nunca faz: reenviar uma entrega incerta; apagar ou sobrescrever rascunho de pessoa; seguir quando a
//! identidade do pane mudou; conhecer o kit, o lider, o grupo, o TODO ou `.watchdog/executors.json`;
//! mandar texto e Enter separados do mesmo estado (cada passo e gravado antes de agir).
//!
//! Continuacao em segundo plano (depois de 30 s): o vigia e o proprio binario `watchdog` chamado
//! com o subcomando escondido [`WATCH_COMMAND`]; quem chama diz qual programa e quais argumentos
//! (`Watcher`). A Entrega nao le o ambiente.
pub mod composer;
mod delivery;
mod job;
mod queue;
pub mod recovery;

pub use delivery::{send, Outcome, SendError, SendOptions};
pub use queue::watch;

use std::ffi::OsString;
use std::path::PathBuf;
use watchdog_base::panelock::PaneLocks;

/// Subcomando escondido que o binario aceita para ser o vigia em segundo plano.
pub const WATCH_COMMAND: &str = "__entrega-watch";

/// Como reinvocar o vigia: `program <prefix...> <registro>`.
#[derive(Clone, Debug)]
pub struct Watcher {
    pub program: PathBuf,
    pub prefix: Vec<OsString>,
}

/// Tudo o que a Entrega precisa do mundo, ja interpretado por quem chama.
#[derive(Clone, Debug)]
pub struct Entrega {
    pub locks: PaneLocks,
    /// `HERDR_BIN_PATH` ou `herdr`.
    pub herdr_bin: OsString,
    pub watcher: Option<Watcher>,
}

impl Entrega {
    pub(crate) fn herdr(&self, session: Option<&str>) -> watchdog_base::herdr::Herdr {
        watchdog_base::herdr::Herdr::new(self.herdr_bin.clone(), session.map(str::to_string))
    }
}
