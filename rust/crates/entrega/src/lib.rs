//! Gaveta `entrega` (DRAWERS.md, secao 2, L2): fazer uma mensagem chegar inteira ao pane de outro
//! agente e confirmar que foi lida. Porta de `watchdog_app/pane_delivery.py`.
//!
//! A entrega faz ao compositor uma pergunta so, "esta vazio?" (`vazio`, `ocupado`, `nao sei`; `nao sei`
//! conta como ocupado): trava do pane -> o pane existe e tem Claude ou Codex -> espera `vazio` -> cola ->
//! pausa de 300 ms -> Enter -> consumida quando `vazio` de novo -> Enter outra vez (duas repeticoes) ->
//! senao fica parada, e fecha sozinha quando o compositor esvaziar. Nada compara a tela com o texto
//! enviado e nao existe estado incerto. Os registros `*.pending.json` e `*.queued.*.json` sao os do
//! Python, campo a campo: um registro escrito aqui pode ser retomado pelo `pane resume/watch` do Python e
//! o contrario.
//!
//! Nunca faz: reenviar uma entrega; apagar ou sobrescrever rascunho de pessoa; digitar um aviso de fila
//! no pane; conferir sessao, terminal, conta ou processo; conhecer o kit, o lider, o grupo, o TODO ou
//! `.watchdog/executors.json`.
//!
//! Continuacao em segundo plano (depois de 30 s): o vigia e o proprio binario `watchdog` chamado
//! com o subcomando escondido [`WATCH_COMMAND`]; quem chama diz qual programa e quais argumentos
//! (`Watcher`). A Entrega nao le o ambiente.
pub mod composer;
mod delivery;
pub mod held;
mod job;
pub mod pane_command;
mod queue;
pub mod recovery;
pub mod serve;

pub use delivery::{send, Outcome, SendError, SendOptions, CONFIRM_TIMEOUT};
pub use queue::{queue_state_path, queued_paths, watch};

use serde_json::Value;

/// `identity(agent)`: pane, terminal, harness e sessao nativa (erro com a mensagem do Python).
pub fn agent_identity(agent: &Value) -> Result<Vec<Value>, String> {
    delivery::identity(agent).map_err(|e| e.message().to_string())
}

/// Os passos soltos (ler o compositor, colar, teclar) deixaram de ser publicos (spec #66, "Entrega fecha a
/// frente"). Resta uma unica excecao, nomeada no teste de arquitetura: o envio do Religar
/// (`despacho/src/relink.rs`), ate o Vini decidir sobre o Religar. Nenhum codigo novo usa este modulo.
#[doc(hidden)]
pub mod religar_steps {
    use watchdog_base::herdr::Herdr;

    /// O compositor visivel do pane: `Some(linhas)` (vazio = sem rascunho) ou `None` (layout desconhecido).
    pub fn composer_rows(api: &Herdr, pane: &str) -> Result<Option<Vec<String>>, String> {
        crate::delivery::surface(api, pane).map_err(|e| e.message().to_string())
    }

    /// Cola o texto no compositor do pane. O chamador ja gravou a intencao: nunca se repete.
    pub fn paste(api: &Herdr, pane: &str, text: &str) -> Result<(), String> {
        api.call(["pane", "send-text", pane, text]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Pressiona uma tecla (Enter) no pane. O chamador ja gravou a intencao: nunca se repete.
    pub fn press(api: &Herdr, pane: &str, key: &str) -> Result<(), String> {
        api.call(["pane", "send-keys", pane, key]).map(|_| ()).map_err(|e| e.to_string())
    }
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
    /// A Entrega com o ambiente que a entrada interpretou (travas por pane, `HERDR_BIN_PATH`, o vigia).
    pub fn from_process(process: &watchdog_base::process::Process) -> Entrega {
        Entrega {
            locks: process.pane_locks(),
            herdr_bin: process.herdr_bin(),
            watcher: process.exe.clone().map(|program| Watcher { program, prefix: vec![OsString::from(WATCH_COMMAND)] }),
        }
    }

    pub(crate) fn herdr(&self, session: Option<&str>) -> watchdog_base::herdr::Herdr {
        watchdog_base::herdr::Herdr::new(self.herdr_bin.clone(), session.map(str::to_string))
    }
}
