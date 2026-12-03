//! O que a gaveta TODO serve na linha de comando: `todo`, `project-instructions` e `project-plan`.
//! Adicionar um subcomando daqui muda so este arquivo.
use crate::cli;
use std::io::Write;
use watchdog_base::process::Process;
use watchdog_base::route::{Answer, Serves};

pub const SERVES: Serves = Serves { words: &["todo", "project-instructions", "project-plan"], bare: false };

/// Instruction-template consumers, including setup forms not served natively.
/// The entry can guard them without duplicating this drawer's command words.
pub fn uses_instruction_templates(word: Option<&str>) -> bool {
    matches!(word, Some("project-instructions" | "setup"))
}

/// `args` e a invocacao inteira, com a palavra do subcomando na frente.
pub fn handle(args: &[String], process: &Process) -> Answer {
    let rest = args.get(1..).unwrap_or(&[]);
    let cwd = process.env.cwd.as_path();
    let answer = match args.first().map(String::as_str) {
        Some("todo") => {
            watchdog_base::disk::set_private_umask();
            cli::run(rest, &process.prog, process.env.raw("COLUMNS"), cwd)
        }
        Some("project-instructions") => {
            watchdog_base::disk::set_private_umask();
            cli::run_instructions(rest, cwd, &process.state_root())
        }
        Some("project-plan") => {
            watchdog_base::disk::set_private_umask();
            cli::run_plan(rest, cwd)
        }
        _ => return Answer::NotMine,
    };
    written(answer)
}

/// Escreve a saida em maos: quem responde com `Done` ja nao precisa de ninguem para escrever.
fn written(answer: Answer) -> Answer {
    match answer {
        Answer::Done { code, stdout, stderr } => {
            let _ = std::io::stdout().write_all(&stdout);
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().write_all(&stderr);
            Answer::Exit(code)
        }
        other => other,
    }
}
