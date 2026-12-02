//! Grupo de tarefas do projeto, compartilhado por Tasks, Progress e Curador.
//! O grupo guarda identidades que sobrevivem a prefixo de data e a bloqueio acrescentado.
use crate::edit::strip_date;
use crate::snapshot::{locked, Snapshot, Task};
use crate::{Error, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::pyjson;
use watchdog_base::pytext::is_space;
use watchdog_base::sha256::sha256_hex;

pub fn relative_path(repo: &Path) -> String {
    format!("long-runs/{}.json", sha256_hex(disk::py_path_str(&disk::resolve(repo)).as_bytes()))
}

pub fn record(repo: &Path, root: &StateRoot) -> Result<Option<Value>> {
    let path = root.path().join(relative_path(repo));
    let bytes = match disk::read_regular(&path, disk::MAX_READ) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::os(&e, Some(&path))),
    };
    let text = watchdog_base::pytext::decode_utf8(&bytes).map_err(Error)?;
    let value: Value = serde_json::from_str(text).map_err(|e| Error(e.to_string()))?;
    let group = if value.is_object() { value.get("members").cloned() } else { Some(value.clone()) };
    let valid = group.as_ref().and_then(Value::as_array).is_some_and(|g| {
        let strings: Vec<&str> = g.iter().filter_map(Value::as_str).collect();
        strings.len() == g.len() && strings.iter().collect::<std::collections::HashSet<_>>().len() == strings.len()
    });
    if !valid {
        return Err(Error::new("Grupo do long run inválido"));
    }
    Ok(Some(if value.is_object() { value } else { json!({"members": group}) }))
}

pub fn load(repo: &Path, root: &StateRoot) -> Result<Option<Vec<String>>> {
    Ok(record(repo, root)?.map(|v| v["members"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()))
}

/// `T12 ...` -> `ticket:T12#34` quando o titulo traz exatamente uma issue.
pub fn identity(snapshot: &Snapshot, task: &Task) -> String {
    if snapshot.format_version == 1 && !task.historical {
        return format!("id:{}", task.id);
    }
    // TODOs antigos mudam o ID por posicao a cada movimento. O Watchdog pode
    // prefixar a data de conclusao ou acrescentar um bloqueio; nenhum muda a tarefa.
    let title = strip_date(&task.title).split(" — Blocked: ").next().unwrap_or("").to_string();
    let digits = title.get(1..).map_or(0, |r| r.chars().take_while(|c| c.is_ascii_digit()).count());
    let ticket = title.starts_with('T') && digits > 0 && title[1 + digits..].chars().next().is_some_and(is_space);
    let issues = issue_numbers(&title);
    if ticket && issues.len() == 1 {
        return format!("ticket:{}#{}", &title[..1 + digits], issues[0]);
    }
    format!("title:{title}")
}

/// `re.findall(r'\(#(\d+)\)', text)`.
fn issue_numbers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("(#") {
        let after = &rest[i + 2..];
        let n = after.chars().take_while(|c| c.is_ascii_digit()).count();
        if n > 0 && after[n..].starts_with(')') {
            out.push(after[..n].to_string());
            rest = &after[n + 1..];
        } else {
            rest = &rest[i + 1..];
        }
    }
    out
}

/// Uma vaga por tarefa escolhida; ausente ou ambigua mantem a vaga vazia.
pub fn members<'a>(snapshot: &'a Snapshot, group: &[String]) -> Vec<Option<&'a Task>> {
    let mut by_key: HashMap<String, Vec<&Task>> = HashMap::new();
    for task in &snapshot.tasks {
        by_key.entry(identity(snapshot, task)).or_default().push(task);
    }
    group.iter().map(|k| by_key.get(k).filter(|v| v.len() == 1).map(|v| v[0])).collect()
}

pub fn store_record(repo: &Path, root: &StateRoot, value: &Value) -> Result<()> {
    root.write_atomic(relative_path(repo), pyjson::dumps(value, pyjson::STATE).as_bytes()).map_err(|e| Error::os(&e, None))
}

pub fn save(snapshot: &Snapshot, selected: &[String], root: &StateRoot) -> Result<Vec<String>> {
    let _lock = locked(&snapshot.repo, root)?;
    snapshot.assert_current()?;
    let group: Vec<String> = snapshot.selected(selected)?.into_iter().map(|t| identity(snapshot, t)).collect();
    if members(snapshot, &group).iter().any(Option::is_none) {
        return Err(Error::new("A seleção contém uma tarefa ambígua no TODO.md"));
    }
    store_record(&snapshot.repo, root, &json!(group))?;
    Ok(group)
}

/// Limpa o grupo medido e a meta, preservando o que outras ferramentas guardaram.
pub fn reset(repo: &Path, root: &StateRoot) -> Result<()> {
    let repo = disk::resolve(repo);
    let _lock = locked(&repo, root)?;
    let mut state = record(&repo, root)?.unwrap_or_else(|| json!({}));
    state["members"] = json!([]);
    if let Some(map) = state.as_object_mut() {
        for field in ["base", "integration_branch", "goal", "modes", "notices"] {
            map.shift_remove(field);
        }
    }
    store_record(&repo, root, &state)
}
