//! Gaveta `todo` (DRAWERS.md, secao 2, L1): a gramatica e as edicoes seguras
//! dos arquivos do projeto que o Vini governa.
//!
//! Esconde: a gramatica versionada do TODO.md (`format`), como uma tarefa e
//! reconhecida (ID estavel ou posicao no formato antigo, `snapshot`), a regra
//! de edicao so com foto fresca (`edit`), o historico observado do projeto
//! (`history`) e a migracao explicita do formato (`migrate`).
//!
//! Nunca faz:
//!  - editar a partir de uma foto velha (`Snapshot::assert_current` antes de gravar);
//!  - inferir dependencia pelo texto de aceite;
//!  - migrar o formato antigo em silencio (`migrate` exige proposta + `confirmed`);
//!  - ler o registro de execucoes da geracao 1: esta gaveta nao tem nenhum
//!    caminho que o abra. Quem precisa saber se ha execucoes acabadas entrega a
//!    lista de bloqueios pronta (`BlockedRuns`); nesse caso a gaveta responde
//!    "nao e meu" (`cli`) e o binario decide o que fazer;
//!  - (T28) gravar instrucoes sem a previa exata e `--confirm`, ou autorizar algo ao ler um
//!    plano (`instructions`, `plans`);
//!  - conhecer panes, conversas ou agentes.
pub mod args;
pub mod cli;
pub mod difflib;
pub mod dispatch_preview;
pub mod edit;
pub mod error;
pub mod format;
pub mod history;
pub mod instructions;
pub mod long_run;
pub mod migrate;
pub mod plans;
pub mod serve;
pub mod snapshot;

pub use error::{Error, Result};
pub use snapshot::{Snapshot, Task};
