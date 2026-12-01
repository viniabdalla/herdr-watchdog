//! O que o Despacho serve na linha de comando: `aviso`, `kit` e `religar`.
//! Adicionar um subcomando daqui muda so este arquivo.
use crate::{aviso, kit, kit_args, religar_command};
use std::io::Write;
use watchdog_base::disk::{self, resolve};
use watchdog_base::process::Process;
use watchdog_base::route::{Answer, Serves};
use watchdog_entrega::{Entrega, SendOptions};

pub const SERVES: Serves = Serves { words: &["aviso", "kit", "religar"], bare: false };

pub fn handle(args: &[String], process: &Process) -> Answer {
    let rest = args.get(1..).unwrap_or(&[]);
    match args.first().map(String::as_str) {
        Some("aviso") => match aviso::parse(rest) {
            // Forma canonica: o Despacho marca o registro e a Entrega entrega (T30).
            Some(parsed) => {
                disk::set_private_umask();
                let code = aviso::run(&Entrega::from_process(process), &process.env.cwd, &parsed, &SendOptions::default(), &mut std::io::stderr());
                Answer::Exit(code)
            }
            // Erro de uso, ajuda ou grafia que so o `argparse` decide: nada foi feito.
            None => Answer::NotMine,
        },
        Some("kit") => match (kit_args::parse(rest), &process.root) {
            (Some(parsed), Some(root)) => {
                disk::set_private_umask();
                let entrega = Entrega::from_process(process);
                let context = kit::Context {
                    locks: entrega.locks,
                    state: process.state_root(),
                    herdr_bin: process.herdr_bin(),
                    root: resolve(root),
                    cwd: process.env.cwd.clone(),
                    watcher: entrega.watcher,
                };
                match kit::run(&context, &parsed) {
                    Answer::Done { code, stdout, stderr } => {
                        let _ = std::io::stdout().write_all(&stdout);
                        let _ = std::io::stdout().flush();
                        let _ = std::io::stderr().write_all(&stderr);
                        Answer::Exit(code)
                    }
                    other => other,
                }
            }
            // Forma que so o `argparse` decide, ou raiz do Watchdog desconhecida: nao e daqui.
            _ => Answer::NotMine,
        },
        Some("religar") => religar_command::run(rest, process),
        _ => Answer::NotMine,
    }
}
