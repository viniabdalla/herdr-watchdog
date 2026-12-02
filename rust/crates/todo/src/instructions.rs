//! Instrucoes gerenciadas (`AGENTS.md`, `CLAUDE.md`, `docs/agents/todo.md`,
//! `docs/agents/issue-tracker.md`): previa, conferencia e aplicacao amarradas a
//! hash (ticket T28; `watchdog_app/project_instructions.py`).
//!
//! Nunca faz: gravar sem a previa exata e a confirmacao explicita; sobrescrever
//! um arquivo que mudou depois da previa (a troca atomica devolve a versao
//! concorrente, que e guardada); seguir symlink de projeto ou de pasta de
//! instrucoes; criar `docs/agents/issue-tracker.md`; afirmar que um agente leu
//! as instrucoes (`agent_reading` fica `manual-unobserved`). A leitura limitada
//! e a recusa de symlink/arquivo nao regular sao da Base (`disk::read_strict`).
use crate::difflib::unified_diff;
use crate::edit::preserve;
use crate::snapshot::{fence_match, locked};
use crate::{Error, Result};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::pytext::{decode_utf8, is_space, rstrip, splitlines, splitlines_keepends, strip};
use watchdog_base::sha256::sha256_hex;

pub const BEGIN: &str = "<!-- watchdog-todo:begin -->";
pub const END: &str = "<!-- watchdog-todo:end -->";
pub const NAMES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];
pub const LIMIT: u64 = 256 * 1024;
pub const PREVIEW_LIMIT: u64 = 2 * 1024 * 1024;
const TODO_RULE: &str = "docs/agents/todo.md";
const TRACKER: &str = "docs/agents/issue-tracker.md";
const PUBLISH: &str = "## When a skill says \"publish to the issue tracker\"";
const BODY: &str = include_str!("instructions_body.txt");
const TPL_RULE: &str = include_str!("../../../../docs/templates/agents-todo.md");
const TPL_TODO: &str = include_str!("../../../../docs/templates/todo.md");
const TPL_TRACKER: &str = include_str!("../../../../docs/templates/issue-tracker-todo.md");

pub fn digest(raw: &[u8]) -> String {
    sha256_hex(raw)
}

/// Le o arquivo pela Base; `missing_ok` devolve `None` quando nao existe.
pub fn read_file(path: &Path, limit: u64, missing_ok: bool) -> Result<Option<Vec<u8>>> {
    disk::read_strict(path, limit, missing_ok).map_err(|r| Error(r.message(path)))
}

/// `project()`: caminho absoluto, sem symlink no caminho, que e uma pasta; devolve o resolvido.
pub fn project(repo: &Path, cwd: &Path) -> Result<PathBuf> {
    let joined = if repo.is_absolute() { repo.to_path_buf() } else { cwd.join(repo) };
    let shown = PathBuf::from(disk::py_path_str(&joined));
    if shown.ancestors().any(disk::is_symlink) {
        return Err(Error::new("Symlink project path refused"));
    }
    if !shown.is_dir() {
        return Err(Error::new("Select an existing project"));
    }
    Ok(disk::resolve(&shown))
}

fn validate_context(text: &str) -> Result<()> {
    let mut fence: Option<String> = None;
    for line in splitlines(text) {
        if line.contains("watchdog-todo:") && fence.is_some() {
            return Err(Error::new("Managed markers inside a code fence are ambiguous"));
        }
        let Some((token, rest)) = fence_match(line) else { continue };
        match &fence {
            None => fence = Some(token),
            Some(open) => {
                if token.starts_with(open.chars().next().unwrap()) && token.len() >= open.len() && strip(rest).is_empty() {
                    fence = None;
                }
            }
        }
    }
    if fence.is_some() {
        return Err(Error::new("Unclosed Markdown fence; reconcile before instruction installation"));
    }
    Ok(())
}

fn newline_for(raw: &[u8]) -> &'static str {
    if raw.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

pub const HEADING: &str = "## Watchdog TODO rules";
const DISPATCH: &str = "## Dispatch";
const POINTER: &str = "### TODO\n\nTODO.md no formato do Watchdog (`watchdog_todo: 1`). See `docs/agents/todo.md`.";

fn trim_newlines_end(text: &str) -> &str {
    text.trim_end_matches(['\r', '\n'])
}

/// `tidy()`: tira as linhas em branco deixadas onde o bloco gerenciado saiu.
fn tidy(text: &str, nl: &str) -> String {
    if strip(text).is_empty() {
        String::new()
    } else {
        format!("{}{nl}", trim_newlines_end(text))
    }
}

/// `gap()`: junta dois pedacos com uma linha em branco, ignorando as que ja trazem.
fn gap(left: &str, right: &str, nl: &str) -> String {
    let left = trim_newlines_end(left);
    let right = right.trim_start_matches(['\r', '\n']);
    if left.is_empty() {
        return right.to_string();
    }
    if right.is_empty() {
        format!("{left}{nl}")
    } else {
        format!("{left}{nl}{nl}{right}")
    }
}

fn dispatch_at(text: &str) -> Option<usize> {
    headings(text).into_iter().find(|(title, _, _)| title == DISPATCH).map(|(_, _, offset)| offset)
}

/// `with_pointer()`: o ponteiro `### TODO` sob `## Agent skills`; `position` (lugar do bloco) acompanha a insercao.
fn with_pointer(text: &str, position: Option<usize>) -> (String, Option<usize>) {
    let found = headings(text);
    let dispatch = found.iter().find(|(title, _, _)| title == DISPATCH).map(|(_, _, offset)| *offset);
    let new = match dispatch {
        Some(dispatch) if !found.iter().any(|(title, _, _)| title == "## Agent skills") => {
            let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let left = trim_newlines_end(&text[..dispatch]);
            let section = format!("## Agent skills{nl}{nl}{}{nl}{nl}", POINTER.replace('\n', nl));
            let lead = if left.is_empty() { String::new() } else { format!("{left}{nl}{nl}") };
            format!("{lead}{section}{}", &text[dispatch..])
        }
        _ => in_section(text, "## Agent skills", POINTER, |section| headings(section).iter().any(|(h, _, _)| h == "### TODO")),
    };
    let mut position = position;
    if let Some(at_block) = position {
        if new.len() != text.len() {
            let at = text.bytes().zip(new.bytes()).position(|(x, y)| x != y).unwrap_or(text.len());
            if at <= at_block {
                position = Some(at_block + new.len() - text.len());
            }
        }
    }
    (new, position)
}

/// `proposed()`: no AGENTS.md o bloco gerenciado, com titulo proprio, antes de `## Dispatch`
/// (o kit cola o Dispatch no contrato de cada executor); no CLAUDE.md, que so importa o
/// AGENTS.md, um bloco que sobrou e removido.
fn proposed(raw: Option<&[u8]>, name: &str) -> Result<String> {
    let raw = raw.unwrap_or(b"");
    let text = decode_utf8(raw).map_err(Error)?;
    validate_context(text)?;
    let nl = newline_for(raw);
    let block = format!("{BEGIN}{nl}{HEADING}{nl}{nl}{}{END}", BODY.replace('\n', nl));
    let markers: Vec<&str> = splitlines(text).into_iter().filter(|l| l.contains("watchdog-todo:")).collect();
    let (rest, position) = if markers.is_empty() {
        if text.contains("Watchdog TODO instructions") {
            return Err(Error::new("Unmanaged conflicting instructions; reconcile manually"));
        }
        if name == "CLAUDE.md" {
            return Ok(text.to_string());
        }
        (text.to_string(), None)
    } else {
        if markers != [BEGIN, END] || text.matches(BEGIN).count() != 1 || text.matches(END).count() != 1 {
            return Err(Error::new("Ambiguous managed markers; reconcile manually"));
        }
        let start = text.find(BEGIN).unwrap();
        let end = text.find(END).unwrap() + END.len();
        if end <= start {
            return Err(Error::new("Reversed managed markers"));
        }
        if text[..start].contains("Watchdog TODO instructions") || text[end..].contains("Watchdog TODO instructions") {
            return Err(Error::new("Unmanaged conflicting instructions outside managed block"));
        }
        if name == "CLAUDE.md" {
            let result = tidy(&gap(&text[..start], &text[end..], nl), nl);
            validate_context(&result)?;
            return Ok(result);
        }
        let rest = format!("{}{}", &text[..start], &text[end..]);
        match dispatch_at(&rest) {
            Some(dispatch) if start > dispatch => (tidy(&gap(&text[..start], &text[end..], nl), nl), None),
            _ => (rest, Some(start)),
        }
    };
    let (rest, position) = with_pointer(&rest, position);
    let result = match (position, dispatch_at(&rest)) {
        (Some(position), _) => format!("{}{block}{}", &rest[..position], &rest[position..]),
        (None, Some(dispatch)) => {
            let left = &rest[..dispatch];
            let lead = if strip(left).is_empty() { String::new() } else { format!("{}{nl}{nl}", trim_newlines_end(left)) };
            format!("{lead}{block}{nl}{nl}{}", &rest[dispatch..])
        }
        (None, None) => {
            let glue = if rest.is_empty() || rest.ends_with('\n') { "" } else { nl };
            format!("{rest}{glue}{block}{nl}")
        }
    };
    validate_context(&result)?;
    Ok(result)
}

/// `safe_path()`: nenhuma pasta entre o projeto e o arquivo pode ser symlink.
fn safe_path(repo: &Path, name: &str) -> Result<PathBuf> {
    let path = repo.join(name);
    for parent in path.ancestors().skip(1) {
        if parent == repo {
            break;
        }
        if disk::is_symlink(parent) {
            return Err(Error(format!("Symlink instruction directory refused: {}", disk::py_path_str(parent))));
        }
    }
    Ok(path)
}

/// `^(#{1,6}) (.+?)\s*$` aplicado a uma linha com o fim de linha: (texto do titulo, nivel).
fn heading_match(line: &str) -> Option<(String, usize)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&level) || line.as_bytes().get(level) != Some(&b' ') {
        return None;
    }
    let rest = &line[level + 1..];
    if rest.is_empty() || rest.starts_with('\n') {
        return None;
    }
    Some((strip(line).to_string(), level))
}

fn headings(text: &str) -> Vec<(String, usize, usize)> {
    let mut result = Vec::new();
    let mut fence: Option<String> = None;
    let mut offset = 0;
    for line in splitlines_keepends(text) {
        if let Some((token, rest)) = fence_match(line) {
            match &fence {
                None => fence = Some(token),
                Some(open) => {
                    if token.starts_with(open.chars().next().unwrap()) && token.len() >= open.len() && strip(rest).is_empty() {
                        fence = None;
                    }
                }
            }
        } else if fence.is_none() {
            if let Some((title, level)) = heading_match(line) {
                result.push((title, level, offset));
            }
        }
        offset += line.len();
    }
    result
}

fn with_newlines(body: &str, nl: &str) -> String {
    body.replace("\r\n", "\n").replace('\n', nl)
}

fn append_section(text: &str, heading: &str, body: &str) -> String {
    if headings(text).iter().any(|(h, _, _)| h == heading) {
        return text.to_string();
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let body = with_newlines(body, nl);
    let gap = if text.is_empty() { String::new() } else { format!("{nl}{nl}") };
    format!("{text}{gap}{heading}{nl}{nl}{}{nl}", rstrip(&body))
}

fn in_section(text: &str, heading: &str, body: &str, present: impl Fn(&str) -> bool) -> String {
    let sections = headings(text);
    for (i, (title, level, start)) in sections.iter().enumerate() {
        if title != heading {
            continue;
        }
        let end = sections[i + 1..].iter().find(|(_, depth, _)| depth <= level).map(|(_, _, pos)| *pos).unwrap_or(text.len());
        if present(&text[*start..end]) {
            return text.to_string();
        }
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let body = with_newlines(body, nl);
        return format!("{}{nl}{}{nl}{nl}{}", &text[..end], rstrip(&body), &text[end..]);
    }
    append_section(text, heading, body)
}

/// `re.sub(r'^<!--.*?-->\s*', '', text, flags=re.S)`.
fn strip_leading_comment(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix("<!--") {
        if let Some(close) = rest.find("-->") {
            return rest[close + 3..].trim_start_matches(is_space);
        }
    }
    text
}

fn todo_proposed(name: &str, raw: Option<&[u8]>) -> Result<String> {
    let mut text = decode_utf8(raw.unwrap_or(b"")).map_err(Error)?.to_string();
    validate_context(&text)?;
    if name == TODO_RULE {
        // The template points at the Watchdog's own model; the project's copy carries it locally.
        let template = strip_leading_comment(TPL_RULE).replace(
            "modelo `docs/templates/todo.md`\n  do Watchdog",
            "modelo na seção \"Modelo local do TODO.md\" deste arquivo",
        );
        if raw.is_none() {
            text = template;
        } else {
            let sections = headings(&template);
            for (i, (heading, _, start)) in sections.iter().enumerate() {
                let end = sections.get(i + 1).map(|s| s.2).unwrap_or(template.len());
                text = append_section(&text, heading, strip(&template[start + heading.len()..end]));
            }
        }
        let block = format!("````markdown\n{}\n````", rstrip(TPL_TODO));
        text = append_section(&text, "## Modelo local do TODO.md", &block);
    } else if name == TRACKER {
        let trigger = strip(strip_leading_comment(TPL_TRACKER)).to_string();
        text = in_section(&text, PUBLISH, &trigger, |section| section.replace("\r\n", "\n").contains(&trigger));
    }
    validate_context(&text)?;
    Ok(text)
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    pub before_hash: Option<String>,
    pub after: String,
    pub status: &'static str,
}

pub struct Preview {
    pub project: PathBuf,
    pub entries: Vec<Entry>,
    pub value: Value,
}

pub fn preview(repo: &Path) -> Result<Preview> {
    let mut files = Vec::new();
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let tracker = read_file(&safe_path(repo, TRACKER)?, LIMIT, true)?;
    let mut names: Vec<&str> = NAMES.to_vec();
    names.push(TODO_RULE);
    if tracker.is_some() {
        names.push(TRACKER);
    } else {
        warnings.push("Falta docs/agents/issue-tracker.md: rode /setup-matt-pocock-skills; o arquivo não será criado.".to_string());
    }
    for name in names {
        let before = read_file(&safe_path(repo, name)?, LIMIT, true)?;
        if name == "CLAUDE.md" && before.is_none() {
            continue; // `watchdog setup` cria, so com @AGENTS.md
        }
        let mut after = if NAMES.contains(&name) { proposed(before.as_deref(), name)? } else { String::new() };
        if name != "CLAUDE.md" {
            let source: Option<&[u8]> = if NAMES.contains(&name) { Some(after.as_bytes()) } else { before.as_deref() };
            after = todo_proposed(name, source)?;
        }
        let status = match &before {
            None => "absent",
            Some(b) if b.as_slice() == after.as_bytes() => "current",
            Some(_) => "outdated",
        };
        let before_text = decode_utf8(before.as_deref().unwrap_or(b"")).map_err(Error)?;
        let diff = unified_diff(&splitlines_keepends(before_text), &splitlines_keepends(&after), name, name);
        let before_hash = before.as_deref().map(digest);
        files.push(json!({
            "path": name, "before_hash": before_hash, "after": after, "after_hash": digest(after.as_bytes()),
            "status": status, "diff": diff,
        }));
        entries.push(Entry { path: name.to_string(), before_hash, after, status });
    }
    let value = json!({
        "version": 1, "project": disk::py_path_str(repo), "files": files, "warnings": warnings,
        "agent_reading": "manual-unobserved",
    });
    Ok(Preview { project: repo.to_path_buf(), entries, value })
}

pub fn check(repo: &Path) -> Result<Value> {
    let mut plan = preview(repo)?.value;
    let current = plan["files"].as_array().is_some_and(|f| f.iter().all(|e| e["status"] == "current"));
    plan.as_object_mut().unwrap().insert("status".into(), json!(if current { "current" } else { "outdated" }));
    Ok(plan)
}

/// Igualdade do Python entre valores de JSON (`1 == 1.0 == True`, objetos sem ordem).
pub fn py_eq(a: &Value, b: &Value) -> bool {
    fn number(v: &Value) -> Option<f64> {
        match v {
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Number(n) => n.as_f64(),
            _ => None,
        }
    }
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| py_eq(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| py_eq(v, w)))
        }
        _ => match (number(a), number(b)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        },
    }
}

fn install(repo: &Path, entry: &Entry, root: &StateRoot, saved: &mut Vec<String>) -> Result<()> {
    let path = safe_path(repo, &entry.path)?;
    let before = read_file(&path, LIMIT, true)?;
    if before.as_deref().map(digest) != entry.before_hash {
        return Err(Error::new("Instructions changed during apply; display a fresh preview"));
    }
    let after = entry.after.as_bytes();
    let parent = path.parent().unwrap_or(repo);
    fs::create_dir_all(parent).map_err(|e| Error::os(&e, Some(parent)))?;
    safe_path(repo, &entry.path)?;
    let (mut file, temp) =
        disk::temp_file_beside(parent, ".watchdog-instructions-").map_err(|e| Error::os(&e, Some(parent)))?;
    let outcome = (|| -> Result<()> {
        file.write_all(after).map_err(|e| Error::os(&e, Some(&temp)))?;
        file.flush().map_err(|e| Error::os(&e, Some(&temp)))?;
        file.sync_all().map_err(|e| Error::os(&e, Some(&temp)))?;
        let Some(before) = before else {
            // Criacao exclusiva: nunca substitui um arquivo do usuario que apareceu agora.
            return fs::hard_link(&temp, &path).map_err(|e| {
                Error(format!("{} -> {}", disk::os_error_message(&e, Some(&temp)), watchdog_base::pytext::repr(&path.to_string_lossy())))
            });
        };
        let mode = fs::metadata(&path).map_err(|e| Error::os(&e, Some(&path)))?.permissions().mode() & 0o7777;
        fs::set_permissions(&temp, fs::Permissions::from_mode(mode)).map_err(|e| Error::os(&e, Some(&temp)))?;
        disk::exchange(&temp, &path).map_err(|e| Error::os(&e, None))?;
        let read = |p: &Path| fs::read(p).map_err(|e| Error::os(&e, Some(p)));
        if read(&temp)? != before {
            let backup = root.path().join("instruction-conflicts");
            fs::create_dir_all(&backup).map_err(|e| Error::os(&e, Some(&backup)))?;
            let mut expected = after.to_vec();
            for _ in 0..8 {
                let candidate = read(&temp)?;
                let kept = backup.join(format!("{}.md", disk::uuid4_hex()));
                fs::write(&kept, &candidate).map_err(|e| Error::os(&e, Some(&kept)))?;
                disk::exchange(&temp, &path).map_err(|e| Error::os(&e, None))?;
                if read(&temp)? == expected {
                    break;
                }
                expected = candidate;
            }
            preserve(&temp, &backup);
            return Err(Error(format!(
                "Instructions changed during apply; competing versions preserved in {}",
                disk::py_path_str(&backup)
            )));
        }
        Ok(())
    })();
    let _ = fs::remove_file(&temp);
    outcome?;
    saved.push(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    Ok(())
}

/// `apply()`: so com a previa exata (igual a uma previa nova) e `confirmed`.
pub fn apply(repo: &Path, plan: &Value, confirmed: bool, root: &StateRoot, cwd: &Path) -> Result<Value> {
    if !confirmed {
        return Err(Error::new("Explicit confirmation of displayed preview required"));
    }
    let repo = project(repo, cwd)?;
    let mut saved: Vec<String> = Vec::new();
    {
        let _lock = locked(&repo, root)?;
        let fresh = preview(&repo)?;
        if !py_eq(plan, &fresh.value) {
            return Err(Error::new("Stale or modified preview; display a fresh preview"));
        }
        for entry in fresh.entries.iter().filter(|e| e.status != "current") {
            if let Err(error) = install(&repo, entry, root, &mut saved) {
                // Cada arquivo concluido foi instalado de forma atomica; nao desfaz o anterior.
                if saved.is_empty() {
                    return Err(error);
                }
                return Err(Error(format!(
                    "Partial installation: {}; display a fresh preview to continue. {}",
                    saved.join(", "),
                    error
                )));
            }
        }
    }
    check(&repo)
}

pub fn render_human(result: &Value) -> String {
    let mut out = format!("Project: {}\n", result["project"].as_str().unwrap_or(""));
    for entry in result["files"].as_array().into_iter().flatten() {
        out.push_str(&format!("{}: {}\n", entry["path"].as_str().unwrap_or(""), entry["status"].as_str().unwrap_or("")));
        out.push_str(entry["diff"].as_str().unwrap_or(""));
    }
    for warning in result["warnings"].as_array().into_iter().flatten() {
        out.push_str(&format!("Warning: {}\n", warning.as_str().unwrap_or("")));
    }
    out.push_str(&format!("Agent reading: {}\n", result["agent_reading"].as_str().unwrap_or("")));
    out
}
