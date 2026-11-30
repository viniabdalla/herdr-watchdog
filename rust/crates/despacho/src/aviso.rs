//! `watchdog aviso --lider P --pane P --ticket T [--session S] pronto|BLOQUEIO ...` (porta de `notice.py`).
//!
//! So os argumentos na forma canonica entram aqui; tudo o que o `argparse` trataria de outro jeito
//! (erro de uso, abreviacao, `--opcao=valor`, ajuda, valor vazio ou que comeca com `-`) volta como `None`
//! e quem chama o repassa ao Python sem ter feito nada.
use crate::registry::{mark_notice, Event};
use std::io::Write;
use std::path::Path;
use watchdog_base::pytext::strip;
use watchdog_entrega::{send, Entrega, SendError, SendOptions};

#[derive(Debug, PartialEq)]
pub struct Aviso {
    pub lider: String,
    pub pane: String,
    pub ticket: String,
    pub session: Option<String>,
    pub event: Event,
    pub commit: String,
    pub testes: String,
    pub resumo: String,
    pub duvida: String,
}

fn value<'a>(args: &'a [String], i: usize, nonempty: bool) -> Option<&'a String> {
    let v = args.get(i + 1)?;
    if v.starts_with('-') || (nonempty && strip(v).is_empty()) {
        return None;
    }
    Some(v)
}

fn once(slot: &mut Option<String>, v: &str) -> Option<()> {
    if slot.is_some() {
        return None;
    }
    *slot = Some(v.to_string());
    Some(())
}

pub fn parse(args: &[String]) -> Option<Aviso> {
    let (mut lider, mut pane, mut ticket, mut session) = (None, None, None, None);
    let mut i = 0;
    let event = loop {
        match args.get(i)?.as_str() {
            "pronto" => break Event::Pronto,
            "BLOQUEIO" => break Event::Bloqueio,
            "--lider" => once(&mut lider, value(args, i, true)?)?,
            "--pane" => once(&mut pane, value(args, i, true)?)?,
            "--ticket" => once(&mut ticket, value(args, i, true)?)?,
            "--session" => once(&mut session, value(args, i, false)?).filter(|_| !args[i + 1].is_empty())?,
            _ => return None,
        }
        i += 2;
    };
    i += 1;
    let (mut commit, mut testes, mut resumo, mut duvida) = (None, None, None, None);
    while i < args.len() {
        match (event, args[i].as_str()) {
            (Event::Pronto, "--commit") => once(&mut commit, value(args, i, true)?)?,
            (Event::Pronto, "--testes") => once(&mut testes, value(args, i, true)?)?,
            (Event::Pronto, "--resumo") => once(&mut resumo, value(args, i, true)?)?,
            (Event::Bloqueio, "--duvida") => once(&mut duvida, value(args, i, true)?)?,
            _ => return None,
        }
        i += 2;
    }
    let ready = event == Event::Pronto;
    if ready && (commit.is_none() || testes.is_none() || resumo.is_none()) || !ready && duvida.is_none() {
        return None;
    }
    Some(Aviso {
        lider: lider?,
        pane: pane?,
        ticket: ticket?,
        session,
        event,
        commit: commit.unwrap_or_default(),
        testes: testes.unwrap_or_default(),
        resumo: resumo.unwrap_or_default(),
        duvida: duvida.unwrap_or_default(),
    })
}

/// O texto exato entregue ao lider.
pub fn text(aviso: &Aviso) -> String {
    let prefix = format!("[{} · painel {}] ", aviso.ticket, aviso.pane);
    match aviso.event {
        Event::Pronto => format!("{prefix}{} pronto: commit {}, testes {}. {}", aviso.ticket, aviso.commit, aviso.testes, aviso.resumo),
        Event::Bloqueio => format!("{prefix}BLOQUEIO: {}", aviso.duvida),
    }
}

/// Marca o registro e entrega o aviso. Codigos: 0 consumido, 2 guardado (segue em segundo plano), 1 falha.
pub fn run(entrega: &Entrega, cwd: &Path, aviso: &Aviso, options: &SendOptions, stderr: &mut dyn Write) -> i32 {
    let detail = if aviso.event == Event::Bloqueio { &aviso.duvida } else { &aviso.commit };
    mark_notice(&entrega.locks, cwd, &aviso.pane, &aviso.ticket, aviso.event, detail);
    match send(entrega, &aviso.lider, &text(aviso), aviso.session.as_deref(), options) {
        Ok(_) => 0,
        Err(SendError::Pending(message)) => {
            let _ = writeln!(stderr, "{message}; não reenvie o aviso.");
            2
        }
        Err(SendError::Failed(message)) => {
            let _ = writeln!(stderr, "{message}");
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
    fn canonical_ready_and_blocker_parse() {
        let ready = parse(&a(&["--lider", "w1:p1", "--pane", "w1:p2", "--ticket", "T6", "pronto", "--commit", "abc", "--testes", "12 OK", "--resumo", "Feito"])).unwrap();
        assert_eq!(text(&ready), "[T6 · painel w1:p2] T6 pronto: commit abc, testes 12 OK. Feito");
        let blocked = parse(&a(&["--ticket", "T6", "--pane", "w1:p2", "--lider", "w1:p1", "--session", "s", "BLOQUEIO", "--duvida", "Qual aceite?"])).unwrap();
        assert_eq!(text(&blocked), "[T6 · painel w1:p2] BLOQUEIO: Qual aceite?");
        assert_eq!(blocked.session.as_deref(), Some("s"));
    }

    #[test]
    fn anything_argparse_would_judge_differently_is_left_to_python() {
        let base = ["--lider", "l", "--pane", "p", "--ticket", "T"];
        for tail in [
            vec!["pronto", "--commit", "c", "--testes", "t"],
            vec!["pronto", "--commit", "c", "--testes", " ", "--resumo", "r"],
            vec!["pronto", "--commit=c", "--testes", "t", "--resumo", "r"],
            vec!["pronto", "--commit", "-c", "--testes", "t", "--resumo", "r"],
            vec!["BLOQUEIO"],
            vec!["BLOQUEIO", "--duvida", "x", "--duvida", "y"],
            vec!["bogus"],
            vec!["pronto", "--commit", "c", "--testes", "t", "--resumo", "r", "extra"],
        ] {
            let mut all = a(&base);
            all.extend(a(&tail));
            assert_eq!(parse(&all), None, "{tail:?}");
        }
        assert_eq!(parse(&a(&["--bogus"])), None);
        assert_eq!(parse(&a(&["--lider", "l", "--pane", "p", "--ticket", "T", "--session", "", "BLOQUEIO", "--duvida", "x"])), None);
    }
}
