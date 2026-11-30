//! Base (L0): tudo o que toca o mundo de fora (DRAWERS.md, ficha da Base).
//!
//! Nunca faz: repetir uma mutacao do Herdr com resultado incerto; saber o que e
//! tarefa, lider ou TODO; ler variavel de ambiente para outra gaveta decidir
//! (quem chama entrega os valores ja interpretados, p.ex. o binario do Herdr).
//! Este ticket (T29) traz a parte do Herdr (`herdr`), a execucao com limite de
//! tempo (`exec`) e o JSON no formato do Python (`pyjson`). A parte de disco
//! entra em modulos proprios (outro ticket).
pub mod exec;
pub mod herdr;
pub mod pyjson;
