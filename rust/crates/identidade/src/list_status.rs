//! `watchdog list` e `watchdog status` (porta de `app.main`, caminhos nao interativos).
//!
//! Responde `NotMine`, sem ter escrito nada, ao que ainda nao e daqui: outros
//! subcomandos, opcoes que o `argparse` trata (preset, `--layout`, abreviacoes,
//! ajuda), fora do Herdr (`HERDR_ENV` != 1, o Python recupera o contexto pela
//! sessao do Codex), motor portatil (sem Left Undone, so existe no Python) e a
//! escolha em terminal interativo (curses).
use crate::roots::{lu_roots, lu_state};
use crate::{
    discover, engine,
    select::{select, Selection},
    verify, Binding, Context, IdentityError,
};
use watchdog_base::env::Env;
use watchdog_base::route::Answer;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use watchdog_base::herdr::Herdr;
use watchdog_base::pyjson::{dumps, COMPACT, STATE};

struct Args {
    command: String,
    repo: Option<String>,
    pane: Option<String>,
    session: Option<String>,
}

fn parse(argv: &[String]) -> Option<Args> {
    let mut args = Args { command: String::new(), repo: None, pane: None, session: None };
    let mut i = 0;
    while i < argv.len() {
        let token = &argv[i];
        let mut option = |name: &str, slot: &mut Option<String>| -> Option<bool> {
            if token == name {
                let value = argv.get(i + 1).filter(|v| !v.starts_with('-'))?;
                *slot = Some(value.clone());
                i += 1;
                Some(true)
            } else if let Some(value) = token.strip_prefix(&format!("{name}=")) {
                *slot = Some(value.to_string());
                Some(true)
            } else {
                Some(false)
            }
        };
        if option("--repo", &mut args.repo)? || option("--pane", &mut args.pane)? || option("--session", &mut args.session)? {
        } else if (token == "list" || token == "status") && args.command.is_empty() {
            args.command = token.clone();
        } else {
            return None;
        }
        i += 1;
    }
    (!args.command.is_empty()).then_some(args)
}

fn context_value(env: &Env, key: &str) -> Option<Value> {
    let parsed: Value = serde_json::from_str(env.raw("HERDR_PLUGIN_CONTEXT_JSON").unwrap_or("{}")).ok()?;
    parsed.get(key).cloned()
}

pub fn run(argv: &[String], env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> Answer {
    if !cfg!(target_os = "linux") {
        return Answer::NotMine;
    }
    let Some(args) = parse(argv) else { return Answer::NotMine };
    if env.get("WATCHDOG_LAYOUT").is_some() || env.raw("HERDR_ENV") != Some("1") {
        return Answer::NotMine;
    }
    let focused_cwd = match context_value(env, "focused_pane_cwd") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if !s.is_empty() => Some(s),
        Some(Value::String(_)) => None,
        Some(_) => return Answer::NotMine,
    };
    let home = env.home();
    let repo_arg = args.repo.clone()
        .or_else(|| env.get("WATCHDOG_REPO").map(String::from))
        .or(focused_cwd)
        .map(PathBuf::from)
        .unwrap_or_else(|| env.cwd.clone());
    let repo = crate::pathx::resolve(&crate::pathx::expanduser(&repo_arg, &home));
    let pane = args.pane.clone().or_else(|| env.raw("WATCHDOG_PANE").map(String::from));
    let session = args.session.clone().or_else(|| env.raw("WATCHDOG_SESSION").map(String::from));

    let Some(lu_root) = engine::locate(&lu_roots(env, &home)) else { return Answer::NotMine };
    let _ = lu_root;
    let context = Context { home: home.clone(), left_undone_state: lu_state(env, &home) };
    let herdr = Herdr::new(env.get("HERDR_BIN_PATH").unwrap_or("herdr"), None);
    let motor = engine::Engine::new(&herdr, &context);

    let fail = |err: &mut dyn Write, message: String| -> Answer {
        let _ = writeln!(err, "Watchdog: {message}");
        Answer::Exit(1)
    };
    if !repo.is_dir() {
        return fail(err, format!("Project folder does not exist: {}", repo.display()));
    }
    let result = (|| -> Result<Answer, IdentityError> {
        let (candidates, errors) = discover(&motor, &repo)?;
        if args.command == "list" {
            let sessions: Vec<Value> = candidates.iter().map(Binding::to_json).collect();
            let value = json!({"sessions": sessions, "unavailable": errors});
            writeln!(out, "{}", dumps(&value, STATE)).ok();
            return Ok(Answer::Exit(0));
        }
        let selected = select(&candidates, pane.as_deref(), session.as_deref(), env.raw("CODEX_THREAD_ID"))?;
        let binding = match selected {
            Selection::One(binding) => binding,
            Selection::ChoiceRequired(_) if env.tty => return Ok(Answer::NotMine),
            Selection::ChoiceRequired(_) => {
                // Sem terminal: nunca escolhe sozinho, abre o seletor (uma chamada ao Herdr, sem repeticao).
                let target = pane.clone().filter(|p| !p.is_empty()).or_else(|| match context_value(env, "focused_pane_id") {
                    Some(Value::String(s)) if !s.is_empty() => Some(s),
                    _ => None,
                });
                let Some(target) = target else {
                    return Err(IdentityError::Runtime(
                        "Run watchdog in a terminal to choose a conversation, or pass --pane and --session".into(),
                    ));
                };
                let mut open: Vec<String> = [
                    "plugin", "pane", "open", "--plugin", "watchdog", "--entrypoint", "picker", "--placement", "split",
                    "--target-pane", &target, "--direction", "right", "--cwd", &repo.display().to_string(), "--focus",
                    "--env", &format!("WATCHDOG_REPO={}", repo.display()),
                ]
                .iter().map(|a| a.to_string()).collect();
                if let Some(p) = pane.as_deref().filter(|p| !p.is_empty()) {
                    open.extend(["--env".into(), format!("WATCHDOG_PANE={p}")]);
                }
                if let Some(s) = session.as_deref().filter(|s| !s.is_empty()) {
                    open.extend(["--env".into(), format!("WATCHDOG_SESSION={s}")]);
                }
                let answer = herdr.call(&open).map_err(|e| IdentityError::Runtime(e.to_string()))?;
                writeln!(out, "{}", dumps(&answer, COMPACT)).ok();
                return Ok(Answer::Exit(0));
            }
        };
        verify(&motor, &binding)?;
        let value = json!({"project": repo.display().to_string(), "binding": binding.to_json()});
        writeln!(out, "{}", dumps(&value, STATE)).ok();
        Ok(Answer::Exit(0))
    })();
    match result {
        Ok(outcome) => outcome,
        Err(IdentityError::Unsupported(_)) => Answer::NotMine,
        Err(error) => fail(err, error.to_string()),
    }
}
