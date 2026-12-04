//! The Tasks shortcut opens notes without adding an editor to the managed layout.
use crate::{launcher::shell_join, layouts::field};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use watchdog_base::{disk, herdr::Herdr, store::Store};
use watchdog_despacho::selection::Context;

pub fn open(context: &Context) -> Result<String, String> {
    let leader = context.leader()?;
    let process = &context.process;
    let session = process.env.get("WATCHDOG_SESSION");
    let api = Herdr::new(process.herdr_bin(), session.map(str::to_string));
    let socket = match session {
        Some(s) => process
            .env
            .home()
            .join(".config/herdr/sessions")
            .join(s)
            .join("herdr.sock"),
        None => process
            .env
            .get("HERDR_SOCKET_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| process.env.home().join(".config/herdr/herdr.sock")),
    };
    let file = context
        .binding_file
        .as_ref()
        .ok_or("No conversation binding")?;
    let store = Store::new(disk::StateRoot::new(
        file.parent().ok_or("No binding folder")?.to_path_buf(),
    ));
    let _lock = store.lock(
        file.file_stem()
            .and_then(|s| s.to_str())
            .ok_or("No binding name")?,
    )?;
    let notes = context.repo.join("docs/notes/session-notes.md");
    let listed = api
        .pane_list(&leader.workspace)
        .map_err(|e| e.to_string())?;
    let panes = listed["panes"].as_array().ok_or("No panes in workspace")?;
    for pane in panes {
        let id = field(pane, "pane_id")?;
        let info = api.process_info(&id).map_err(|e| e.to_string())?;
        if let Some(processes) = info["process_info"]["foreground_processes"].as_array() {
            for editor in processes {
                let Some(argv) = editor["argv"].as_array() else {
                    continue;
                };
                if argv
                    .first()
                    .and_then(|v| v.as_str())
                    .and_then(|v| Path::new(v).file_name())
                    != Some(std::ffi::OsStr::new("nvim"))
                {
                    continue;
                }
                let cwd = editor["cwd"]
                    .as_str()
                    .or(pane["foreground_cwd"].as_str())
                    .or(pane["cwd"].as_str())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| context.repo.clone());
                if argv
                    .iter()
                    .skip(1)
                    .filter_map(|v| v.as_str())
                    .filter(|s| !s.starts_with('-'))
                    .any(|arg| disk::resolve(&cwd.join(arg)) == notes)
                {
                    api.pane_focus(&socket, &id).map_err(|e| e.to_string())?;
                    return Ok(format!("Session Notes aberto · {id}"));
                }
            }
        }
    }
    if !notes.exists() {
        let template = fs::read_to_string(
            process
                .root
                .as_ref()
                .ok_or("No Watchdog root")?
                .join("docs/templates/session-notes.md"),
        )
        .map_err(|e| e.to_string())?;
        fs::create_dir_all(notes.parent().unwrap()).map_err(|e| e.to_string())?;
        match OpenOptions::new().write(true).create_new(true).open(&notes) {
            Ok(mut file) => {
                let body = if template.starts_with("<!--") {
                    template
                        .split_once("-->")
                        .map(|(_, body)| body.trim_start())
                        .unwrap_or(&template)
                } else {
                    &template
                };
                file.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    let anchor = panes
        .iter()
        .find(|p| p["pane_id"].as_str() == process.env.get("HERDR_PANE_ID"))
        .or_else(|| {
            panes
                .iter()
                .find(|p| p["pane_id"].as_str() == Some(&leader.pane))
        })
        .ok_or("No pane in the project's workspace")?;
    let created = api
        .pane_split_down(
            &field(anchor, "pane_id")?,
            &context.repo.display().to_string(),
        )
        .map_err(|e| e.to_string())?;
    let id = field(&created["pane"], "pane_id")?;
    api.pane_rename(&id, "Session Notes")
        .map_err(|e| e.to_string())?;
    api.pane_run(
        &id,
        &shell_join(&["nvim".into(), notes.display().to_string()]),
    )
    .map_err(|e| e.to_string())?;
    api.pane_focus(&socket, &id).map_err(|e| e.to_string())?;
    Ok(format!("Session Notes aberto · {id}"))
}

/// Open rollout controls outside the Tasks pane so it can be restarted safely.
pub fn versions(context: &Context) -> Result<String, String> {
    let process = &context.process;
    let api = Herdr::new(process.herdr_bin(), process.env.get("WATCHDOG_SESSION").map(str::to_string));
    let anchor = process.env.get("HERDR_PANE_ID").ok_or("No Tasks pane")?;
    let pane = api.pane_split_down(anchor, &context.repo.display().to_string()).map_err(|e| e.to_string())?;
    let id = field(&pane["pane"], "pane_id")?;
    let root = process.root.as_ref().ok_or("No Watchdog root")?;
    api.pane_run(&id, &shell_join(&[process.python.clone(), root.join("watchdog").display().to_string(), "versions".into(), "manage".into()])).map_err(|e| e.to_string())?;
    let socket = match process.env.get("WATCHDOG_SESSION") {
        Some(session) => process.env.home().join(".config/herdr/sessions").join(session).join("herdr.sock"),
        None => process.env.get("HERDR_SOCKET_PATH").map(PathBuf::from).unwrap_or_else(|| process.env.home().join(".config/herdr/herdr.sock")),
    };
    api.pane_focus(&socket, &id).map_err(|e| e.to_string())?;
    Ok(format!("Versões aberto · {id}"))
}
