//! Read-only project membership for held delivery panels. Entrega receives pane ids,
//! never executor registry or leader knowledge (#95 lines 23–24).
use serde_json::Value;
use std::{collections::HashSet, path::Path};
use watchdog_base::{disk, git, herdr::Herdr, process::Process};

fn read(path: &Path) -> Value {
    disk::read_regular(path, disk::MAX_READ)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}
pub fn project_panes(process: &Process, repo: &Path, file: Option<&Path>) -> HashSet<String> {
    let mut panes = HashSet::new();
    if let Some(file) = file {
        let state = read(file);
        if state["repo"]
            .as_str()
            .is_some_and(|s| disk::resolve(Path::new(s)) == disk::resolve(repo))
        {
            if let Some(pane) = state["binding"]["pane"].as_str().filter(|s| !s.is_empty()) {
                panes.insert(pane.to_string());
            }
        }
    }
    let registry = read(&repo.join(".watchdog/executors.json"));
    if registry["version"].as_f64() == Some(1.0) && registry["project"].as_str() == repo.to_str() {
        if let Some(records) = registry["executors"].as_array() {
            for row in records {
                if let Some(pane) = row["pane"].as_str().filter(|s| !s.is_empty()) {
                    panes.insert(pane.to_string());
                }
            }
        }
    }
    let api = Herdr::new(process.herdr_bin(), None);
    let Ok(workspaces) = api.workspace_list() else {
        return panes;
    };
    let key = git::repository_key(repo);
    for workspace in workspaces["workspaces"].as_array().into_iter().flatten() {
        let Some(checkout) = workspace["worktree"]["checkout_path"]
            .as_str()
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if git::repository_key(Path::new(checkout)) != key {
            continue;
        }
        let Some(id) = workspace["workspace_id"].as_str() else {
            continue;
        };
        if let Ok(reply) = api.pane_list(id) {
            for pane in reply["panes"].as_array().into_iter().flatten() {
                if let Some(id) = pane["pane_id"].as_str().filter(|s| !s.is_empty()) {
                    panes.insert(id.to_string());
                }
            }
        }
    }
    panes
}
