//! Gaveta `ui` (DRAWERS.md, secao 2, L4): como cada tela se desenha e o que cada tecla pede.
//!
//! Nunca faz: editar o TODO.md, digitar num pane ou decidir uma regra de outra gaveta. As palavras que
//! ela serve na linha de comando estao em `serve`; quem monta a tabela de roteamento e o binario.
pub mod launcher;
pub mod layouts;
pub mod picker;
pub mod progress;
pub mod serve;

pub mod tasks;

mod tasks_list;
mod tasks_preview;

pub mod artifacts;
pub mod plugin_panel;
mod tasks_actions;
mod session_notes;
