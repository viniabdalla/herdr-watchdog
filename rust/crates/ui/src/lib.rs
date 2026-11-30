//! Paineis UI (L4): comando -> descobre o projeto -> Identidade prova a conversa.
//! Aqui so ficam os subcomandos que ja moram em Rust (`list` e `status`, T29);
//! todo o resto, e todo caminho que ainda so existe no Python, e encaminhado
//! pelo binario (`Outcome::Forward`). Esta gaveta le o ambiente e entrega os
//! valores ja interpretados as de baixo; nao decide regra de identidade.
pub mod env;
pub mod list_status;

pub use list_status::run;

pub enum Outcome {
    /// Servido aqui: codigo de saida (stdout e stderr ja escritos).
    Exit(i32),
    /// Nao e (ainda) daqui: o binario repassa tudo ao Python, sem ter escrito nada.
    Forward,
}
