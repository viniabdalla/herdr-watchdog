//! Completed replies are data. Review proposes only; the caller explicitly applies
//! verified actions through TODO, after checking both the photo and source again.
use fancy_regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{atomic::AtomicBool, LazyLock},
    time::Duration,
};
use watchdog_base::{
    disk, exec,
    process::Process,
    pyjson::{dumps, Options, COMPACT},
    pytext::plain,
    sha256::sha256_hex,
};
use watchdog_identidade::{transcripts::evidence_tail, Binding};
use watchdog_todo::{
    edit::Action,
    long_run,
    snapshot::{Snapshot, Task},
};

static CONTRACT: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("review_contract.json")).unwrap());
fn contract(name: &str) -> &str {
    CONTRACT[name].as_str().unwrap()
}
fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("review pattern")
}
fn matches(pattern: &str, text: &str) -> bool {
    re(pattern).is_match(text).unwrap_or(false)
}
fn pieces<'a>(pattern: &str, text: &'a str) -> Vec<&'a str> {
    re(pattern).split(text).filter_map(Result::ok).collect()
}
fn fail<T>(message: &str) -> Result<T, String> {
    Err(message.into())
}
fn single(value: &Value, name: &str) -> Result<String, String> {
    let text = value.as_str().ok_or_else(|| format!("{name} text is empty or too long"))?;
    watchdog_todo::snapshot::single_line(text, name).map_err(|e| e.to_string())
}

#[derive(Clone)]
pub struct Source {
    pub binding: Binding,
    pub context: Value,
    pub id: Value,
    pub text: String,
    pub timestamp: String,
    pub key: String,
}
#[derive(Clone)]
pub struct Review {
    pub snapshot: Snapshot,
    pub source: Source,
    pub output: Value,
    pub actions: Vec<Action>,
    pub rejected: Vec<String>,
}

pub fn normalize(text: &str) -> Result<String, String> {
    let mut fence: Option<String> = None;
    let mut lines = vec![];
    let mark = re(r"^\s*(?:>\s*)*(`{3,}|~{3,})(.*)$");
    for line in text.lines() {
        if let Some(caps) = mark.captures(line).map_err(|e| e.to_string())? {
            let token = caps.get(1).unwrap().as_str();
            match &fence {
                None => fence = Some(token.into()),
                Some(open)
                    if open.starts_with(token.chars().next().unwrap()) && token.len() >= open.len() && caps.get(2).unwrap().as_str().trim().is_empty() =>
                {
                    fence = None
                }
                _ => {}
            }
        } else if fence.is_none() {
            lines.push(line);
        }
    }
    if fence.is_some() {
        return fail("Unclosed fence in completed reply; normalization context is incomplete");
    }
    let text = lines.join("\n");
    let text = re(r"(?<!\w)(\*\*|__)(?=\S)(.+?)(?<=\S)\1(?!\w)").replace_all(&text, "$2").into_owned();
    let text = re(r"`([^`\n]+)`").replace_all(&text, "$1").into_owned();
    if text.chars().count() > 12000 {
        return fail("Completed reply exceeds 12000 normalized Unicode characters; no proposals admitted");
    }
    Ok(text)
}

pub fn latest(binding: &Binding) -> Result<Option<Source>, String> {
    if binding.history.is_empty() || !Path::new(&binding.history).is_file() {
        return fail("Curador: aguardando a primeira resposta da sessão nova");
    }
    let tail = evidence_tail(Path::new(&binding.history), 4 * 1024 * 1024).map_err(|e| e.to_string())?;
    if tail.incomplete || tail.issues.iter().any(|i| i.contains("malformed")) {
        return fail("Partial or malformed source; wait for complete evidence");
    }
    let context = json!({"binding": binding.to_json(), "tail_digest": tail.digest, "tail_identity": [tail.identity.0, tail.identity.1], "tail_start": tail.start, "tail_size": tail.size});
    let mut latest = None;
    for (row, reference) in tail.records {
        let fallback = reference.rsplit(':').next().unwrap_or("");
        let (id, text) = if binding.kind == "codex" {
            if row["type"] != "event_msg" {
                continue;
            }
            let payload = row.get("payload").filter(|p| p.is_object()).ok_or("Malformed completed reply payload")?;
            if payload["type"] != "task_complete" {
                continue;
            }
            (
                payload
                    .get("turn_id")
                    .filter(|v| !v.is_null() && v.as_str() != Some(""))
                    .cloned()
                    .unwrap_or(json!(fallback)),
                payload.get("last_agent_message").cloned().unwrap_or(json!("")),
            )
        } else {
            if row["type"] != "assistant"
                || row.get("isSidechain").is_some_and(|v| v == true)
                || row.get("agentId").is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()))
            {
                continue;
            }
            let message = row.get("message").filter(|m| m.is_object()).ok_or("Malformed completed reply message")?;
            if message["stop_reason"] != "end_turn" {
                continue;
            }
            let parts = message["content"].as_array().ok_or("Malformed completed reply content")?;
            let text: Vec<_> = parts
                .iter()
                .filter(|p| p["type"] == "text")
                .map(|p| p.get("text").unwrap_or(&Value::Null).as_str().ok_or("Completed reply text is unavailable"))
                .collect::<Result<_, _>>()?;
            (
                message.get("id").or_else(|| row.get("uuid")).cloned().unwrap_or(json!(fallback)),
                json!(text.join("\n")),
            )
        };
        latest = Some((
            id,
            text.as_str().ok_or("Completed reply text is unavailable")?.to_string(),
            row["timestamp"].as_str().unwrap_or("").to_string(),
        ));
    }
    let Some((id, text, timestamp)) = latest else {
        if tail.start > 0 {
            return fail("No complete reply within the bounded transcript window; no older reply substituted");
        }
        return Ok(None);
    };
    let text = normalize(&text)?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    let id_text = id.as_str().map(str::to_string).unwrap_or_else(|| id.to_string());
    let key = sha256_hex(format!("{id_text}\0{text}").as_bytes());
    Ok(Some(Source {
        binding: binding.clone(),
        context,
        id,
        text,
        timestamp,
        key,
    }))
}
fn identities(task: &Task) -> [String; 2] {
    [plain(&task.title), plain(&task.id)]
}
fn mentions(text: &str, names: &[String]) -> bool {
    names
        .iter()
        .any(|name| !name.is_empty() && matches(&format!(r"(?<!\w){}(?!\w)", regex_escape(name)), text))
}
fn regex_escape(text: &str) -> String {
    text.chars()
        .map(|c| if "\\.^$|?*+()[]{}".contains(c) { format!("\\{c}") } else { c.to_string() })
        .collect()
}
fn relevant<'a>(reply: &'a str, task: &Task, tasks: &[Task]) -> Vec<&'a str> {
    pieces(r"(?<=[.!?])\s+|\n+", reply)
        .into_iter()
        .filter(|s| mentions(s, &identities(task)) || !tasks.iter().filter(|t| t.id != task.id).any(|t| mentions(s, &identities(t))))
        .collect()
}
fn supported(task: &Task, quote: &str, reply: &str, tasks: &[Task]) -> Result<(), String> {
    let reply = plain(reply);
    if relevant(&reply, task, tasks).iter().any(|s| matches(contract("UNCERTAIN"), s)) {
        return fail("Uncertain completion: contradictory, partial, pending or other-project evidence");
    }
    let subject = format!(
        "(?:{})",
        identities(task)
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| regex_escape(s))
            .collect::<Vec<_>>()
            .join("|")
    );
    let label = r#"(?:(?:the |a )?(?:task|tarefa|item)\s*:?\s*)?['"`]?"#;
    let boundary = r"(?:^|[.!?]\s+)";
    let passive = format!(
        r#"{boundary}{label}{subject}['"`]?\s*(?::|[-–—])?\s+(?:(?:is|are|was|were|has been|have been|foi|foram|esta|estao)\s+)?(?:fully |integralmente )?{}\b(?: successfully| com sucesso)?(?=\s*(?:[.!?,;]|$|and\b|e\b))"#,
        contract("COMPLETED")
    );
    let active = format!(r#"{boundary}(?:i |we )?(?:implemented|completed|finished)\s+{label}{subject}['"`]?(?=\s*(?:[.!?;,]|$))"#);
    if !matches(&passive, &plain(quote)) && !matches(&active, &plain(quote)) {
        return fail("Uncertain completion: an affirmative full-title or exact-ID task completion claim is required; tests alone are insufficient");
    }
    Ok(())
}
fn blocking(task: &Task, quote: &str, reason: &str, reply: &str, tasks: &[Task]) -> Result<(), String> {
    let subject = format!(
        "(?:{})",
        identities(task)
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| regex_escape(s))
            .collect::<Vec<_>>()
            .join("|")
    );
    let label = r#"(?:(?:the |a )?(?:task|tarefa|item)\s*:?\s*)?['"`]?"#;
    let relation = r"(?:\b(?:because|due to|by|porque|por|pois|devido a|pelo|pela)\b|:)";
    let predicate = format!(
        r"(?:(?:(?:(?:is|are|esta|estao)\s+)?(?:blocked|bloquead[oa]s?|impedid[oa]s?)\b\s*{relation})|(?:cannot|can['’]t|is unable to)\s+(?:run|proceed|continue|start|execute|connect|deploy|authenticate)\s+{relation}|(?:nao pode|nao consegue)\s+(?:prosseguir|continuar|executar|iniciar|conectar|autenticar|implantar)\s+{relation})"
    );
    let pattern = re(&format!(r#"^{label}{subject}['"`]?\s+{predicate}\s*(?P<cause>[^.!?;\n]+)[.!?]?$"#));
    let trim = |s: &str| s.trim_matches([' ', '.', '!', '?', ':', ';']).to_string();
    let cause = |sentence: &str| -> Option<String> {
        let caps = pattern.captures(sentence.trim()).ok()??;
        let c = trim(caps.name("cause")?.as_str());
        matches(&format!("^(?:{})$", contract("BLOCKING_CAUSE")), &c).then_some(c)
    };
    let reply = plain(reply);
    for sentence in relevant(&reply, task, tasks) {
        if sentence.trim().is_empty() {
            continue;
        }
        if matches(contract("BLOCKING_UNCERTAIN"), sentence) {
            return fail("Uncertain blocker: denied, resolved, contradictory or other-project evidence");
        }
        if cause(sentence).is_none() && !matches(&format!("^(?:{})$", contract("BLOCKING_CAUSE")), &trim(sentence)) {
            return fail("Uncertain blocker: relevant reply context is not a supported affirmative causal statement");
        }
    }
    if pieces(r"(?<=[.!?])\s+|\n+", &plain(quote))
        .iter()
        .any(|s| cause(s).as_deref() == Some(trim(&plain(reason)).as_str()))
    {
        return Ok(());
    }
    fail("Uncertain blocker: affirmative full-title/exact-ID impediment and literal causal reason required")
}

pub fn validate(output: &Value, snapshot: &Snapshot, reply: &str) -> Result<(Vec<Action>, Vec<String>), String> {
    if reply.chars().count() > 12000 {
        return fail("Completed reply exceeds 12000 normalized Unicode characters; no proposals admitted");
    }
    let keys = output.as_object().ok_or("Codex returned an invalid review format")?;
    if keys.len() != 3 || !["done", "blocked", "add"].iter().all(|k| keys.contains_key(*k)) {
        return fail("Codex returned an invalid review format");
    }
    let mut actions = vec![];
    let mut rejected = vec![];
    let mut existing: HashSet<String> = snapshot
        .tasks
        .iter()
        .map(|t| watchdog_todo::edit::strip_date(&t.title).to_lowercase())
        .collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for kind in ["done", "blocked", "add"] {
        let entries = output[kind]
            .as_array()
            .filter(|a| a.len() <= 16)
            .ok_or("Codex review exceeded its action limit")?;
        for entry in entries {
            if kind != "add" {
                if let Some(id) = entry["id"].as_str() {
                    *counts.entry(id.into()).or_default() += 1;
                }
            }
            let result = (|| -> Result<Action, String> {
                let object = entry.as_object().ok_or("Malformed proposal")?;
                let fields: &[&str] = match kind {
                    "add" => &["text", "evidence"],
                    "blocked" => &["id", "reason", "evidence"],
                    _ => &["id", "evidence"],
                };
                if object.len() != fields.len() || !fields.iter().all(|k| object.contains_key(*k)) {
                    return fail("Malformed proposal fields");
                }
                let quote = single(&entry["evidence"], "Evidence")?;
                if quote.chars().count() > 240 || !reply.contains(&quote) {
                    return fail("Evidence is not an exact quote from the completed reply");
                }
                let mut action = Action::of(kind);
                action.evidence = Some(quote.clone());
                if kind == "add" {
                    let text = single(&entry["text"], "Task")?;
                    if !existing.insert(text.to_lowercase()) {
                        return fail("Task is already recorded");
                    }
                    action.text = Some(text);
                } else {
                    let task = snapshot
                        .tasks
                        .iter()
                        .find(|t| !t.done && entry["id"].as_str() == Some(&t.id))
                        .ok_or("Proposal refers to an unknown or completed task")?;
                    action.id = Some(task.id.clone());
                    action.text = Some(task.text.clone());
                    if kind == "done" {
                        supported(task, &quote, reply, &snapshot.tasks)?;
                    }
                    if kind == "blocked" {
                        let reason = single(&entry["reason"], "Blocker")?;
                        blocking(task, &quote, &reason, reply, &snapshot.tasks)?;
                        action.reason = Some(reason);
                    }
                }
                Ok(action)
            })();
            match result {
                Ok(a) => actions.push(a),
                Err(e) => rejected.push(e),
            }
        }
    }
    let mut conflicts: Vec<_> = counts.into_iter().filter(|(_, n)| *n > 1).map(|(id, _)| id).collect();
    conflicts.sort();
    if !conflicts.is_empty() {
        rejected.push(format!("Conflicting status proposals were withheld for: {}", conflicts.join(", ")));
        actions.retain(|a| a.id.as_ref().is_none_or(|id| !conflicts.contains(id)));
    }
    Ok((actions, rejected))
}

fn ask(process: &Process, payload: &Value, cancel: &AtomicBool) -> Result<Value, String> {
    let folder = exec::TempDir::new("watchdog-review-").map_err(|e| e.to_string())?;
    let schema = folder.0.join("schema.json");
    let answer = folder.0.join("answer.json");
    disk::write_atomic_at(&schema, dumps(&CONTRACT["SCHEMA"], COMPACT).as_bytes()).map_err(|e| e.to_string())?;
    let account = process
        .env
        .get("WATCHDOG_CODEX_HOME")
        .or_else(|| process.env.get("CODEX_HOME"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| process.env.home().join(".codex"));
    let mut argv = vec![
        "codex".into(),
        "exec".into(),
        "--ignore-user-config".into(),
        "--ephemeral".into(),
        "--skip-git-repo-check".into(),
        "--sandbox".into(),
        "read-only".into(),
        "--model".into(),
        "gpt-6-luna".into(),
    ];
    for config in [
        "model_reasoning_effort=\"low\"".to_string(),
        format!("developer_instructions={}", watchdog_base::pyjson::quote(contract("RULES"), true)),
        "features.shell_tool=false".into(),
        "features.unified_exec=false".into(),
        "features.multi_agent=false".into(),
        "features.hooks=false".into(),
        "features.skip_host_skill_discovery=true".into(),
        "web_search=\"disabled\"".into(),
    ] {
        argv.extend(["-c".into(), config]);
    }
    argv.extend([
        "--output-schema".into(),
        schema.display().to_string(),
        "--output-last-message".into(),
        answer.display().to_string(),
        "-".into(),
    ]);
    let output = exec::run_input(&argv, &folder.0, dumps(payload, COMPACT).as_bytes(), &account, cancel, Duration::from_secs(90))?;
    if output.code != Some(0) || !answer.is_file() {
        return fail("Codex review unavailable. Check Codex login or usage limit.");
    }
    serde_json::from_slice(&disk::read_regular(&answer, disk::MAX_READ).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
pub fn review(process: &Process, snapshot: &Snapshot, source: Source, cancel: &AtomicBool, force: bool) -> Result<Review, String> {
    snapshot.assert_current().map_err(|e| e.to_string())?;
    let open: Vec<_> = snapshot.tasks.iter().filter(|t| !t.done).collect();
    if open.len() > 200 {
        return fail("Review supports up to 200 open tasks; no tasks were omitted silently");
    }
    let group = long_run::record(&snapshot.repo, &process.state_root())
        .map_err(|e| e.to_string())?
        .unwrap_or(Value::Null);
    let members: Vec<String> = group["members"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let tracked: Vec<_> = long_run::members(snapshot, &members)
        .into_iter()
        .flatten()
        .filter(|t| !t.done)
        .map(|t| t.id.clone())
        .collect();
    let key = sha256_hex(
        dumps(
            &json!([source.binding.to_json(), snapshot.digest, source.key, contract("RULES"), tracked]),
            Options { sort_keys: true, ..COMPACT },
        )
        .as_bytes(),
    );
    let path = format!("reviews/{key}.json");
    let root = process.state_root();
    let previous = disk::read_regular(&root.path().join(&path), disk::MAX_READ)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let output = if !force && previous.is_some() {
        previous.as_ref().unwrap()["output"].clone()
    } else {
        let mut payload = json!({"reply": source.text, "tasks": open.iter().map(|t| json!({"id": t.id, "text": t.text, "section": t.section})).collect::<Vec<_>>(), "completed_titles": snapshot.tasks.iter().filter(|t| t.done).rev().take(30).collect::<Vec<_>>().into_iter().rev().map(|t| t.title.clone()).collect::<Vec<_>>()});
        if !tracked.is_empty() {
            payload["long_run_ids"] = json!(tracked);
        }
        if let Some(previous) = previous {
            payload["previous_errors"] = json!(validate(&previous["output"], snapshot, &source.text)?.1);
        }
        let raw = ask(process, &payload, cancel)?;
        validate(&raw, snapshot, &source.text)?;
        root.write_atomic(Path::new(&path), dumps(&json!({"output": raw}), watchdog_base::pyjson::STATE).as_bytes())
            .map_err(|e| e.to_string())?;
        raw
    };
    snapshot.assert_current().map_err(|e| e.to_string())?;
    let current = latest(&source.binding)?.ok_or("No completed reply is available yet")?;
    if current.context != source.context {
        return fail("Evidence source changed during review");
    }
    let (actions, rejected) = validate(&output, snapshot, &source.text)?;
    Ok(Review {
        snapshot: snapshot.clone(),
        source,
        output,
        actions,
        rejected,
    })
}
/// Check again at confirmation; returns data only, never edits the TODO.
pub fn confirmed(review: &Review, live: &Binding, indices: &HashSet<usize>) -> Result<Vec<Action>, String> {
    review.snapshot.assert_current().map_err(|e| e.to_string())?;
    let source = latest(live)?.ok_or("No completed reply is available yet")?;
    if source.context != review.source.context || source.key != review.source.key {
        return fail("Conversation recipient or source changed; review again");
    }
    let actions = validate(&review.output, &review.snapshot, &source.text)?.0;
    if indices.iter().any(|i| *i >= actions.len()) {
        return fail("Proposal selection changed");
    }
    let mut indices: Vec<_> = indices.iter().copied().collect();
    indices.sort();
    Ok(indices.into_iter().map(|i| actions[i].clone()).collect())
}
