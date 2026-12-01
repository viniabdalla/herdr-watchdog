//! `watchdog pane resume|watch|queue-snapshot|discard` (T31, T43 e T44, porta da CLI de
//! `pane_delivery.py`). So a forma canonica entra aqui (opcao e valor em argumentos separados, valor sem `-`
//! no comeco, sem abreviacao nem repeticao); tudo o que o `argparse` julgaria de outro jeito volta como
//! `None` e quem chama repassa ao Python sem ter feito nada. Roteia: a regra mora na Entrega.
use std::io::Write;
use std::path::Path;
use watchdog_entrega::recovery;
use watchdog_entrega::Entrega;

#[derive(Debug, PartialEq)]
pub enum Command {
    Resume(String),
    Watch(String),
    QueueSnapshot { pane: String, session: Option<String> },
    Discard { pane: String, id: String, session: Option<String> },
}

/// Opcoes de um subcomando: nome, se leva valor. Devolve `None` se algo foge da forma canonica.
struct Parsed {
    positional: Option<String>,
    options: Vec<(String, Option<String>)>,
}

fn scan(args: &[String], valued: &[&str], flags: &[&str], positional: bool) -> Option<Parsed> {
    let mut parsed = Parsed { positional: None, options: vec![] };
    let mut i = 0;
    while i < args.len() {
        let token = args[i].as_str();
        if valued.contains(&token) {
            if parsed.options.iter().any(|(k, _)| k == token) {
                return None;
            }
            let value = args.get(i + 1)?;
            if value.starts_with('-') {
                return None;
            }
            parsed.options.push((token.to_string(), Some(value.clone())));
            i += 2;
        } else if flags.contains(&token) {
            if parsed.options.iter().any(|(k, _)| k == token) {
                return None;
            }
            parsed.options.push((token.to_string(), None));
            i += 1;
        } else if positional && parsed.positional.is_none() && !token.starts_with('-') {
            parsed.positional = Some(token.to_string());
            i += 1;
        } else {
            return None;
        }
    }
    Some(parsed)
}

impl Parsed {
    fn get(&self, name: &str) -> Option<String> {
        self.options.iter().find(|(k, _)| k == name).and_then(|(_, v)| v.clone())
    }
    fn has(&self, name: &str) -> bool {
        self.options.iter().any(|(k, _)| k == name)
    }
}

fn nonempty(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.is_empty())
}

pub fn parse(args: &[String]) -> Option<Command> {
    let (name, rest) = args.split_first()?;
    match name.as_str() {
        "resume" | "watch" => {
            let p = scan(rest, &[], &[], true)?;
            let record = p.positional?;
            Some(if name == "resume" { Command::Resume(record) } else { Command::Watch(record) })
        }
        "queue-snapshot" => {
            let p = scan(rest, &["--pane", "--session"], &[], false)?;
            let session = p.get("--session");
            if p.has("--session") && session.as_deref() == Some("") {
                return None;
            }
            Some(Command::QueueSnapshot { pane: nonempty(p.get("--pane"))?, session })
        }
        "discard" => {
            let p = scan(rest, &["--pane", "--id", "--session"], &[], false)?;
            let session = p.get("--session");
            if p.has("--session") && session.as_deref() == Some("") {
                return None;
            }
            Some(Command::Discard { pane: nonempty(p.get("--pane"))?, id: nonempty(p.get("--id"))?, session })
        }
        _ => None,
    }
}

/// Executa o comando; uma falha vira `Watchdog: <mensagem>` no stderr e codigo 1, como no Python.
pub fn run(entrega: &Entrega, command: &Command, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    let outcome = match command {
        Command::Resume(record) => recovery::resume(entrega, Path::new(record)),
        Command::Watch(record) => return watchdog_entrega::watch(entrega, Path::new(record)),
        Command::Discard { pane, id, session } => recovery::discard(entrega, pane, id, session.as_deref()).map(|id| {
            let _ = writeln!(stdout, "Entrega descartada: {id}");
            0
        }),
        Command::QueueSnapshot { pane, session } => recovery::queue_snapshot(entrega, pane, session.as_deref()).map(|text| {
            let _ = writeln!(stdout, "{text}");
            0
        }),
    };
    match outcome {
        Ok(code) => code,
        Err(failure) => {
            let _ = writeln!(stderr, "Watchdog: {}", failure.message());
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn canonical_forms_parse_in_any_option_order() {
        assert_eq!(parse(&a(&["resume", "r.json"])), Some(Command::Resume("r.json".into())));
        assert_eq!(parse(&a(&["queue-snapshot", "--session", "s", "--pane", "w1:p1"])), Some(Command::QueueSnapshot { pane: "w1:p1".into(), session: Some("s".into()) }));
    }

    #[test]
    fn discard_takes_pane_and_id_in_any_order_and_nothing_else() {
        // spec #66, "Descartar": `watchdog pane` ganha o equivalente da acao do Tasks (ticket #69, criterio 4).
        assert_eq!(
            parse(&a(&["discard", "--id", "d1", "--pane", "w1:p1"])),
            Some(Command::Discard { pane: "w1:p1".into(), id: "d1".into(), session: None })
        );
        for bad in [vec!["discard"], vec!["discard", "--pane", "p"], vec!["discard", "--id", "d"], vec!["discard", "--pane", "p", "--id", "d", "x"]] {
            assert_eq!(parse(&a(&bad)), None, "{bad:?}");
        }
    }

    #[test]
    fn the_removed_commands_and_anything_argparse_would_judge_differently_are_left_to_python() {
        // spec #66: `reconcile`, `resolve-queue` e `recover-notice` saem; o Python responde com o erro de uso.
        for bad in [
            vec!["resume"],
            vec!["resume", "a", "b"],
            vec!["resume", "--x"],
            vec!["reconcile", "r", "--resolution", "retired", "--evidence", "e"],
            vec!["resolve-queue", "--pane", "p", "--evidence", "e"],
            vec!["recover-notice", "--pane", "p"],
            vec!["queue-snapshot"],
            vec!["queue-snapshot", "--pane", "p", "--session", ""],
            vec!["queue-snapshot", "--pane", "p", "extra"],
            vec!["bogus"],
        ] {
            assert_eq!(parse(&a(&bad)), None, "{bad:?}");
        }
    }
}
