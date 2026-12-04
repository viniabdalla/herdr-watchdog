//! Artifact panel data and activation. Attribution and path/receiver rules stay in Curador.
use serde_json::Value;
use std::{path::Path, process::Command, time::Duration};
use watchdog_base::{disk, exec, herdr::Herdr, process::Process};
use watchdog_identidade::{engine::Engine, link, roots, Context};

pub fn evidence(process: &Process, repo: &Path, file: &Path) -> Result<Value, String> {
    let api = Herdr::new(process.herdr_bin(), None);
    let home = process.env.home();
    let context = Context {
        home: home.clone(),
        left_undone_state: roots::lu_state(&process.env, &home),
    };
    let motor = Engine::new(&api, &context);
    let mut binding = link::panel_leader(file, repo, &motor).map_err(|e| e.to_string())?;
    crate::artifacts::discover(repo, &mut || {
        binding = link::refresh_leader(&binding, repo, &motor)?;
        Ok(binding.clone())
    })
    .map_err(|e| e.to_string())
}

pub fn reveal(process: &Process, repo: &Path, file: Option<&Path>, client: Option<&str>, name: &str) -> Result<(), String> {
    let path = crate::artifacts::safe_path(repo, &Value::String(name.into()))
        .filter(|p| p.is_file())
        .ok_or("Artifact must be an existing file inside this project")?;
    let client = client
        .filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit()) && c.parse::<u64>().is_ok_and(|n| n > 0))
        .ok_or("No linked Files pane; start it with a unique Yazi client ID")?;
    if let Some(file) = file {
        // Resolve the leader now, then check the owned Files pane and foreground Yazi.
        let api = Herdr::new(process.herdr_bin(), None);
        link::linked_leader(file, repo, &api).map_err(|e| e.to_string())?;
        let data: Value = serde_json::from_slice(&disk::read_regular(file, disk::MAX_READ).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if data["yazi_client_id"].as_str() != Some(client) {
            return Err("Files client differs from linked binding".into());
        }
        let pane = data["panes"].get("files").ok_or("Abra o painel Files com Yazi para revelar o arquivo.")?;
        let pane = api.panel(pane, repo).map_err(|e| e.to_string())?;
        let id = pane["pane_id"].as_str().ok_or("Missing Files pane ID")?;
        let processes = api.process_info(id).map_err(|e| e.to_string())?;
        let owned = processes["process_info"]["foreground_processes"].as_array().is_some_and(|items| {
            items.iter().any(|p| {
                p["pid"] != processes["process_info"]["shell_pid"]
                    && p["name"].as_str() == Some("yazi")
                    && p["argv"].as_array().is_some_and(|argv| {
                        argv.iter()
                            .position(|a| a == "--client-id")
                            .and_then(|i| argv.get(i + 1))
                            .and_then(Value::as_str)
                            == Some(client)
                    })
            })
        });
        if !owned {
            return Err("Linked Files pane is not running its owned Yazi client".into());
        }
    }
    let ya = process.env.which("ya").ok_or("Yazi CLI (ya) is not installed")?;
    let output = exec::run(Command::new(ya).args(["emit-to", client, "reveal"]).arg(path), Duration::from_secs(3)).map_err(|e| format!("{e:?}"))?;
    if output.code != Some(0) {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(())
}
