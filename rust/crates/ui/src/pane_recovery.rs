//! `watchdog pane resume|watch|reconcile|queue-snapshot|resolve-queue|recover-notice` (T31, porta da CLI de
//! `pane_delivery.py`). So a forma canonica entra aqui (opcao e valor em argumentos separados, valor sem `-`
//! no comeco, sem abreviacao nem repeticao); tudo o que o `argparse` julgaria de outro jeito volta como
//! `None` e quem chama repassa ao Python sem ter feito nada. Roteia: a regra mora na Entrega.
use std::io::Write;
use std::path::Path;
use watchdog_entrega::recovery::{self, NoticeRecovery};
use watchdog_entrega::Entrega;

#[derive(Debug, PartialEq)]
pub enum Command {
    Resume(String),
    Watch(String),
    Reconcile { record: String, resolution: String, evidence: String },
    QueueSnapshot { pane: String, session: Option<String> },
    ResolveQueue { pane: String, session: Option<String>, keep: Vec<String>, evidence: String },
    RecoverNotice { pane: String, session: Option<String>, incident: String, action: String, recovery_id: String, evidence: String, not_delivered: bool },
}

/// Opcoes de um subcomando: nome, se leva valor. Devolve `None` se algo foge da forma canonica.
struct Parsed {
    positional: Option<String>,
    options: Vec<(String, Option<String>)>,
    keep: Option<Vec<String>>,
}

fn scan(args: &[String], valued: &[&str], flags: &[&str], positional: bool, keep: bool) -> Option<Parsed> {
    let mut parsed = Parsed { positional: None, options: vec![], keep: None };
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
        } else if keep && token == "--keep" {
            if parsed.keep.is_some() {
                return None;
            }
            let mut ids = vec![];
            i += 1;
            while i < args.len() && !args[i].starts_with('-') {
                ids.push(args[i].clone());
                i += 1;
            }
            parsed.keep = Some(ids);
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
            let p = scan(rest, &[], &[], true, false)?;
            let record = p.positional?;
            Some(if name == "resume" { Command::Resume(record) } else { Command::Watch(record) })
        }
        "reconcile" => {
            let p = scan(rest, &["--resolution", "--evidence"], &[], true, false)?;
            let resolution = p.get("--resolution")?;
            if !["materialized", "retired", "consumed"].contains(&resolution.as_str()) {
                return None;
            }
            let evidence = p.get("--evidence")?;
            Some(Command::Reconcile { record: p.positional?, resolution, evidence })
        }
        "queue-snapshot" => {
            let p = scan(rest, &["--pane", "--session"], &[], false, false)?;
            let session = p.get("--session");
            if p.has("--session") && session.as_deref() == Some("") {
                return None;
            }
            Some(Command::QueueSnapshot { pane: nonempty(p.get("--pane"))?, session })
        }
        "resolve-queue" => {
            let p = scan(rest, &["--pane", "--session", "--evidence"], &[], false, true)?;
            let session = p.get("--session");
            if p.has("--session") && session.as_deref() == Some("") {
                return None;
            }
            Some(Command::ResolveQueue { pane: nonempty(p.get("--pane"))?, session, keep: p.keep.clone().unwrap_or_default(), evidence: p.get("--evidence")? })
        }
        "recover-notice" => {
            let p = scan(rest, &["--pane", "--session", "--incident", "--action", "--recovery-id", "--evidence"], &["--not-delivered"], false, false)?;
            let session = p.get("--session");
            if p.has("--session") && session.as_deref() == Some("") {
                return None;
            }
            let action = p.get("--action")?;
            if !["rearm", "close"].contains(&action.as_str()) {
                return None;
            }
            Some(Command::RecoverNotice {
                pane: nonempty(p.get("--pane"))?,
                session,
                incident: p.get("--incident")?,
                action,
                recovery_id: p.get("--recovery-id")?,
                evidence: p.get("--evidence")?,
                not_delivered: p.has("--not-delivered"),
            })
        }
        _ => None,
    }
}

/// Executa o comando; uma falha vira `Watchdog: <mensagem>` no stderr e codigo 1, como no Python.
pub fn run(entrega: &Entrega, command: &Command, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    let outcome = match command {
        Command::Resume(record) => recovery::resume(entrega, Path::new(record)),
        Command::Watch(record) => return watchdog_entrega::watch(entrega, Path::new(record)),
        Command::Reconcile { record, resolution, evidence } => recovery::reconcile(entrega, Path::new(record), resolution, evidence),
        Command::QueueSnapshot { pane, session } => recovery::queue_snapshot(entrega, pane, session.as_deref()).map(|text| {
            let _ = writeln!(stdout, "{text}");
            0
        }),
        Command::ResolveQueue { pane, session, keep, evidence } => recovery::resolve_queue(entrega, pane, keep, evidence, session.as_deref()),
        Command::RecoverNotice { pane, session, incident, action, recovery_id, evidence, not_delivered } => recovery::recover_notice(
            entrega,
            &NoticeRecovery { pane, session: session.as_deref(), incident, action, recovery_id, evidence, not_delivered: *not_delivered },
        ),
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
        assert_eq!(
            parse(&a(&["reconcile", "--evidence", "e", "r.json", "--resolution", "retired"])),
            Some(Command::Reconcile { record: "r.json".into(), resolution: "retired".into(), evidence: "e".into() })
        );
        assert_eq!(
            parse(&a(&["resolve-queue", "--pane", "w1:p1", "--keep", "a", "b", "--evidence", "e"])),
            Some(Command::ResolveQueue { pane: "w1:p1".into(), session: None, keep: a(&["a", "b"]), evidence: "e".into() })
        );
        assert!(matches!(parse(&a(&["recover-notice", "--pane", "p", "--incident", "i", "--action", "close", "--recovery-id", "x", "--evidence", "e", "--not-delivered"])), Some(Command::RecoverNotice { not_delivered: true, .. })));
    }

    #[test]
    fn anything_argparse_would_judge_differently_is_left_to_python() {
        for bad in [
            vec!["resume"],
            vec!["resume", "a", "b"],
            vec!["resume", "--x"],
            vec!["reconcile", "r", "--resolution", "bogus", "--evidence", "e"],
            vec!["reconcile", "r", "--resolution", "retired"],
            vec!["reconcile", "r", "--resolution=retired", "--evidence", "e"],
            vec!["reconcile", "r", "--resolution", "retired", "--evidence", "-e"],
            vec!["reconcile", "r", "--resolution", "retired", "--resolution", "consumed", "--evidence", "e"],
            vec!["queue-snapshot"],
            vec!["queue-snapshot", "--pane", "p", "--session", ""],
            vec!["queue-snapshot", "--pane", "p", "extra"],
            vec!["resolve-queue", "--pane", "p", "--evid", "e"],
            vec!["resolve-queue", "--pane", "p", "--keep", "a", "--keep", "b", "--evidence", "e"],
            vec!["recover-notice", "--pane", "p", "--incident", "i", "--action", "other", "--recovery-id", "x", "--evidence", "e"],
            vec!["bogus"],
        ] {
            assert_eq!(parse(&a(&bad)), None, "{bad:?}");
        }
    }
}
