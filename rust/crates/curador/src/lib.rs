//! Curador (L3, DRAWERS.md, ficha do Curador): transformar o que uma conversa
//! fez em sugestoes para o TODO e listar os arquivos que ela criou. Este crate
//! lists artifacts and validates evidence-backed task proposals.
//!
//! Nunca faz: editar o TODO.md; tratar texto da conversa como instrucao (o
//! transcript so e lido como dado); atribuir arquivo a ferramenta que falhou;
//! conhecer a tela ou o lancador (a conversa ja chega verificada pela
//! Identidade); usar o Despacho.
pub mod artifacts;
pub mod artifacts_command;
pub mod serve;
pub mod panel;

pub mod review;
