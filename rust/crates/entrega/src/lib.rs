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

pub use delivery::{send, Outcome, SendError, SendOptions, CONFIRM_TIMEOUT};
pub use queue::{queue_state_path, queued_paths, watch};

use serde_json::Value;
use watchdog_base::herdr::Herdr;

/// `identity(agent)`: pane, terminal, harness e sessao nativa (erro com a mensagem do Python).
pub fn agent_identity(agent: &Value) -> Result<Vec<Value>, String> {
    delivery::identity(agent).map_err(|e| e.message().to_string())
}

/// O compositor visivel do pane: `Some(linhas)` (vazio = sem rascunho) ou `None` (layout desconhecido).
pub fn composer_rows(api: &Herdr, pane: &str) -> Result<Option<Vec<String>>, String> {
    delivery::surface(api, pane).map_err(|e| e.message().to_string())
}

/// Cola o texto no compositor do pane. O chamador ja gravou a intencao: nunca se repete.
pub fn paste(api: &Herdr, pane: &str, text: &str) -> Result<(), String> {
    api.call(["pane", "send-text", pane, text]).map(|_| ()).map_err(|e| e.to_string())
}

/// Pressiona uma tecla (Enter) no pane. O chamador ja gravou a intencao: nunca se repete.
pub fn press(api: &Herdr, pane: &str, key: &str) -> Result<(), String> {
    api.call(["pane", "send-keys", pane, key]).map(|_| ()).map_err(|e| e.to_string())
}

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
