//! O que os Paineis UI servem na linha de comando: `open`, `layout`, `pick` e `panel tasks` / `panel progress` (e o `watchdog` sem
//! argumentos, com as opcoes antes do comando), que abrem as telas.
//! Adicionar um subcomando daqui muda so este arquivo.
use crate::launcher;
use std::io::Write;
use watchdog_base::process::Process;
use watchdog_base::route::{Answer, Serves};

pub const SERVES: Serves = Serves { words: &["open", "layout", "pick", "panel", "plugin-panel"], bare: true };

pub fn handle(args: &[String], process: &Process) -> Answer {
    if args.first().map(String::as_str) == Some("plugin-panel") {
        return crate::plugin_panel::run(args, process);
    }
    if args.first().map(String::as_str) == Some("panel") {
        return match args.get(1).map(String::as_str) {
            Some("tasks") => crate::tasks::handle(args, process),
            Some("progress") => crate::progress::run(args, process),
            Some("artifacts") => crate::artifacts::run(args, process),
            _ => Answer::NotMine,
        };
    }
    // Sem a raiz do Watchdog as telas nao abrem: nao e daqui.
    let Some(root) = process.root.clone() else { return Answer::NotMine };
    let settings = launcher::Settings { root, python: process.python.clone(), state: process.state_root() };
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let answer = launcher::run(args, &process.env, &settings, &mut out, &mut err);
    let _ = out.flush();
    answer
}
