//! A tabela de roteamento: cada gaveta declara as palavras que serve (`SERVES`) e responde `handle`;
//! o binario so as junta. Adicionar um subcomando servido nao toca neste arquivo, so a gaveta dona.
//!
//! Ordem: uma palavra servida vai para a sua dona. Uma invocacao sem palavra conhecida (sem argumentos,
//! opcoes antes do comando) e oferecida, em ordem, as gavetas que aceitam `bare`.
use watchdog_base::process::Process;
use watchdog_base::route::{Answer, Serves};

pub type Handler = fn(&[String], &Process) -> Answer;

/// A tabela, na ordem em que as gavetas `bare` sao consultadas (as telas antes de `list`/`status`).
pub fn table() -> Vec<(Serves, Handler)> {
    vec![
        (watchdog_ui::serve::SERVES, watchdog_ui::serve::handle),
        (watchdog_todo::serve::SERVES, watchdog_todo::serve::handle),
        (watchdog_identidade::serve::SERVES, watchdog_identidade::serve::handle),
        (watchdog_entrega::serve::SERVES, watchdog_entrega::serve::handle),
        (watchdog_despacho::serve::SERVES, watchdog_despacho::serve::handle),
        (watchdog_curador::serve::SERVES, watchdog_curador::serve::handle),
    ]
}

/// Quem responde a esta invocacao; `NotMine` quando nenhuma gaveta a serve.
pub fn route(args: &[String], process: &Process) -> Answer {
    route_with(&table(), args, process)
}

pub fn route_with(table: &[(Serves, Handler)], args: &[String], process: &Process) -> Answer {
    if let Some(word) = args.first() {
        if let Some((_, handle)) = table.iter().find(|(serves, _)| serves.words.contains(&word.as_str())) {
            return handle(args, process);
        }
    }
    for (_, handle) in table.iter().filter(|(serves, _)| serves.bare) {
        match handle(args, process) {
            Answer::NotMine => continue,
            answered => return answered,
        }
    }
    Answer::NotMine
}

#[cfg(test)]
mod tests {
    //! Spec #66, linha 119: cada gaveta declara as palavras que atende; o binario monta a tabela.
    use super::*;
    use watchdog_base::env::Env;

    fn process() -> Process {
        Process { env: Env::new(Default::default(), "/".into(), false), prog: "watchdog".into(), exe: None, root: None, python: "python3".into() }
    }

    fn alpha(_: &[String], _: &Process) -> Answer {
        Answer::Exit(10)
    }
    fn beta(_: &[String], _: &Process) -> Answer {
        Answer::Exit(20)
    }
    fn declines(_: &[String], _: &Process) -> Answer {
        Answer::NotMine
    }
    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_served_word_goes_to_its_owner_and_nobody_else_is_asked() {
        let table: Vec<(Serves, Handler)> = vec![
            (Serves { words: &["um", "dois"], bare: false }, alpha),
            (Serves { words: &["tres"], bare: false }, beta),
        ];
        assert_eq!(route_with(&table, &args(&["dois", "x"]), &process()), Answer::Exit(10));
        assert_eq!(route_with(&table, &args(&["tres"]), &process()), Answer::Exit(20));
    }

    #[test]
    fn an_unserved_word_is_not_mine_and_a_bare_drawer_is_asked_in_order() {
        let table: Vec<(Serves, Handler)> = vec![
            (Serves { words: &["um"], bare: false }, alpha),
            (Serves { words: &["tela"], bare: true }, declines),
            (Serves { words: &["lista"], bare: true }, beta),
        ];
        assert_eq!(route_with(&table, &args(&["desconhecida"]), &process()), Answer::Exit(20));
        assert_eq!(route_with(&table, &args(&["--repo", "x", "lista"]), &process()), Answer::Exit(20));
        assert_eq!(route_with(&table, &[], &process()), Answer::Exit(20));
        // nenhuma gaveta bare aceita: ninguem responde
        let none: Vec<(Serves, Handler)> = vec![(Serves { words: &["um"], bare: false }, alpha), (Serves { words: &["tela"], bare: true }, declines)];
        assert_eq!(route_with(&none, &args(&["desconhecida"]), &process()), Answer::NotMine);
    }

    #[test]
    fn an_owner_that_declines_the_form_leaves_the_answer_to_the_entry() {
        let table: Vec<(Serves, Handler)> = vec![(Serves { words: &["dona"], bare: true }, declines)];
        assert_eq!(route_with(&table, &args(&["dona", "--forma-estranha"]), &process()), Answer::NotMine);
    }
}
