//! Native plugin pane entry: persist its leader link and ownership before starting a screen.
use serde_json::Value;
use std::path::PathBuf;
use watchdog_base::{disk, herdr::Herdr, process::Process, route::Answer, store::Store};
use watchdog_identidade::{
    discover,
    engine::Engine,
    link, pathx, roots,
    select::{select_project, Selection},
    Context,
};

pub fn run(args: &[String], process: &Process) -> Answer {
    if !process.env.tty || process.env.get("WATCHDOG_FULL_CONTROLS") == Some("1") {
        return Answer::NotMine;
    }
    let Some(role @ ("tasks" | "progress" | "artifacts")) = args.get(1).map(String::as_str) else {
        return Answer::NotMine;
    };
    let context: Value = serde_json::from_str(process.env.get("HERDR_PLUGIN_CONTEXT_JSON").unwrap_or("{}")).unwrap_or(Value::Null);
    let mut repo = process
        .env
        .get("WATCHDOG_REPO")
        .or_else(|| context["focused_pane_cwd"].as_str())
        .map(PathBuf::from)
        .unwrap_or_else(|| process.env.cwd.clone());
    let mut i = 2;
    while i < args.len() {
        if args[i] != "--repo" {
            return Answer::NotMine;
        }
        let Some(value) = args.get(i + 1) else {
            return Answer::NotMine;
        };
        repo = PathBuf::from(value);
        i += 2;
    }
    let home = process.env.home();
    if watchdog_identidade::engine::locate(&roots::lu_roots(&process.env, &home)).is_none() {
        return Answer::NotMine;
    }
    let repo = disk::resolve(&pathx::expanduser(&repo, &home));
    let result = (|| -> Result<Option<PathBuf>, String> {
        let ctx = Context {
            home: home.clone(),
            left_undone_state: roots::lu_state(&process.env, &home),
        };
        let api = Herdr::new(process.herdr_bin(), None);
        let motor = Engine::new(&api, &ctx);
        let (candidates, errors) = discover(&motor, &repo).map_err(|e| e.to_string())?;
        let pane = process.env.get("WATCHDOG_PANE").or_else(|| {
            if process.env.get("WATCHDOG_SESSION").is_none() {
                context["focused_pane_id"].as_str()
            } else {
                None
            }
        });
        let binding = match pane.map(|p| link::leader_binding(&api, p, &candidates)) {
            Some(Ok(binding)) => Some(binding),
            Some(Err(link::LeaderError::Other(e))) => return Err(e.to_string()),
            _ => None,
        };
        let binding = match binding {
            Some(binding) => binding,
            None => match select_project(&candidates, process.env.get("WATCHDOG_PANE"), process.env.get("WATCHDOG_SESSION"), None, &repo, &errors).map_err(|e| e.to_string())? {
                Selection::One(binding) => binding,
                Selection::ChoiceRequired(choices) if process.env.tty => match crate::picker::choose_conversation(&choices) {
                    Some(binding) => binding,
                    None => return Ok(None),
                },
                Selection::ChoiceRequired(_) => return Err("Choose a conversation in a terminal".into()),
            },
        };
        let store = Store::new(process.state_root());
        let key = link::find_stem(store.root(), &repo, &binding.pane).unwrap_or_else(|| link::canonical_stem(&repo, &binding.pane));
        let file = store.file(&key);
        let _held = store.lock(&key)?;
        let mut state = store.load(&key, &binding.to_json(), &repo, true)?;
        state["binding"] = binding.to_json();
        state["binding_file"] = Value::String(file.to_string_lossy().into_owned());
        if let Some(pane) = process.env.get("HERDR_PANE_ID") {
            let panel = api.pane_get(pane).map_err(|e| e.to_string())?;
            if let Some(existing) = state["panes"].get(role) {
                if existing["pane_id"] != pane {
                    return Err("A bound panel already exists; reopen it instead of replacing ownership".into());
                }
            }
            state["panes"][role] = panel["pane"].clone();
        }
        store.save(&key, &state)?;
        Ok(Some(file))
    })();
    match result {
        Ok(None) => Answer::Exit(0),
        Ok(Some(file)) => {
            let panel_args = vec![
                "panel".into(),
                role.into(),
                "--repo".into(),
                repo.to_string_lossy().into_owned(),
                "--binding-file".into(),
                file.to_string_lossy().into_owned(),
            ];
            match role {
                "tasks" => crate::tasks::handle(&panel_args, process),
                "progress" => crate::progress::run(&panel_args, process),
                _ => crate::artifacts::run(&panel_args, process),
            }
        }
        Err(e) => Answer::Done {
            code: 1,
            stdout: vec![],
            stderr: format!("Watchdog: {e}\n").into_bytes(),
        },
    }
}
