//! O lancador: `watchdog`, `watchdog open|layout|pick [N]` (porta de `app.main`, `app.apply` e
//! `app.ensure_panels`). A conversa e provada pela Identidade, o estado fica na Base, os terminais
//! sao movidos por `layouts` e o seletor e interativo so em terminal (`picker`).
//!
//! Encaminha ao Python, sem ter escrito nada: opcoes que so o `argparse` decide (erros de uso,
//! abreviacoes, ajuda), `panel` (os paineis ainda nao portados abrem pelo Python), fora do Herdr, motor
//! portatil, e uma conversa que tem painel do Left Undone ao lado (a prova de que ele esta vivo e codigo do Left Undone).
//!
//! Nunca faz: mudar o layout antes do Enter final do seletor (Esc nao gera nenhuma chamada de mutacao);
//! recriar um terminal que ja existe; reutilizar um terminal trocado.
use watchdog_base::env::Env;
use watchdog_base::route::Answer;
use crate::layouts::{self, field, Panes};
use watchdog_identidade::roots::{lu_roots, lu_state};
use crate::picker;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::herdr::Herdr;
use watchdog_base::pyjson::{dumps, COMPACT};
use watchdog_base::store::Store;
use watchdog_identidade::{
    discover, engine,
    link::{self, LeaderError},
    pathx,
    select::{select, Selection},
    Binding, Context, IdentityError,
};

/// O que o processo sabe e a Base nao le por ninguem: a raiz do Watchdog Python, o interpretador e a pasta de estado.
pub struct Settings {
    pub root: PathBuf,
    pub python: String,
    pub state: StateRoot,
}

#[derive(Default)]
struct Args {
    command: String,
    preset: Option<String>,
    layout: Option<String>,
    list: bool,
    repo: Option<String>,
    pane: Option<String>,
    session: Option<String>,
}

const COMMANDS: [&str; 3] = ["open", "layout", "pick"];

/// So a forma canonica; qualquer outra coisa (abreviacao, erro de uso, ajuda) fica com o `argparse`.
fn parse(argv: &[String]) -> Option<Args> {
    let mut args = Args::default();
    let mut positional: Vec<&String> = vec![];
    let mut i = 0;
    while i < argv.len() {
        let token = &argv[i];
        let take = |name: &str, i: &mut usize| -> Option<Option<String>> {
            if token == name {
                let value = argv.get(*i + 1).filter(|v| !v.starts_with('-'))?;
                *i += 1;
                Some(Some(value.clone()))
            } else if let Some(value) = token.strip_prefix(&format!("{name}=")) {
                Some(Some(value.to_string()))
            } else {
                Some(None)
            }
        };
        if token == "--list" {
            args.list = true;
        } else if let Some(v) = take("--repo", &mut i)? {
            args.repo = Some(v);
        } else if let Some(v) = take("--pane", &mut i)? {
            args.pane = Some(v);
        } else if let Some(v) = take("--session", &mut i)? {
            args.session = Some(v);
        } else if let Some(v) = take("--layout", &mut i)? {
            args.layout = Some(v);
        } else if token.starts_with('-') {
            return None;
        } else {
            positional.push(token);
        }
        i += 1;
    }
    match positional.as_slice() {
        [] => args.command = "open".into(),
        [c] | [c, _] if COMMANDS.contains(&c.as_str()) => {
            args.command = (*c).clone();
            args.preset = positional.get(1).map(|p| (*p).clone());
        }
        _ => return None,
    }
    Some(args)
}

/// `preset_number`: nome ou numero; invalido fica com o `argparse` (que explica o uso).
fn preset_number(value: &str) -> Option<i64> {
    match value {
        "right-column" | "1" => Some(1),
        "column-bottom" | "2" => Some(2),
        "separate-tab" | "3" => Some(3),
        "conversation-tasks-progress" | "4" => Some(4),
        _ => None,
    }
}

fn context_value(env: &Env, key: &str) -> Option<Value> {
    let parsed: Value = serde_json::from_str(env.raw("HERDR_PLUGIN_CONTEXT_JSON").unwrap_or("{}")).ok()?;
    parsed.get(key).cloned()
}

/// `shlex.join`: aspas simples so onde precisa.
pub fn shell_join(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c)) {
                a.clone()
            } else {
                format!("'{}'", a.replace('\'', "'\"'\"'"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn failed(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn herdr_call(herdr: &Herdr, args: &[&str]) -> Result<Value, String> {
    herdr.call(args).map_err(failed)
}

fn open_selector(herdr: &Herdr, repo: &Path, target: Option<String>, pane: Option<&str>, session: Option<&str>, preset: Option<i64>) -> Result<Value, String> {
    let Some(target) = target else {
        return Err("Run watchdog in a terminal to choose a conversation, or pass --pane and --session".into());
    };
    let repo = repo.display().to_string();
    let mut open: Vec<String> = [
        "plugin", "pane", "open", "--plugin", "watchdog", "--entrypoint", "picker", "--placement", "split", "--target-pane", &target,
        "--direction", "right", "--cwd", &repo, "--focus", "--env", &format!("WATCHDOG_REPO={repo}"),
    ]
    .iter().map(|a| a.to_string()).collect();
    if let Some(p) = pane.filter(|p| !p.is_empty()) {
        open.extend(["--env".into(), format!("WATCHDOG_PANE={p}")]);
    }
    if let Some(s) = session.filter(|s| !s.is_empty()) {
        open.extend(["--env".into(), format!("WATCHDOG_SESSION={s}")]);
    }
    if let Some(n) = preset {
        open.extend(["--env".into(), format!("WATCHDOG_LAYOUT={n}")]);
    }
    herdr.call(&open).map_err(failed)
}

struct Running {
    running: bool,
    foreground: bool,
}

fn panel_process(herdr: &Herdr, pane: &Value, role: &str, state: &Value, settings: &Settings) -> Result<Running, String> {
    let info = herdr_call(herdr, &["pane", "process-info", "--pane", &field(pane, "pane_id")?])?;
    let info = info.get("process_info").cloned().ok_or("'process_info'")?;
    let shell = info.get("shell_pid").cloned();
    let processes = info.get("foreground_processes").and_then(Value::as_array).cloned().ok_or("'foreground_processes'")?;
    let foreground: Vec<&Value> = processes.iter().filter(|p| p.get("pid") != shell.as_ref()).collect();
    let preview = settings.root.join("tools/watchdog-preview.py").display().to_string();
    let launcher = settings.root.join("watchdog").display().to_string();
    for process in &foreground {
        let argv: Vec<&str> = process.get("argv").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        if role == "files" {
            let name = process.get("name").and_then(Value::as_str);
            let id = state.get("yazi_client_id").and_then(Value::as_str);
            if name == Some("yazi") {
                if let Some(at) = argv.iter().position(|a| *a == "--client-id") {
                    if argv.get(at + 1).copied() == id && id.is_some() {
                        return Ok(Running { running: true, foreground: true });
                    }
                }
            }
        } else if (argv.get(1) == Some(&preview.as_str()) && argv.get(2) == Some(&role)) || (argv.get(1) == Some(&launcher.as_str()) && argv.get(2) == Some(&"panel") && argv.get(3) == Some(&role)) {
            return Ok(Running { running: true, foreground: true });
        }
    }
    Ok(Running { running: false, foreground: !foreground.is_empty() })
}

fn title(role: &str) -> String {
    let mut chars = role.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

fn ensure_panels(herdr: &Herdr, state: &mut Value, save: &dyn Fn(&Value) -> Result<(), String>, roles: &[&str], settings: &Settings) -> Result<(), String> {
    let mut anchor: Option<String> = None;
    let workspace = field(&state["binding"], "workspace")?;
    let repo = field(state, "repo")?;
    for role in roles {
        if state["panes"].get(*role).is_some() {
            // Um reinicio do Herdr mantem os ids de pane mas troca os de terminal.
            let refreshed = layouts::panel(herdr, &state["panes"][*role], Path::new(&repo))?;
            state["panes"][*role] = refreshed;
            let pane = state["panes"][*role].clone();
            let mut seen = panel_process(herdr, &pane, role, state, settings)?;
            // O prompt do shell pode ocupar o primeiro plano na partida: espere, nunca interrompa um pane ocupado.
            let deadline = Instant::now() + Duration::from_secs(1);
            while seen.foreground && !seen.running && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
                seen = panel_process(herdr, &pane, role, state, settings)?;
            }
            if seen.running {
                state["panes"][*role]["launch_state"] = json!("running");
                save(state)?;
                continue;
            }
            if seen.foreground {
                return Err(format!("{role} pane is running another command; leaving it untouched"));
            }
            if state["panes"][*role].get("launch_state").and_then(Value::as_str) == Some("starting") {
                return Err(format!("Unconfirmed {role} launch; inspect that pane before retrying"));
            }
        } else {
            let mut pane = match &anchor {
                None => {
                    let created = herdr_call(herdr, &["tab", "create", "--workspace", &workspace, "--cwd", &repo, "--label", "Watchdog starting", "--no-focus"])?;
                    let pane = created.get("root_pane").cloned().ok_or("'root_pane'")?;
                    anchor = Some(field(&pane, "pane_id")?);
                    pane
                }
                Some(anchor) => {
                    let split = herdr_call(herdr, &["pane", "split", anchor, "--direction", "down", "--cwd", &repo, "--no-focus"])?;
                    split.get("pane").cloned().ok_or("'pane'")?
                }
            };
            pane["launch_state"] = json!("owned");
            state["panes"][*role] = pane;
            save(state)?;
        }
        let pane_id = field(&state["panes"][*role], "pane_id")?;
        herdr_call(herdr, &["pane", "rename", &pane_id, &format!("Watchdog {}", title(role))])?;
        let client = field(state, "yazi_client_id")?;
        let argv: Vec<String> = if *role == "files" {
            vec!["yazi".into(), "--client-id".into(), client, repo.clone()]
        } else {
            let mut argv = vec![settings.python.clone(), settings.root.join("watchdog").display().to_string(), "panel".into(), role.to_string(),
                                "--repo".into(), repo.clone(), "--yazi-client-id".into(), client];
            if matches!(*role, "tasks" | "progress" | "agents" | "artifacts") {
                if let Some(file) = state.get("binding_file").and_then(Value::as_str).filter(|f| !f.is_empty()) {
                    argv.extend(["--binding-file".into(), file.to_string()]);
                }
            }
            argv
        };
        state["panes"][*role]["launch_state"] = json!("starting");
        save(state)?;
        herdr_call(herdr, &["pane", "run", &pane_id, &shell_join(&argv)])?;
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let pane = state["panes"][*role].clone();
            if panel_process(herdr, &pane, role, state, settings)?.running {
                state["panes"][*role]["launch_state"] = json!("running");
                save(state)?;
                break;
            }
            if Instant::now() >= deadline {
                return Err(format!("{role} launch was not confirmed; no command was retried"));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

/// O motor portatil nao e daqui (so existe no Python): o sinal para encaminhar sem ter escrito nada.
const DECLINED: &str = "\0declined";

fn identity(error: IdentityError) -> String {
    match error {
        IdentityError::Unsupported(_) => DECLINED.to_string(),
        other => other.to_string(),
    }
}

fn apply(herdr: &Herdr, binding: &Binding, repo: &Path, preset: i64, env: &Env, settings: &Settings) -> Result<(), String> {
    let store = Store::new(settings.state.clone());
    // O vinculo e o pane: o arquivo deste pane (de uma versao antiga, ou um novo) guarda a conversa de agora.
    let key = link::find_stem(store.root(), repo, &binding.pane).unwrap_or_else(|| link::canonical_stem(repo, &binding.pane));
    let _lock = store.lock(&key)?;
    let mut state = store.load(&key, &binding.to_json(), repo, true)?;
    state["binding"] = binding.to_json();
    state["binding_file"] = json!(store.file(&key).display().to_string());
    let save = |state: &Value| store.save(&key, state);
    // O painel do Left Undone ao lado nunca chega aqui: esse caso ja foi encaminhado ao Python.
    state["panes"].as_object_mut().ok_or("'panes'")?.remove("left_undone");
    let mut roles: Vec<&str> = if preset == 4 { vec!["tasks", "progress"] } else { vec!["tasks", "progress", "artifacts"] };
    if env.which("yazi").is_some() && preset != 4 {
        roles.push("files");
    }
    // A posse e conferida antes de criar ou mover qualquer terminal.
    let names: Vec<String> = state["panes"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    for role in names {
        if (role == "artifacts" || role == "files") && !roles.contains(&role.as_str()) {
            continue;
        }
        let refreshed = layouts::panel(herdr, &state["panes"][role.as_str()], repo)?;
        state["panes"][role.as_str()] = refreshed;
    }
    let conversation = herdr_call(herdr, &["pane", "get", &binding.pane])?.get("pane").cloned().ok_or("'pane'")?;
    state["conversation"] = conversation;
    save(&state)?;
    ensure_panels(herdr, &mut state, &save, &roles, settings)?;
    state["operation"] = json!("arranging");
    save(&state)?;
    let mut panes: Panes = state["panes"].as_object().cloned().unwrap_or_default();
    for role in ["artifacts", "files"] {
        if !roles.contains(&role) {
            panes.remove(role);
        }
    }
    let mut conversation = state["conversation"].clone();
    let tab = {
        let mut write = |panes: &Panes, conversation: &Value| -> Result<(), String> {
            for (name, pane) in panes {
                state["panes"][name.as_str()] = pane.clone();
            }
            state["conversation"] = conversation.clone();
            save(&state)
        };
        layouts::arrange(herdr, &mut conversation, &mut panes, preset, &mut write)?
    };
    state["layout"] = json!(preset);
    state["operation"] = json!("ready");
    state["focus_tab"] = json!(tab);
    save(&state)?;
    store.remember(preset)
}

fn print_presets(out: &mut dyn Write) {
    for (number, name, drawing) in layouts::PRESETS {
        let _ = writeln!(out, "{number}. {name}\n{drawing}\n");
    }
}

/// `app.pane_leader`: o lider e o pane (spec #66): `--pane`, senao o pane em que o `watchdog` roda, se ha um
/// agente nele. `None` deixa a escolha da conversa para `--session`, um projeto com uma conversa ou o seletor.
/// Um pane nomeado que sumiu ou nao tem agente e um erro com uma frase.
fn pane_leader(herdr: &Herdr, candidates: &[Binding], args: &Args, pane: Option<&str>, session: Option<&str>, env: &Env) -> Result<Option<Binding>, String> {
    let pane = pane.filter(|p| !p.is_empty());
    if !COMMANDS.contains(&args.command.as_str()) || (session.filter(|s| !s.is_empty()).is_some() && pane.is_none()) {
        return Ok(None);
    }
    let named = pane.is_some();
    let Some(target) = pane.or_else(|| env.raw("HERDR_PANE_ID").filter(|p| !p.is_empty())) else { return Ok(None) };
    match link::leader_binding(herdr, target, candidates) {
        Ok(binding) => Ok(Some(binding)),
        Err(LeaderError::Gone(sentence)) if named => Err(sentence),
        Err(LeaderError::Gone(_)) => Ok(None),
        Err(LeaderError::Other(error)) => Err(identity(error)),
    }
}

pub fn run(argv: &[String], env: &Env, settings: &Settings, out: &mut dyn Write, err: &mut dyn Write) -> Answer {
    if !cfg!(target_os = "linux") || env.raw("HERDR_ENV") != Some("1") {
        return Answer::NotMine;
    }
    let Some(args) = parse(argv) else { return Answer::NotMine };
    disk::set_private_umask();
    if args.list {
        print_presets(out);
        return Answer::Exit(0);
    }
    let requested = args.layout.clone().or_else(|| env.raw("WATCHDOG_LAYOUT").filter(|v| !v.is_empty()).map(String::from)).or(args.preset.clone());
    let preset = match requested.as_deref() {
        None | Some("") => None,
        Some(value) => match preset_number(value) {
            Some(n) => Some(n),
            None => return Answer::NotMine,
        },
    };
    let focused_cwd = match context_value(env, "focused_pane_cwd") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if !s.is_empty() => Some(s),
        Some(Value::String(_)) => None,
        Some(_) => return Answer::NotMine,
    };
    let home = env.home();
    let repo_arg = args.repo.clone().or_else(|| env.get("WATCHDOG_REPO").map(String::from)).or(focused_cwd).map(PathBuf::from).unwrap_or_else(|| env.cwd.clone());
    let repo = pathx::resolve(&pathx::expanduser(&repo_arg, &home));
    let pane = args.pane.clone().or_else(|| env.raw("WATCHDOG_PANE").map(String::from));
    let session = args.session.clone().or_else(|| env.raw("WATCHDOG_SESSION").map(String::from));
    let Some(_) = engine::locate(&lu_roots(env, &home)) else { return Answer::NotMine };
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
    let result = (|| -> Result<Answer, String> {
        let (candidates, _errors) = discover(&motor, &repo).map_err(identity)?;
        let leader = pane_leader(&herdr, &candidates, &args, pane.as_deref(), session.as_deref(), env)?;
        let selected = match leader {
            Some(binding) => Selection::One(binding),
            None => select(&candidates, pane.as_deref(), session.as_deref(), env.raw("CODEX_THREAD_ID")).map_err(identity)?,
        };
        let binding = match selected {
            Selection::One(binding) => binding,
            Selection::ChoiceRequired(choices) if !env.tty => {
                let target = pane.clone().filter(|p| !p.is_empty()).or_else(|| match context_value(env, "focused_pane_id") {
                    Some(Value::String(s)) if !s.is_empty() => Some(s),
                    _ => None,
                });
                let answer = open_selector(&herdr, &repo, target, pane.as_deref(), session.as_deref(), preset)?;
                let _ = choices;
                writeln!(out, "{}", dumps(&answer, COMPACT)).ok();
                return Ok(Answer::Exit(0));
            }
            Selection::ChoiceRequired(choices) => match picker::choose_conversation(&choices) {
                Some(binding) => binding,
                None => return Ok(Answer::Exit(0)),
            },
        };
        // O painel do Left Undone ao lado desta conversa: a prova de que esta vivo e codigo dele.
        let key = binding.key();
        if context.left_undone_state.join(format!("{key}.binding.json")).exists() && context.left_undone_state.join(format!("{key}.pane.json")).exists() {
            return Ok(Answer::NotMine);
        }
        let preset = match preset {
            Some(n) => n,
            None if !env.tty => {
                let answer = open_selector(&herdr, &repo, Some(binding.pane.clone()), Some(&binding.pane), Some(&binding.session), None)?;
                writeln!(out, "{}", dumps(&answer, COMPACT)).ok();
                return Ok(Answer::Exit(0));
            }
            None => match picker::choose_layout(Store::new(settings.state.clone()).preference()) {
                Some(n) => n,
                None => return Ok(Answer::Exit(0)),
            },
        };
        apply(&herdr, &binding, &repo, preset, env, settings)?;
        let name = repo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        writeln!(out, "Watchdog / {name} / {} {} / layout {preset}: {}", binding.kind, binding.pane, layouts::preset(preset).map(|p| p.0).unwrap_or("")).ok();
        writeln!(out, "Layout is ready. Tasks and Progress are interactive; Artifacts retains its preview data source.").ok();
        Ok(Answer::Exit(0))
    })();
    match result {
        Ok(outcome) => outcome,
        Err(message) if message == DECLINED => Answer::NotMine,
        Err(message) => fail(err, message),
    }
}
