//! O vocabulario do roteamento: cada gaveta declara as palavras que serve (`Serves`) e responde
//! `Answer`; so o binario sabe o que fazer com `NotMine`.
//!
//! Esta e a unica resposta de subcomando do projeto: uma gaveta nunca inventa outra.

/// A resposta de uma gaveta a uma invocacao.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// Respondida: stdout e stderr ja foram escritos; sair com este codigo.
    Exit(i32),
    /// Respondida com a saida em maos: quem chama escreve e sai com o codigo.
    Done { code: i32, stdout: Vec<u8>, stderr: Vec<u8> },
    /// Esta forma nao e minha; nada foi feito nem escrito.
    NotMine,
}

impl Answer {
    pub fn done(code: i32, stdout: impl Into<Vec<u8>>, stderr: impl Into<Vec<u8>>) -> Answer {
        Answer::Done { code, stdout: stdout.into(), stderr: stderr.into() }
    }
}

/// As palavras que uma gaveta serve (a primeira palavra da invocacao).
#[derive(Debug, Clone, Copy)]
pub struct Serves {
    pub words: &'static [&'static str],
    /// Tambem pode ser dona de uma invocacao sem palavra conhecida (sem argumentos, opcoes antes do
    /// comando); a gaveta responde `NotMine` quando a forma nao e dela.
    pub bare: bool,
}
