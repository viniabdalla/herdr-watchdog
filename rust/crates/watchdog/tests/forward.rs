//! O binario repassa tudo ao Python (T26): argv, ambiente, stdin, stdout, stderr e codigo de saida.
use std::io::Write;
use std::process::{Command, Stdio};

fn run(entry: &std::path::Path, args: &[&str], stdin: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_watchdog"))
        .args(args)
        .env("WATCHDOG_PY_ENTRY", entry)
        .env("WATCHDOG_TEST_VAR", "valor")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn forwards_argv_env_stdin_streams_and_exit_code() {
    let dir = std::env::temp_dir().join(format!("wd-forward-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("entry.py");
    std::fs::write(&entry, "import os,sys\nprint(sys.argv[1:], os.environ['WATCHDOG_TEST_VAR'], sys.stdin.read())\nprint('err', file=sys.stderr)\nraise SystemExit(7)\n").unwrap();
    let out = run(&entry, &["a", "--b", "c d"], "entrada");
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "['a', '--b', 'c d'] valor entrada\n");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "err\n");
    std::fs::remove_dir_all(&dir).ok();
}

// Spec #66, linha 44: uma gaveta que responde "nao atendo" faz o binario repassar a invocacao inteira, com os
// mesmos argumentos e o mesmo codigo de saida. `pane` e servida por Rust; a forma abaixo so o `argparse` julga.
#[test]
fn a_served_word_in_a_form_its_drawer_declines_is_forwarded_untouched() {
    let dir = std::env::temp_dir().join(format!("wd-forward-declined-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("entry.py");
    std::fs::write(&entry, "import sys\nprint(sys.argv[1:])\nraise SystemExit(3)\n").unwrap();
    for args in [&["pane", "--forma", "estranha"][..], &["kit", "bogus"][..], &["todo", "preview", "--repo", "/nada"][..], &["desconhecido", "--x"][..]] {
        let out = run(&entry, args, "");
        assert_eq!(out.status.code(), Some(3), "{args:?}");
        let expected = format!("[{}]\n", args.iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(", "));
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{args:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
