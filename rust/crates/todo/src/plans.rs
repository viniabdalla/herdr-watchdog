//! Leitor de planos JSON (ticket T28; `watchdog_app/project_plans.py`): transforma
//! um arquivo de plano escolhido de forma explicita em contratos limitados.
//!
//! Nunca faz: autorizar ou despachar trabalho (`authorized` e sempre `false`),
//! editar o TODO.md, executar os comandos de `tests` (sao so dados), importar
//! conversa, aceitar campo duplicado, symlink, caminho fora do projeto, ID
//! desconhecido/concluido, dependencia desconhecida ou ciclo.
use crate::format::canonical_id;
use crate::instructions::{digest, project, read_file};
use crate::snapshot::{single_line, Snapshot};
use crate::{Error, Result};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use watchdog_base::disk;
use watchdog_base::pyjson;

pub const LIMIT: u64 = 256 * 1024;
pub const FORMAT: &str = "watchdog-plan-v1";

/// O que o chamador faz com um plano que o Rust nao sabe julgar igual ao Python.
pub enum Failure {
    Error(Error),
    /// Caso em que a mensagem depende do Python (JSON invalido, tipos estranhos): encaminhar.
    Declined,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        Failure::Error(e)
    }
}

type Res<T> = std::result::Result<T, Failure>;

fn fail<T>(message: &str) -> Res<T> {
    Err(Failure::Error(Error::new(message)))
}

fn scoped_path(repo: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty() || name.contains('\\') || name.chars().any(|c| (c as u32) < 32) {
        return Err(Error::new("Invalid scoped path"));
    }
    let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    if name.starts_with('/') || parts.contains(&"..") || name == "." {
        return Err(Error::new("Path escapes project scope"));
    }
    let target = if parts.is_empty() { repo.to_path_buf() } else { repo.join(parts.join("/")) };
    if target.ancestors().any(disk::is_symlink) {
        return Err(Error::new("Symlink path refused"));
    }
    if !disk::resolve(&target).starts_with(repo) {
        return Err(Error::new("Path escapes project"));
    }
    Ok(target)
}

fn strings(values: &Value, label: &str) -> Result<Vec<String>> {
    let Some(list) = values.as_array().filter(|l| !l.is_empty() && l.len() <= 100) else {
        return Err(Error(format!("Missing or excessive {label}")));
    };
    list.iter()
        .map(|v| match v.as_str() {
            Some(s) => single_line(s, label),
            None => Err(Error(format!("{label} text is empty or too long"))),
        })
        .collect()
}

/// Dois campos iguais no mesmo objeto, em qualquer nivel (o texto ja e JSON valido).
fn has_duplicate_field(text: &[u8]) -> bool {
    fn string_end(t: &[u8], mut i: usize) -> usize {
        i += 1;
        while t[i] != b'"' {
            i += if t[i] == b'\\' { 2 } else { 1 };
        }
        i + 1
    }
    let mut stack: Vec<Option<HashSet<String>>> = Vec::new();
    let mut expect_key: Vec<bool> = Vec::new();
    let mut i = 0;
    while i < text.len() {
        match text[i] {
            b'{' => {
                stack.push(Some(HashSet::new()));
                expect_key.push(true);
                i += 1;
            }
            b'[' => {
                stack.push(None);
                expect_key.push(false);
                i += 1;
            }
            b'}' | b']' => {
                stack.pop();
                expect_key.pop();
                i += 1;
            }
            b',' => {
                if let (Some(Some(_)), Some(flag)) = (stack.last(), expect_key.last_mut()) {
                    *flag = true;
                }
                i += 1;
            }
            b'"' => {
                let end = string_end(text, i);
                if expect_key.last() == Some(&true) {
                    if let Some(Some(seen)) = stack.last_mut() {
                        let key: String = serde_json::from_slice(&text[i..end]).unwrap_or_default();
                        if !seen.insert(key) {
                            return true;
                        }
                    }
                    *expect_key.last_mut().unwrap() = false;
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    false
}

fn single(items: &[(&str, Value)]) -> Value {
    Value::Object(items.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
}

pub fn preview(repo: &Path, source: &str, format: &str, cwd: &Path) -> Res<Value> {
    let repo = project(repo, cwd)?;
    if format != FORMAT {
        return fail("Declare watchdog-plan-v1 format");
    }
    let path = scoped_path(&repo, source)?;
    let raw = read_file(&path, LIMIT, false)?.unwrap_or_default();
    let Ok(plan) = serde_json::from_slice::<Value>(&raw) else { return Err(Failure::Declined) };
    if has_duplicate_field(&raw) {
        return fail("Duplicate JSON field");
    }
    let valid_schema = plan
        .as_object()
        .is_some_and(|m| m.len() == 2 && m.contains_key("format") && m.contains_key("tasks") && m["format"] == json!(FORMAT));
    if !valid_schema {
        return fail("Invalid declared plan schema");
    }
    let snapshot = Snapshot::read(&repo)?;
    if snapshot.format_version != 1 {
        return fail("Version-1 TODO required");
    }
    let known: HashMap<&str, &crate::Task> =
        snapshot.tasks.iter().filter(|t| canonical_id(&t.id) && !t.done).map(|t| (t.id.as_str(), t)).collect();
    let Some(tasks) = plan["tasks"].as_array().filter(|t| !t.is_empty() && t.len() <= 100) else {
        return fail("Plan task limit is 100");
    };
    const KEYS: [&str; 5] = ["id", "allowed_files", "acceptance", "tests", "dependencies"];
    let mut contracts: Vec<Value> = Vec::new();
    let mut graph: Vec<(String, Vec<String>)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut shown: Vec<String> = Vec::new();
    for item in tasks {
        let Some(map) = item.as_object().filter(|m| m.len() == 5 && KEYS.iter().all(|k| m.contains_key(*k))) else {
            return fail("Task contract requires explicit scope, acceptance, tests and dependencies");
        };
        let Some(key) = map["id"].as_str().filter(|k| known.contains_key(k) && !seen.contains(*k)) else {
            return fail("Unknown, closed or duplicate task ID");
        };
        seen.insert(key.to_string());
        let files = strings(&map["allowed_files"], "allowed files")?;
        for file in &files {
            scoped_path(&repo, file)?;
        }
        let deps = &map["dependencies"];
        let Some(list) = deps.as_array().filter(|l| l.len() <= 100) else {
            return fail("Unknown or duplicate dependency");
        };
        if list.iter().any(|d| d.is_array() || d.is_object()) {
            return Err(Failure::Declined);
        }
        let names: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
        let unique: HashSet<&str> = names.iter().copied().collect();
        if names.len() != list.len() || unique.len() != names.len() || names.iter().any(|d| !known.contains_key(d)) {
            return fail("Unknown or duplicate dependency");
        }
        let task = known[key];
        let acceptance = strings(&map["acceptance"], "acceptance")?;
        let tests = strings(&map["tests"], "tests")?;
        shown.push(format!(
            "{} · {}\n  Files: {}\n  Acceptance: {}\n  Tests (data only): {}\n  Dependencies: {}",
            key,
            task.title,
            files.join(", "),
            acceptance.join("; "),
            tests.join("; "),
            names.join(", ")
        ));
        graph.push((key.to_string(), names.iter().map(|s| s.to_string()).collect()));
        contracts.push(single(&[
            ("id", json!(key)),
            ("title", json!(task.title)),
            ("summary", json!(task.summary)),
            ("allowed_files", json!(files)),
            ("acceptance", json!(acceptance)),
            ("tests", json!(tests)),
            ("dependencies", json!(names)),
        ]));
    }
    // O plano inclui as dependencias abertas: nenhuma aresta escondida e sem validacao.
    let edges: HashMap<&str, &Vec<String>> = graph.iter().map(|(k, d)| (k.as_str(), d)).collect();
    fn visit<'a>(
        key: &'a str,
        edges: &HashMap<&'a str, &'a Vec<String>>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> Result<()> {
        if visiting.contains(key) {
            return Err(Error::new("Dependency cycle"));
        }
        if visited.contains(key) {
            return Ok(());
        }
        let Some(deps) = edges.get(key) else {
            return Err(Error::new("Open dependency missing from explicit plan"));
        };
        visiting.insert(key);
        for dep in deps.iter() {
            visit(dep, edges, visiting, visited)?;
        }
        visiting.remove(key);
        visited.insert(key);
        Ok(())
    }
    let (mut visiting, mut visited) = (HashSet::new(), HashSet::new());
    for (key, _) in &graph {
        visit(key, &edges, &mut visiting, &mut visited)?;
    }
    snapshot.assert_current()?;
    let again = read_file(&path, LIMIT, false)?.unwrap_or_default();
    if digest(&again) != digest(&raw) {
        return fail("Plan changed while reading");
    }
    let result = json!({
        "version": 1, "project": disk::py_path_str(&repo), "source": source, "source_digest": digest(&raw),
        "todo_digest": snapshot.digest, "contracts": contracts, "authorized": false, "preview": shown.join("\n"),
    });
    if pyjson::dumps(&result, pyjson::COMPACT_SORTED_UTF8).len() > 1024 * 1024 {
        return fail("Plan output exceeds 1 MiB limit; reduce scope or summary size");
    }
    Ok(result)
}
