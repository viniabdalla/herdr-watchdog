//! Caminhos de arquivos atribuidos a ferramentas bem-sucedidas de UMA conversa
//! verificada (porta de `watchdog_app/artifacts.py`).
//!
//! Um caminho e evidencia de uma operacao de ferramenta, nunca autoria dos bytes
//! atuais. Comandos de shell, prosa e diffs do Git sozinhos nao atribuem nada.
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use watchdog_base::disk::{self, Refusal};
use watchdog_base::pyjson::{dumps, COMPACT};
use watchdog_base::sha256::sha256_hex;
use watchdog_identidade::transcripts::evidence_tail;
use watchdog_identidade::{Binding, IdentityError};

const TAIL_LIMIT: u64 = 4 * 1024 * 1024;
const READ_LIMIT: u64 = 8 * 1024 * 1024;
const PROVENANCE: &str = "successful-tool-path; current-bytes-unproven";
const SCOPE: &str = "bounded transcript tool evidence; unsupported shell writes and Git-only changes remain unproven";

/// O caminho de `name` dentro de `repo`, ou `None` se sai dele ou passa por link.
pub fn safe_path(repo: &Path, name: &Value) -> Option<PathBuf> {
    let name = name.as_str()?;
    if name.is_empty() || name.chars().any(|c| (c as u32) < 32) {
        return None;
    }
    let absolute = name.starts_with('/');
    // `PurePosixPath` mantem `//` inicial (duas barras) como raiz distinta; nunca esta dentro do projeto.
    if name.starts_with("//") && !name.starts_with("///") {
        return None;
    }
    let mut parts: Vec<&str> = vec![];
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            other => parts.push(other),
        }
    }
    let mut target = if absolute { PathBuf::from("/") } else { repo.to_path_buf() };
    target.extend(&parts);
    if !target.starts_with(repo) {
        return None;
    }
    if target.ancestors().any(|p| disk::is_symlink(p)) {
        return None;
    }
    Some(target)
}

fn patch_paths(text: &str) -> Vec<(String, String)> {
    const OPERATIONS: [&str; 4] = ["Add File", "Update File", "Delete File", "Move to"];
    let mut found = vec![];
    for line in text.split('\n') {
        let Some(rest) = line.strip_prefix("*** ") else { continue };
        for operation in OPERATIONS {
            if let Some(path) = rest.strip_prefix(operation).and_then(|r| r.strip_prefix(": ")) {
                if !path.is_empty() {
                    found.push((path.to_string(), operation.to_lowercase()));
                }
                break;
            }
        }
    }
    found
}

/// `\s*text\(await tools\.apply_patch\(("(?:[^"\\]|\\.)*")\)\);?\s*` por inteiro: so o literal.
fn exec_patch_literal(code: &str) -> Option<&str> {
    let rest = code.trim_matches(|c: char| c.is_whitespace()).strip_prefix("text(await tools.apply_patch(")?;
    let rest = rest.strip_suffix(';').unwrap_or(rest).strip_suffix("))")?;
    let mut chars = rest.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut end = None;
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                end = Some(i);
                break;
            }
            '\\' => {
                let (_, escaped) = chars.next()?;
                if escaped == '\n' {
                    return None;
                }
            }
            _ => {}
        }
    }
    (end? + 1 == rest.len()).then_some(rest)
}

fn last_component(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or("")
}

/// Pares (caminho, operacao) que uma chamada de ferramenta declara. `Err` quando so o Python sabe
/// interpretar (JSON que o `serde_json` recusa e o Python aceitaria): quem chama encaminha.
fn call_paths(name: &str, args: &Value) -> Result<Vec<(Value, String)>, IdentityError> {
    let last = last_component(name);
    if last == "apply_patch" {
        let text = args.as_str().unwrap_or("");
        return Ok(patch_paths(text).into_iter().map(|(p, o)| (Value::String(p), o)).collect());
    }
    if last == "exec" {
        if let Some(code) = args.as_str() {
            // So um literal JSON entregue ao apply_patch; nunca se avalia JavaScript.
            return match exec_patch_literal(code) {
                None => Ok(vec![]),
                Some(literal) => match serde_json::from_str::<Value>(literal) {
                    Ok(Value::String(patch)) => Ok(patch_paths(&patch).into_iter().map(|(p, o)| (Value::String(p), o)).collect()),
                    _ => Err(IdentityError::Unsupported("patch literal the Rust reader does not interpret")),
                },
            };
        }
    }
    let parsed;
    let args = match args.as_str() {
        Some(text) => {
            parsed = match serde_json::from_str::<Value>(text) {
                Ok(value) => value,
                Err(_) if matches!(name, "Write" | "Edit" | "MultiEdit") => {
                    return Err(IdentityError::Unsupported("tool arguments the Rust reader does not interpret"))
                }
                Err(_) => return Ok(vec![]),
            };
            &parsed
        }
        None => args,
    };
    if matches!(name, "Write" | "Edit" | "MultiEdit") && args.is_object() {
        let operation = if name == "Write" { "write" } else { "edit" };
        return Ok(vec![(args.get("file_path").cloned().unwrap_or(Value::Null), operation.to_string())]);
    }
    Ok(vec![])
}

/// `True` quando o Python trataria o valor como verdadeiro.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map_or(true, |f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `re.search(word, text, re.I)` para palavras ASCII: `i` casa `I`, `ı`, `İ` e `s` casa `S`, `ſ`.
fn fold(c: char) -> char {
    match c {
        'ı' | 'İ' => 'i',
        'ſ' => 's',
        c => c.to_ascii_lowercase(),
    }
}

fn contains_folded(text: &str, word: &str) -> bool {
    let text: Vec<char> = text.chars().map(fold).collect();
    let word: Vec<char> = word.chars().collect();
    text.windows(word.len()).any(|w| w == word.as_slice())
}

/// `isError.*true`: o `.` nao cruza linha.
fn is_error_true(text: &str) -> bool {
    text.match_indices("isError").any(|(at, found)| {
        let rest = &text[at + found.len()..];
        rest.split('\n').next().map_or(false, |line| line.contains("true"))
    })
}

fn success(name: &str, result: &Value) -> bool {
    if result.as_object().map_or(false, |o| o.get("is_error").map_or(false, truthy)) {
        return false;
    }
    let value = match result.as_object() {
        Some(o) => o.get("content").unwrap_or(result),
        None => result,
    };
    let text = match value.as_str() {
        Some(s) => s.to_string(),
        None => dumps(value, COMPACT),
    };
    let failed = |words: &[&str]| words.iter().any(|w| text.contains(w)) || is_error_true(&text);
    match last_component(name) {
        "exec" => text.contains("Script completed") && !text.contains("Script failed") && !failed(&["Error"]),
        "apply_patch" => text.contains("Success. Updated the following files:") && !failed(&["Failed", "Error"]),
        _ => {
            ["success", "created", "updated", "written", "applied"].iter().any(|w| contains_folded(&text, w))
                && !["error", "failed", "not found", "denied"].iter().any(|w| contains_folded(&text, w))
        }
    }
}

type Call = (Value, Value, String);

/// Chave de uma chamada: o Python usa o proprio valor; aqui so texto ou ausente (o resto vai ao Python).
fn call_key(id: Option<&Value>) -> Result<Option<String>, IdentityError> {
    match id {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(IdentityError::Unsupported("tool call id that is not text")),
    }
}

fn object<'a>(value: &'a Value, what: &'static str) -> Result<&'a Map<String, Value>, IdentityError> {
    value.as_object().ok_or(IdentityError::Unsupported(what))
}

/// Chamadas e resultados de um registro do transcript.
fn collect(binding: &Binding, row: &Value, ref_: &str, calls: &mut HashMap<Option<String>, Call>) -> Result<Vec<(Option<String>, Value)>, IdentityError> {
    let mut pairs = vec![];
    let row = object(row, "transcript record")?;
    if binding.kind == "codex" && row.get("type").and_then(Value::as_str) == Some("response_item") {
        let payload = match row.get("payload") {
            None => return Ok(pairs),
            Some(p) => object(p, "payload that is not an object")?,
        };
        match payload.get("type").and_then(Value::as_str) {
            Some("function_call" | "custom_tool_call") => {
                let args = payload.get("arguments").or_else(|| payload.get("input")).cloned().unwrap_or_else(|| json!(""));
                calls.insert(
                    call_key(payload.get("call_id"))?,
                    (payload.get("name").cloned().unwrap_or_else(|| json!("")), args, ref_.to_string()),
                );
            }
            Some("function_call_output" | "custom_tool_call_output") => {
                pairs.push((call_key(payload.get("call_id"))?, payload.get("output").cloned().unwrap_or(Value::Null)));
            }
            _ => {}
        }
    } else if binding.kind == "claude" && !row.get("isSidechain").map_or(false, truthy) && !row.get("agentId").map_or(false, truthy) {
        let message = match row.get("message") {
            None => return Ok(pairs),
            Some(m) => object(m, "message that is not an object")?,
        };
        let Some(Value::Array(content)) = message.get("content") else { return Ok(pairs) };
        for part in content {
            let part = object(part, "content part that is not an object")?;
            match part.get("type").and_then(Value::as_str) {
                Some("tool_use") => {
                    calls.insert(
                        call_key(part.get("id"))?,
                        (part.get("name").cloned().unwrap_or_else(|| json!("")), part.get("input").cloned().unwrap_or_else(|| json!({})), ref_.to_string()),
                    );
                }
                Some("tool_result") => pairs.push((call_key(part.get("tool_use_id"))?, Value::Object(part.clone()))),
                _ => {}
            }
        }
    }
    Ok(pairs)
}

struct Found {
    path: String,
    operations: Vec<String>,
    evidence: Vec<String>,
}

/// A identidade que precisa ser a mesma antes e depois da leitura.
fn identity(binding: &Binding) -> (String, String, String, String) {
    (binding.kind.clone(), binding.session.clone(), binding.account.clone(), binding.history.clone())
}

/// Lista os artefatos da conversa que `verify` (a Identidade) prova agora; ela e provada de novo
/// no fim, e se a identidade mudou nesse meio tempo a listagem e recusada.
pub fn discover(
    repo: &Path,
    verify: &mut dyn FnMut() -> Result<Binding, IdentityError>,
) -> Result<Value, IdentityError> {
    let binding = &verify()?;
    let before = identity(binding);
    if binding.history.is_empty() {
        // Uma sessao sem transcript ainda (spec #66, historia 24): nada a listar, e nao e falha.
        if before != identity(&verify()?) {
            return Err(IdentityError::Runtime("Artifact source identity changed".into()));
        }
        return Ok(json!({
            "artifacts": [], "history": "", "session": binding.session, "source_digest": sha256_hex(b""),
            "incomplete": false, "issues": [], "scope": SCOPE,
        }));
    }
    let tail = evidence_tail(Path::new(&binding.history), TAIL_LIMIT)?;
    let mut calls: HashMap<Option<String>, Call> = HashMap::new();
    let mut found: Vec<Found> = vec![];
    let mut index: HashMap<String, usize> = HashMap::new();
    for (row, ref_) in &tail.records {
        for (key, result) in collect(binding, row, ref_, &mut calls)? {
            let Some((name, args, call_ref)) = calls.remove(&key) else { continue };
            let Some(name) = name.as_str() else { return Err(IdentityError::Unsupported("tool name that is not text")) };
            if !success(name, &result) {
                continue;
            }
            for (file, operation) in call_paths(name, &args)? {
                let Some(path) = safe_path(repo, &file) else { continue };
                let relative = match path.strip_prefix(repo) {
                    Ok(r) if r.as_os_str().is_empty() => ".".to_string(),
                    Ok(r) => r.to_string_lossy().into_owned(),
                    Err(_) => continue,
                };
                let at = *index.entry(relative.clone()).or_insert_with(|| {
                    found.push(Found { path: relative, operations: vec![], evidence: vec![] });
                    found.len() - 1
                });
                found[at].operations.push(operation);
                found[at].evidence.extend([call_ref.clone(), ref_.clone()]);
            }
        }
    }
    let mut entries = vec![];
    for entry in found {
        let Some(path) = safe_path(repo, &Value::String(entry.path.clone())) else { continue };
        let (state, digest) = match disk::read_strict(&path, READ_LIMIT, true) {
            Ok(None) => ("missing", Value::Null),
            Ok(Some(raw)) => ("present", Value::String(sha256_hex(&raw))),
            Err(Refusal::Missing(_) | Refusal::Unsafe | Refusal::NotRegular | Refusal::Directory(_) | Refusal::TooLarge | Refusal::Io(_)) => {
                ("unavailable", Value::Null)
            }
        };
        let mut unique: Vec<&str> = vec![];
        for operation in &entry.operations {
            if !unique.contains(&operation.as_str()) {
                unique.push(operation);
            }
        }
        entries.push(json!({
            "path": entry.path, "operations": entry.operations, "evidence": entry.evidence,
            "state": state, "digest": digest, "provenance": PROVENANCE,
            "summary": format!("{} · {state}", unique.join(", ")), "agent": binding.kind,
        }));
    }
    let after = verify()?;
    if before != identity(&after) {
        return Err(IdentityError::Runtime("Artifact source identity changed".into()));
    }
    Ok(json!({
        "artifacts": entries, "history": binding.history, "session": binding.session,
        "source_digest": tail.digest, "incomplete": tail.incomplete, "issues": tail.issues, "scope": SCOPE,
    }))
}

