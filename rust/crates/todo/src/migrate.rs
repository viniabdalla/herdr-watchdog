//! Migracoes explicitas e revisaveis do TODO.md. Nunca reescreve um registro de execucoes.
//!
//! Esta gaveta nao abre o registro de execucoes da geracao 1. Quem sabe quais
//! execucoes ainda estao abertas entrega a lista pronta por [`BlockedRuns`]; o
//! binario do Watchdog nao tem esse conhecimento e, por isso, encaminha ao
//! Python os caminhos `preview` e `apply` (ver `cli`).
use crate::edit::replace_locked;
use crate::format::{self, canonical_id, Values, FIELDS};
use crate::snapshot::{locked, Snapshot, Task};
use crate::{Error, Result};
use serde_json::{json, Map, Value};
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::pyjson;
use watchdog_base::pytext::{decode_utf8, splitlines, splitlines_keepends, strip};

/// Dado o tipo da migracao (`legacy`/`identity`) e os IDs antigos, devolve as
/// execucoes inacabadas que a bloqueiam.
pub type BlockedRuns<'a> = &'a dyn Fn(&str, &[String]) -> Result<Vec<String>>;

const PROPOSAL_KEYS: [&str; 7] = ["version", "kind", "repo", "source_digest", "original", "tasks", "blocked_runs"];
const TASK_KEYS: [&str; 9] = ["old_id", "id", "title", "summary", "execution", "acceptance", "origin", "reference", "reason"];

pub fn details(snapshot: &Snapshot, task: &Task) -> String {
    let text = decode_utf8(&snapshot.raw).unwrap_or("");
    let lines = splitlines(text);
    let body: Vec<&str> =
        lines[task.start + 1..task.end].iter().map(|l| l.strip_prefix("  ").unwrap_or(l)).collect();
    strip(&body.join("\n")).to_string()
}

fn declared(snapshot: &Snapshot, task: &Task, label: &str) -> String {
    for line in splitlines(&details(snapshot, task)) {
        if let Some(rest) = line.strip_prefix(&format!("{label}:")) {
            return strip(rest).to_string();
        }
    }
    String::new()
}

pub fn preview(snapshot: &Snapshot, task_id: Option<&str>, new_id: Option<&str>, blocked: BlockedRuns) -> Result<Value> {
    let mut tasks: Vec<Value> = Vec::new();
    let kind;
    if snapshot.format_version == 1 {
        let Some(task_id) = task_id else {
            return Err(Error::new("TODO já migrado; mudança de identidade exige ID explícito"));
        };
        let selected: Vec<&Task> = snapshot.tasks.iter().filter(|t| t.id == task_id && !t.historical).collect();
        if selected.len() != 1 {
            return Err(Error::new("ID não encontrado para mudança de identidade"));
        }
        let task = selected[0];
        let new_id = new_id.map(str::to_string).unwrap_or_else(disk::uuid4);
        let retired = snapshot.retired_ids();
        if !canonical_id(&new_id) || retired.iter().any(|r| **r == new_id) || snapshot.tasks.iter().any(|t| t.id == new_id) {
            return Err(Error::new("ID inválido, existente ou aposentado; revisar identidade"));
        }
        let mut entry = Map::new();
        entry.insert("old_id".into(), json!(task.id));
        entry.insert("id".into(), json!(new_id));
        entry.insert("title".into(), json!(task.title));
        for (_, name) in FIELDS.iter().filter(|(_, n)| *n != "id") {
            entry.insert((*name).into(), json!(task.field(name)));
        }
        tasks.push(Value::Object(entry));
        kind = "identity";
    } else {
        if task_id.is_some() || new_id.is_some() {
            return Err(Error::new("Mudança de identidade requer primeiro migração explícita do formato antigo"));
        }
        kind = "legacy";
        for task in snapshot.tasks.iter().filter(|t| !t.done) {
            tasks.push(json!({
                "old_id": task.id, "id": disk::uuid4(), "title": task.title,
                "summary": declared(snapshot, task, "Resumo"), "execution": details(snapshot, task),
                "acceptance": declared(snapshot, task, "Aceite"), "origin": "legado-nao-confirmado",
                "reference": "", "reason": "",
            }));
        }
    }
    let old_ids: Vec<String> = tasks.iter().map(|t| t["old_id"].as_str().unwrap_or("").to_string()).collect();
    Ok(json!({
        "version": 1, "kind": kind, "repo": disk::py_path_str(&snapshot.repo), "source_digest": snapshot.digest,
        "original": snapshot.text(), "tasks": tasks, "blocked_runs": blocked(kind, &old_ids)?,
    }))
}

fn invalid(message: &str) -> Error {
    Error(message.to_string())
}

/// Valida a proposta contra a origem exata e devolve os bytes candidatos.
pub fn render(snapshot: &Snapshot, proposal: &Value) -> Result<Vec<u8>> {
    let stale = || invalid("TODO proposta inválida ou origem alterada (changed); gere nova prévia");
    let Some(map) = proposal.as_object() else { return Err(stale()) };
    let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut expected = PROPOSAL_KEYS.to_vec();
    expected.sort_unstable();
    if keys != expected
        || map["version"].as_u64() != Some(1)
        || map["repo"].as_str() != Some(&disk::py_path_str(&snapshot.repo))
        || map["source_digest"].as_str() != Some(&snapshot.digest)
        || map["original"].as_str() != Some(snapshot.text())
    {
        return Err(stale());
    }
    let kind = map["kind"].as_str().unwrap_or("");
    if kind != if snapshot.format_version == 1 { "identity" } else { "legacy" } {
        return Err(invalid("TODO tipo de migração incompatível com o formato de origem"));
    }
    let (Some(entries), Some(_)) = (map["tasks"].as_array(), map["blocked_runs"].as_array()) else {
        return Err(invalid("TODO esquema de proposta inválido"));
    };
    let mut by_id: Vec<(&str, Values, &Map<String, Value>)> = Vec::new();
    let mut new_ids: Vec<&str> = Vec::new();
    for entry in entries {
        let bad = || invalid("TODO campos ou IDs da proposta inválidos/duplicados");
        let Some(obj) = entry.as_object() else { return Err(bad()) };
        let mut ekeys: Vec<&str> = obj.keys().map(String::as_str).collect();
        ekeys.sort_unstable();
        let mut want = TASK_KEYS.to_vec();
        want.sort_unstable();
        if ekeys != want || obj.values().any(|v| !v.is_string()) {
            return Err(bad());
        }
        let id = obj["id"].as_str().unwrap();
        let old = obj["old_id"].as_str().unwrap();
        if !canonical_id(id) || by_id.iter().any(|(o, _, _)| *o == old) || new_ids.contains(&id) {
            return Err(bad());
        }
        let mut values = Values::default();
        for (k, v) in obj {
            values.set(k, v.as_str().unwrap().to_string());
        }
        by_id.push((old, values, obj));
        new_ids.push(id);
    }
    let source: Vec<&Task> =
        snapshot.tasks.iter().filter(|t| !t.historical && (kind == "identity" || !t.done)).collect();
    let source_ids: Vec<&str> = source.iter().map(|t| t.id.as_str()).collect();
    if kind == "legacy" {
        let mut a: Vec<&str> = source_ids.clone();
        let mut b: Vec<&str> = by_id.iter().map(|(o, _, _)| *o).collect();
        a.sort_unstable();
        b.sort_unstable();
        if a != b {
            return Err(invalid("TODO migração deve preservar todas as tarefas abertas"));
        }
    }
    if kind == "identity" && (by_id.is_empty() || !by_id.iter().all(|(o, _, _)| source_ids.contains(o))) {
        return Err(invalid("TODO mudança de identidade exige tarefas existentes explícitas"));
    }
    let retired = snapshot.retired_ids();
    if kind == "identity" && new_ids.iter().any(|n| source_ids.contains(n) || retired.iter().any(|r| r.as_str() == *n)) {
        return Err(invalid("TODO ID existente ou aposentado; mudança de identidade inválida"));
    }
    for (old_id, entry, _) in &by_id {
        let task = source.iter().find(|t| t.id == *old_id).unwrap();
        if entry.get("title") != task.title {
            return Err(invalid("TODO migração preserva títulos; revise a redação depois de migrar"));
        }
        if kind == "legacy" {
            let original = details(snapshot, task);
            if !original.is_empty() && !entry.get("execution").contains(&original) {
                return Err(invalid("TODO instruções originais devem ser preservadas integralmente na Execução"));
            }
        } else if FIELDS.iter().filter(|(_, n)| *n != "id").any(|(_, n)| entry.get(n) != task.field(n)) {
            return Err(invalid("TODO mudança de identidade não pode alterar o conteúdo da tarefa"));
        }
    }
    let text = snapshot.text();
    let mut lines: Vec<String> = splitlines_keepends(text).iter().map(|s| s.to_string()).collect();
    let newline = if snapshot.raw.windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
    for task in snapshot.tasks.iter().rev() {
        let entry = by_id.iter().find(|(o, _, _)| *o == task.id);
        let content = if let Some((_, values, _)) = entry {
            format::render(&task.title, values, task.done, newline)?
        } else if kind == "legacy" && task.done {
            if task.section != "Done" {
                return Err(invalid("TODO legado com conclusão fora de Feito; revisar estado antes da migração"));
            }
            let original = lines[task.start..task.end].concat();
            let mut content = format!("{}{newline}{original}", format::HISTORY_BEGIN);
            if !content.ends_with(['\r', '\n']) {
                content.push_str(newline);
            }
            content.push_str(format::HISTORY_END);
            content.push_str(newline);
            content
        } else {
            continue;
        };
        lines.splice(task.start..task.end, [content]);
    }
    if kind == "legacy" {
        if lines.first().is_some_and(|l| strip(l) == "---") {
            if !lines[1..].iter().any(|l| strip(l) == "---") {
                return Err(invalid("TODO frontmatter sem fechamento; revisar antes da migração"));
            }
            lines.insert(1, format!("watchdog_todo: 1{newline}"));
        } else {
            lines.insert(0, format!("---{newline}watchdog_todo: 1{newline}---{newline}"));
        }
    }
    let mut ids = Map::new();
    for (old, entry, _) in &by_id {
        ids.insert((*old).to_string(), json!(entry.get("id")));
    }
    let record = json!({"version": 1, "kind": kind, "source_digest": snapshot.digest, "ids": ids});
    let mut result = lines.concat();
    if !result.is_empty() && !result.ends_with(['\r', '\n']) {
        result.push_str(newline);
    }
    result.push_str(format::MIGRATION_PREFIX);
    result.push_str(&pyjson::dumps(&record, pyjson::COMPACT_SORTED_UTF8));
    result.push_str(" -->");
    result.push_str(newline);
    let raw = result.into_bytes();
    let candidate = Snapshot::parse(&snapshot.repo, &raw)?;
    // Importacoes historicas tambem contam: estados antigos malformados sao revisados, nao consertados em silencio.
    if candidate.tasks.len() != snapshot.tasks.len() {
        return Err(invalid("TODO migração alteraria a quantidade de tarefas; revisar arquivo original"));
    }
    Ok(raw)
}

pub fn apply(snapshot: &Snapshot, proposal: &Value, confirmed: bool, blocked: BlockedRuns, root: &StateRoot) -> Result<Snapshot> {
    if !confirmed {
        return Err(invalid("TODO migração exige confirmação explícita (--confirm)"));
    }
    let _lock = locked(&snapshot.repo, root)?;
    snapshot.assert_current()?;
    let raw = render(snapshot, proposal)?;
    let kind = proposal["kind"].as_str().unwrap_or("");
    let old_ids: Vec<String> = proposal["tasks"]
        .as_array()
        .map(|a| a.iter().map(|t| t["old_id"].as_str().unwrap_or("").to_string()).collect())
        .unwrap_or_default();
    let active = blocked(kind, &old_ids)?;
    if !active.is_empty() {
        return Err(Error(format!(
            "TODO migração bloqueada por execuções inacabadas: {}. Termine ou encerre explicitamente pelo fluxo existente; registros preservados.",
            active.join(", ")
        )));
    }
    replace_locked(snapshot, &raw, root, &[])
}
