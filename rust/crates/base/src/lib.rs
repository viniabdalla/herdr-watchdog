//! Gaveta `base` (DRAWERS.md, secao 2, L0): tudo o que toca o mundo de fora.
//!
//! Nunca faz: gravar fora da pasta de estado do Watchdog (ou do arquivo de
//! projeto que o chamador pediu para trocar), saber o que e TODO, tarefa ou
//! lider, ler variavel de ambiente para outra gaveta decidir.
//!
//! Parte do Herdr (T29): `herdr` (CLI e socket, limite de 20 s, mutacao incerta
//! nunca repetida) e `exec` (processo com limite de tempo).
//!
//! Parte do roteamento (T49): `route` (`Answer`, `Serves`), `env` e `process` (o ambiente interpretado uma vez na entrada).
//!
//! Parte de travas (T30): `panelock` (a trava por pane e seu registro, no formato do Python).
//!
//! Parte do estado por conversa (T36): `store` (arquivo, trava e preferencia de layout, no formato do Python).
//!
//! Parte de disco (T27): `disk` (leitura limitada de arquivo regular, gravacao
//! atomica na pasta de estado, trava `flock` igual a do Python, troca atomica
//! de arquivo), mais utilitarios com a semantica do Python que os arquivos em
//! disco exigem (`pytext`, `pyjson`, `sha256`, `clock`).
pub mod clock;
pub mod disk;
pub mod env;
pub mod exec;
pub mod git;
pub mod herdr;
pub mod panelock;
pub mod process;
pub mod pyjson;
pub mod pytext;
pub mod route;
pub mod revision;
pub mod sha256;
pub mod store;
pub mod term;

pub mod panel_presence;
