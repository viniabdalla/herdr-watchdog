//! O que a Identidade serve na linha de comando: `list` e `status` (tambem com opcoes antes do comando).
//! Adicionar um subcomando daqui muda so este arquivo.
use crate::list_status;
use watchdog_base::process::Process;
use watchdog_base::route::{Answer, Serves};

pub const SERVES: Serves = Serves { words: &["list", "status"], bare: true };

pub fn handle(args: &[String], process: &Process) -> Answer {
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let answer = list_status::run(args, &process.env, &mut out, &mut err);
    let _ = std::io::Write::flush(&mut out);
    answer
}
