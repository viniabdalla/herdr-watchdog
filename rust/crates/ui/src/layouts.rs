//! Os quatro presets de layout, aplicados movendo terminais que ja existem (nunca recriando)
//! (DRAWERS.md, Paineis UI: "reutilizacao de terminais"; porta de `watchdog_app/layouts.py`).
//!
//! Nunca faz (testado): mudar o layout antes de conferir todos os terminais (conjunto incompleto,
//! ids repetidos ou terminal trocado sao recusados antes de mover qualquer coisa); criar terminal.
use serde_json::{Map, Value};
use std::path::Path;
use watchdog_base::herdr::Herdr;

pub const PRESETS: [(i64, &str, &str); 4] = [
    (1, "Right column", "conversation     | tasks\n                 | progress\n                 | artifacts\n                 | files"),
    (2, "Column + bottom strip", "conversation     | tasks\n                 | progress\n-----------------+---------\nartifacts | files"),
    (3, "Separate Watchdog tab", "TAB 1: conversation\n\nTAB 2:\ntasks     | progress\n----------+---------\nartifacts | files"),
    (4, "Slim column + tab", "TAB 1:\nconversation | tasks\n             | progress\n\nTAB 2:\nartifacts | files"),
];

pub fn preset(number: i64) -> Option<(&'static str, &'static str)> {
    PRESETS.iter().find(|p| p.0 == number).map(|p| (p.1, p.2))
}

pub type Panes = Map<String, Value>;

/// `KeyError`: o Python mostra o nome da chave entre aspas simples.
pub fn field(value: &Value, key: &str) -> Result<String, String> {
    match value.get(key) {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => Ok(other.to_string()),
        None => Err(format!("'{key}'")),
    }
}

fn failed(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// `Herdr.checked`: o terminal do pane e o mesmo de quando foi registrado.
pub fn checked(herdr: &Herdr, pane: &Value) -> Result<Value, String> {
    let live = herdr.call(["pane", "get", &field(pane, "pane_id")?]).map_err(failed)?;
    let live = live.get("pane").cloned().ok_or("'pane'")?;
    if field(&live, "terminal_id")? != field(pane, "terminal_id")? {
        return Err("Pane terminal changed; refusing to rearrange it".into());
    }
    Ok(live)
}

fn inside(root: &Path, value: Option<&Value>) -> bool {
    match value.and_then(Value::as_str).filter(|v| !v.is_empty()) {
        Some(path) => watchdog_base::disk::resolve(Path::new(path)).starts_with(root),
        None => false,
    }
}

/// `Herdr.panel`: o registro de um painel, atualizado quando o Herdr o restaurou depois de reiniciar
/// (mesmo pane, mesma aba, ainda dentro do projeto); qualquer outra coisa e "trocado" e recusado.
pub fn panel(herdr: &Herdr, pane: &Value, repo: &Path) -> Result<Value, String> {
    let live = herdr.call(["pane", "get", &field(pane, "pane_id")?]).map_err(failed)?;
    let live = live.get("pane").cloned().ok_or("'pane'")?;
    if live.get("terminal_id") == pane.get("terminal_id") && live.get("terminal_id").is_some() {
        return Ok(pane.clone());
    }
    let root = watchdog_base::disk::resolve(repo);
    let near = inside(&root, live.get("cwd")) || inside(&root, live.get("foreground_cwd"));
    if live.get("tab_id") != pane.get("tab_id") || !near {
        return Err(format!("Panel {} was replaced by another terminal; reopen Watchdog panels", field(pane, "pane_id")?));
    }
    let mut restored = pane.clone();
    restored["terminal_id"] = live.get("terminal_id").cloned().ok_or("'terminal_id'")?;
    restored["restored_from"] = pane.get("terminal_id").cloned().ok_or("'terminal_id'")?;
    Ok(restored)
}

fn merge(into: &mut Value, from: &Value) {
    if let (Some(into), Some(from)) = (into.as_object_mut(), from.as_object()) {
        for (key, value) in from {
            into.insert(key.clone(), value.clone());
        }
    }
}

struct Move<'a> {
    herdr: &'a Herdr,
    workspace: String,
}

impl Move<'_> {
    #[allow(clippy::too_many_arguments)]
    fn run(&self, panes: &mut Panes, save: &mut dyn FnMut(&Panes, &Value) -> Result<(), String>, conversation: &Value, name: &str,
           tab: Option<&str>, dest: Option<&str>, direction: &str, ratio: f64, new_label: Option<&str>) -> Result<String, String> {
        let reference = panes.get(name).cloned().ok_or_else(|| format!("'{name}'"))?;
        checked(self.herdr, &reference)?;
        let mut args: Vec<String> = vec!["pane".into(), "move".into(), field(&reference, "pane_id")?];
        match new_label {
            Some(label) => args.extend(["--new-tab".into(), "--workspace".into(), self.workspace.clone(), "--label".into(), label.into()]),
            None => args.extend([
                "--tab".into(), tab.unwrap_or_default().into(), "--target-pane".into(), dest.unwrap_or_default().into(),
                "--split".into(), direction.into(), "--ratio".into(), py_float(ratio),
            ]),
        }
        args.push("--no-focus".into());
        let result = self.herdr.call(&args).map_err(failed)?;
        let result = result.get("move_result").cloned().ok_or("'move_result'")?;
        if result.get("changed").and_then(Value::as_bool) != Some(true) {
            return Err("Herdr did not move the panel; layout stopped without retrying".into());
        }
        let mut updated = reference;
        merge(&mut updated, result.get("pane").ok_or("'pane'")?);
        let id = field(&updated, "pane_id")?;
        panes.insert(name.to_string(), updated);
        save(panes, conversation)?;
        Ok(id)
    }
}

/// `str(float)` do Python para as razoes usadas (0.64, 0.25, 0.3333333333333333...): a forma mais curta que volta ao mesmo numero.
fn py_float(value: f64) -> String {
    format!("{value:?}")
}

/// `layouts.arrange`: devolve a aba a focar. `save` grava o estado depois de cada mudanca.
pub fn arrange(
    herdr: &Herdr,
    conversation: &mut Value,
    panes: &mut Panes,
    preset_number: i64,
    save: &mut dyn FnMut(&Panes, &Value) -> Result<(), String>,
) -> Result<String, String> {
    if preset(preset_number).is_none() {
        return Err("Choose layout 1, 2, 3 or 4".into());
    }
    if !["tasks", "progress", "artifacts"].iter().all(|k| panes.contains_key(*k)) {
        return Err("Watchdog panel set is incomplete".into());
    }
    let mut ids = vec![field(conversation, "pane_id")?];
    for pane in panes.values() {
        ids.push(field(pane, "pane_id")?);
    }
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    if unique.len() != ids.len() {
        return Err("Pane ownership is ambiguous".into());
    }
    // Todos os terminais sao conferidos antes da primeira mutacao.
    let live = checked(herdr, conversation)?;
    for pane in panes.values() {
        checked(herdr, pane)?;
    }
    let workspace = field(&live, "workspace_id")?;
    let current = herdr.call(["pane", "list", "--workspace", &workspace]).map_err(failed)?;
    let current = current.get("panes").and_then(Value::as_array).cloned().ok_or("'panes'")?;
    let mut unknown = false;
    for pane in &current {
        if field(pane, "tab_id")? == field(&live, "tab_id")? && !ids.contains(&field(pane, "pane_id")?) {
            unknown = true;
        }
    }
    let mut live = live;
    if unknown {
        let result = herdr
            .call(["pane", "move", &field(&live, "pane_id")?, "--new-tab", "--workspace", &workspace, "--label", "Watchdog conversation", "--no-focus"])
            .map_err(failed)?;
        let result = result.get("move_result").cloned().ok_or("'move_result'")?;
        let pane = result.get("pane").cloned().ok_or("'pane'")?;
        merge(conversation, &pane);
        live = pane;
        save(panes, conversation)?;
    }
    let target = field(&live, "tab_id")?;
    let live_pane = field(&live, "pane_id")?;
    let mover = Move { herdr, workspace: workspace.clone() };
    macro_rules! mv {
        ($name:expr) => { mv!($name, None, None, "right", 0.5, None) };
        ($name:expr, $tab:expr, $dest:expr, $dir:expr, $ratio:expr, $label:expr) => {
            mover.run(panes, save, &conversation.clone(), $name, $tab, $dest, $dir, $ratio, $label)?
        };
    }
    // O Herdr 0.9.1 ignora mover dentro da mesma aba: os paineis conhecidos vao para uma aba
    // temporaria propria e o layout e refeito em volta da conversa, que nao se mexe.
    let first = panes.keys().next().cloned().ok_or("Watchdog panel set is incomplete")?;
    let anchor = mv!(&first, None, None, "right", 0.5, Some("Watchdog staging"));
    let staging = field(&panes[&first], "tab_id")?;
    let names: Vec<String> = panes.keys().cloned().collect();
    for name in &names {
        if *name != first {
            mv!(name, Some(&staging), Some(&anchor), "down", 0.5, None);
        }
    }
    let has = |panes: &Panes, name: &str| panes.contains_key(name);
    let focus;
    match preset_number {
        1 => {
            let tasks = mv!("tasks", Some(&target), Some(&live_pane), "right", 0.64, None);
            let progress = mv!("progress", Some(&target), Some(&tasks), "down", 0.25, None);
            let artifacts = mv!("artifacts", Some(&target), Some(&progress), "down", 1.0 / 3.0, None);
            if has(panes, "files") {
                mv!("files", Some(&target), Some(&artifacts), "down", 0.5, None);
            }
            focus = target.clone();
        }
        2 => {
            if has(panes, "files") {
                let files = mv!("files", Some(&target), Some(&live_pane), "down", 0.68, None);
                let artifacts = mv!("artifacts", Some(&target), Some(&files), "right", 0.32, None);
                herdr.call(["pane", "swap", "--source-pane", &files, "--target-pane", &artifacts]).map_err(failed)?;
            } else {
                mv!("artifacts", Some(&target), Some(&live_pane), "down", 0.68, None);
            }
            let tasks = mv!("tasks", Some(&target), Some(&live_pane), "right", 0.64, None);
            mv!("progress", Some(&target), Some(&tasks), "down", 0.5, None);
            focus = target.clone();
        }
        3 => {
            let tasks = mv!("tasks", None, None, "right", 0.5, Some("Watchdog panels"));
            let dashboard = field(&panes["tasks"], "tab_id")?;
            let progress = mv!("progress", Some(&dashboard), Some(&tasks), "right", 0.5, None);
            mv!("artifacts", Some(&dashboard), Some(&tasks), "down", 0.5, None);
            if has(panes, "files") {
                mv!("files", Some(&dashboard), Some(&progress), "down", 0.5, None);
            }
            focus = dashboard;
        }
        _ => {
            let tasks = mv!("tasks", Some(&target), Some(&live_pane), "right", 0.7, None);
            mv!("progress", Some(&target), Some(&tasks), "down", 0.5, None);
            let artifacts = mv!("artifacts", None, None, "right", 0.5, Some("Watchdog files"));
            focus = target.clone();
            if has(panes, "files") {
                let tab = field(&panes["artifacts"], "tab_id")?;
                mv!("files", Some(&tab), Some(&artifacts), "right", 0.4, None);
            }
        }
    }
    if has(panes, "agents") {
        let tab = field(&panes["tasks"], "tab_id")?;
        let progress = field(&panes["progress"], "pane_id")?;
        mv!("agents", Some(&tab), Some(&progress), "down", 0.5, None);
    }
    if has(panes, "left_undone") {
        let neighbor = if has(panes, "files") { panes["files"].clone() } else { panes["artifacts"].clone() };
        let (tab, pane) = (field(&neighbor, "tab_id")?, field(&neighbor, "pane_id")?);
        mv!("left_undone", Some(&tab), Some(&pane), "right", 0.62, None);
    }
    for pane in panes.values() {
        checked(herdr, pane)?;
    }
    herdr.call(["tab", "focus", &focus]).map_err(failed)?;
    Ok(focus)
}
