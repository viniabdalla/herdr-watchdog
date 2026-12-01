//! O que o Curador serve na linha de comando: `artifacts`.
//! Adicionar um subcomando daqui muda so este arquivo.
use crate::artifacts_command;
use std::io::Write;
use watchdog_base::process::Process;
use watchdog_base::route::{Answer, Serves};

pub const SERVES: Serves = Serves { words: &["artifacts"], bare: false };

pub fn handle(args: &[String], process: &Process) -> Answer {
    if args.first().map(String::as_str) != Some("artifacts") {
        return Answer::NotMine;
    }
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let answer = artifacts_command::run(&args[1..], &process.env, &mut out, &mut err);
    let _ = out.flush();
    answer
}
