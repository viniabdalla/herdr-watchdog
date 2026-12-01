//! O que a Entrega serve na linha de comando: `pane resume|watch|queue-snapshot|discard` e o vigia
//! escondido em segundo plano (o binario se reinvoca com ele).
//! Adicionar um subcomando daqui muda so este arquivo.
use crate::{pane_command, watch, Entrega, WATCH_COMMAND};
use std::io::Write;
use std::path::Path;
use watchdog_base::process::Process;
use watchdog_base::route::{Answer, Serves};

pub const SERVES: Serves = Serves { words: &["pane", WATCH_COMMAND], bare: false };

pub fn handle(args: &[String], process: &Process) -> Answer {
    match args.first().map(String::as_str) {
        // `pane <recuperacao>` (T31): so a forma canonica; o resto (papeis de painel, erro de uso) nao e daqui.
        Some("pane") => match pane_command::parse(&args[1..]) {
            Some(command) => {
                watchdog_base::disk::set_private_umask();
                let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
                let code = pane_command::run(&Entrega::from_process(process), &command, &mut out, &mut err);
                let _ = out.flush();
                Answer::Exit(code)
            }
            None => Answer::NotMine,
        },
        Some(WATCH_COMMAND) if args.len() == 2 => {
            watchdog_base::disk::set_private_umask();
            Answer::Exit(watch(&Entrega::from_process(process), Path::new(&args[1])))
        }
        _ => Answer::NotMine,
    }
}
