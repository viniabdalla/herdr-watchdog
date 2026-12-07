//! Identidade (L1): qual conversa esta em qual pane, de qual conta, com prova
//! (DRAWERS.md, ficha da Identidade).
//!
//! Nunca faz: adivinhar a sessao por foco ou pasta; tratar o pane herdado por
//! um comando como prova; gravar no estado do Left Undone (o banco so abre
//! somente-leitura, ver `sqlite`); executar conteudo de um transcript (so e
//! lido e interpretado como dado, ver `transcripts`); digitar em pane (nenhuma
//! chamada de envio parte daqui, so leituras do Herdr; a unica mutacao e `report-agent-session`,
//! que anuncia a sessao ja provada). O Religar mora em `relink`: aqui nasce o pedido e o texto do
//! comando, e o Despacho o envia.
//! Entra: o contexto ja interpretado (`Context`) e, para o Herdr, o executor
//! da Base. Sai: conversas candidatas, a conversa verificada, um pedido de
//! escolha quando ha mais de uma, ou "nenhuma, confira o registro nativo".
pub mod binding;
pub mod engine;
pub mod error;
pub mod link;
pub mod list_status;
pub mod panel;
pub mod progress;
pub mod pathx;
pub mod relink;
pub mod repository;
pub mod roots;
pub mod select;
pub mod serve;
pub mod sqlite;
pub mod store;
pub mod transcripts;

pub use binding::Binding;
pub use error::IdentityError;

use std::path::PathBuf;

/// Valores de ambiente ja interpretados por quem chama (a Identidade nao le env).
#[derive(Debug, Clone)]
pub struct Context {
    pub home: PathBuf,
    /// Estado do Left Undone (`lu_state()`), de onde so se le.
    pub left_undone_state: PathBuf,
}

use std::path::Path;

/// `bindings.discover`: candidatas do motor, filtradas pelo projeto.
pub fn discover(
    engine: &engine::Engine,
    repo: &Path,
) -> Result<(Vec<Binding>, Vec<String>), IdentityError> {
    let (candidates, mut errors) = engine.candidates()?;
    let (selected, compared) = repository::repository_sessions_with_paths(candidates, repo, engine.context)?;
    errors.extend(compared);
    Ok((selected, errors))
}

/// `bindings.verify`: a conversa continua a mesma? Erro do motor ganha a mensagem do Watchdog.
pub fn verify(engine: &engine::Engine, binding: &Binding) -> Result<(), IdentityError> {
    match engine.verify(binding) {
        Ok(_) => Ok(()),
        Err(IdentityError::Runtime(detail)) => Err(IdentityError::Runtime(format!(
            "Conversation identity changed or is unavailable. Reopen Watchdog and select the conversation again. \
             Left Undone detail: {detail}"
        ))),
        Err(other) => Err(other),
    }
}
