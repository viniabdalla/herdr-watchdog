//! Kit do lider, lado do executor (`watchdog kit …`, T32/T33): porta de
//! `watchdog_app/leader_kit.py` e do `encerrar` de `progress_notices.py`. Cria a worktree e a branch a
//! partir da branch de integracao, abre o pane do executor na aba da leva, entrega o contrato e guarda
//! o registro `.watchdog/executors.json` versao 1, igual ao do Python (spec #49, historias 19 a 21).
//!
//! Git, comandos e o Herdr vem da Base. Nao ha push, agendador, repeticao nem integracao aqui. O que
//! o Python faria de um jeito que so ele sabe descrever (JSON invalido, UTF-8 invalido, texto de
//! erro de `argparse`) volta como `Fail::Declined` antes de qualquer mutacao: a resposta e `NotMine`.
use crate::kit_args::{Abrir, Kit};
use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use watchdog_base::clock::today_local;
use watchdog_entrega::{send_confirming, Entrega, SendError, SendOptions, Watcher};
use watchdog_base::disk::{self, py_path_str, resolve, write_atomic_at, StateRoot, MAX_READ};
use watchdog_base::git::{git, notify_send};
use watchdog_base::herdr::Herdr;
use watchdog_base::panelock::PaneLocks;
use watchdog_base::pyjson::{dumps, PRETTY_UTF8, STATE};
use watchdog_base::pytext::{decode_utf8, is_space, strip};
use watchdog_base::route::Answer;

pub enum Fail {
    Message(String),
    /// A forma ou o conteudo que so o `argparse` ou o JSON do Python julgam: nada foi feito.
    Declined,
}

impl From<&str> for Fail {
    fn from(message: &str) -> Fail {
        Fail::Message(message.into())
    }
}

impl From<String> for Fail {
    fn from(message: String) -> Fail {
        Fail::Message(message)
    }
}

type R<T> = Result<T, Fail>;

/// Tudo o que o kit recebe do mundo, ja interpretado pelo chamador (a Base nao le o ambiente).
pub struct Context {
    pub locks: PaneLocks,
    pub state: StateRoot,
    pub herdr_bin: OsString,
    /// Raiz do Watchdog (`ROOT` do Python): onde estao `watchdog` e `docs/dispatch.md`.
    pub root: PathBuf,
    pub cwd: PathBuf,
    /// Como reinvocar o vigia em segundo plano da Entrega.
    pub watcher: Option<Watcher>,
}

const HARNESSES: [&str; 2] = ["codex", "claude"];

fn key<'a>(value: &'a Value, name: &str) -> Result<&'a Value, String> {
    value.get(name).ok_or_else(|| format!("'{name}'"))
}

fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    key(value, name)?.as_str().ok_or_else(|| format!("'{name}'"))
}

/// `Path.read_text()`: UTF-8 com quebras de linha universais.
fn read_text(path: &Path) -> R<String> {
    let bytes = disk::read_regular(path, MAX_READ).map_err(|e| Fail::Message(disk::os_error_message(&e, Some(path))))?;
    let raw = decode_utf8(&bytes).map_err(Fail::Message)?;
    Ok(raw.replace("\r\n", "\n").replace('\r', "\n"))
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    starts
}

/// `^## Dispatch\s*\n(.*?)(?=^## |\Z)` com `re.M | re.S`.
fn dispatch_section(text: &str) -> Option<&str> {
    for start in line_starts(text) {
        let Some(after) = text[start..].strip_prefix("## Dispatch") else { continue };
        let blank = after.len() - after.trim_start_matches(is_space).len();
        let Some(last_newline) = after[..blank].rfind('\n') else { continue };
        let body = start + "## Dispatch".len() + last_newline + 1;
        let end = line_starts(text).into_iter().find(|&p| p >= body && text[p..].starts_with("## ")).unwrap_or(text.len());
        return Some(&text[body..end]);
    }
    None
}

/// `^<label>:\s*([^\n]+)` com `re.M`: o primeiro rotulo no inicio de uma linha.
fn labelled<'a>(section: &'a str, label: &str) -> Option<&'a str> {
    let prefix = format!("{label}:");
    for start in line_starts(section) {
        let Some(after) = section[start..].strip_prefix(prefix.as_str()) else { continue };
        let rest = after.trim_start_matches(is_space);
        if !rest.is_empty() {
            return Some(rest.split('\n').next().unwrap_or(""));
        }
        // so espacos ate o fim: o valor seria vazio, e a ausencia diz o mesmo
    }
    None
}

#[derive(Clone)]
struct Config {
    integration: String,
    model: String,
    effort: String,
    permissions: String,
    harness: String,
    dispatch: String,
    task_ledger: String,
}

fn configuration(repo: &Path) -> R<Config> {
    let file = read_text(&repo.join("AGENTS.md"))?;
    let section = dispatch_section(&file).ok_or_else(|| Fail::Message("AGENTS.md precisa da seção Dispatch".into()))?;
    for label in ["Branch de integração", "Checkout de integração", "Harness dos executores",
                  "Modelo dos executores", "Esforço dos executores", "Permissões dos executores",
                  "Testes obrigatórios", "Testes do executor", "Testes da integração",
                  "Limites", "Sempre porta única", "Registro de tarefas"] {
        if let Some(value) = labelled(section, label) {
            if value.split('<').skip(1).any(|tail| tail.split('>').next().is_some_and(|inner| !inner.is_empty() && tail.contains('>'))) {
                return Err(format!("Dispatch field {label} still holds a placeholder").into());
            }
        }
    }
    let mut values: Vec<String> = Vec::new();
    for label in ["Branch de integração", "Modelo dos executores", "Esforço dos executores", "Permissões dos executores"] {
        let found = labelled(section, label).filter(|v| !v.trim_matches([' ', '`', '<', '>']).is_empty());
        let Some(found) = found else { return Err(Fail::Message(format!("Dispatch precisa de {label}"))) };
        values.push(strip(found).trim_matches('`').to_string());
    }
    let mut effort = values[2].clone();
    effort = match effort.to_lowercase().as_str() {
        "médio" | "medio" => "medium".into(),
        "baixo" => "low".into(),
        "alto" => "high".into(),
        _ => effort,
    };
    if !["minimal", "low", "medium", "high", "xhigh", "max"].contains(&effort.as_str()) {
        return Err("Esforço dos executores inválido".to_string().into());
    }
    if !["full access", "danger-full-access", "workspace-write", "read-only"].contains(&values[3].to_lowercase().as_str()) {
        return Err("Permissões dos executores não reconhecidas".to_string().into());
    }
    let harness = labelled(section, "Harness dos executores")
        .map(|v| strip(v).trim_matches(['`', '<', '>']).to_lowercase())
        .unwrap_or_else(|| "codex".into());
    if !HARNESSES.contains(&harness.as_str()) {
        return Err("Harness dos executores deve ser codex ou claude".to_string().into());
    }
    let task_ledger = labelled(section, "Registro de tarefas")
        .map(|v| strip(v).trim_matches('`').to_string()).unwrap_or_default();
    Ok(Config { task_ledger, integration: values[0].clone(), model: values[1].clone(), effort, permissions: values[3].clone(), harness, dispatch: strip(section).to_string() })
}

fn agent_arguments(harness: &str, model: &str, effort: &str, permissions: &str) -> Vec<String> {
    let permissions = permissions.to_lowercase();
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    if harness == "claude" {
        let mode = match permissions.as_str() {
            "full access" | "danger-full-access" => s(&["--dangerously-skip-permissions"]),
            "workspace-write" => s(&["--permission-mode", "acceptEdits"]),
            _ => s(&["--permission-mode", "plan"]),
        };
        let effort = if effort == "minimal" { "low" } else { effort };
        let mut out = s(&["--model", model, "--effort", effort]);
        out.extend(mode);
        return out;
    }
    let sandbox = if permissions == "full access" { "danger-full-access".to_string() } else { permissions };
    let mut out = s(&["--no-daemon", "--model", model, "--sandbox", &sandbox, "--ask-for-approval", "never", "-c"]);
    out.push(format!("model_reasoning_effort=\"{effort}\""));
    out
}

/// `shlex.quote`.
pub(crate) fn quote(arg: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if arg.is_empty() {
        return "''".into();
    }
    if arg.chars().all(safe) {
        return arg.into();
    }
    format!("'{}'", arg.replace('\'', "'\"'\"'"))
}

fn ignored_directories(repo: &Path) -> R<()> {
    let common = git(repo, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let exclude = PathBuf::from(common).join("info/exclude");
    if let Some(parent) = exclude.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Fail::Message(disk::os_error_message(&e, Some(parent))))?;
    }
    let existing = if exclude.exists() { read_text(&exclude)? } else { String::new() };
    let lines: Vec<&str> = watchdog_base::pytext::splitlines(&existing);
    let missing: Vec<&str> = ["/.worktrees/", "/.watchdog/"].into_iter().filter(|p| !lines.contains(p)).collect();
    if !missing.is_empty() {
        use std::io::Write;
        let mut stream = std::fs::OpenOptions::new().append(true).create(true).open(&exclude).map_err(|e| Fail::Message(disk::os_error_message(&e, Some(&exclude))))?;
        let lead = if !existing.is_empty() && !existing.ends_with('\n') { "\n" } else { "" };
        stream.write_all(format!("{lead}{}\n", missing.join("\n")).as_bytes()).map_err(|e| Fail::Message(e.to_string()))?;
    }
    Ok(())
}

fn registry_path(repo: &Path) -> PathBuf {
    repo.join(".watchdog/executors.json")
}

fn registry(repo: &Path) -> R<Value> {
    let path = registry_path(repo);
    let project = py_path_str(repo);
    if !path.exists() {
        return Ok(json!({"version": 1, "project": project, "executors": []}));
    }
    let bytes = disk::read_regular(&path, MAX_READ).map_err(|_| Fail::Declined)?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| Fail::Declined)?;
    if !value.is_object() {
        return Err(Fail::Declined);
    }
    let version_ok = matches!(value.get("version"), Some(Value::Bool(true))) || value.get("version").and_then(Value::as_f64) == Some(1.0);
    if !version_ok || value.get("project").and_then(Value::as_str) != Some(project.as_str()) {
        return Err(Fail::Message("Registro de executores pertence a outro projeto ou versão".into()));
    }
    Ok(value)
}

fn save(repo: &Path, data: &Value) -> Result<(), String> {
    write_atomic_at(&registry_path(repo), dumps(data, STATE).as_bytes()).map_err(|e| disk::os_error_message(&e, None))
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn number(value: f64) -> Value {
    serde_json::Number::from_f64(value).map(Value::Number).unwrap_or(Value::Null)
}

fn hold<'a>(context: &'a Context, pane: &str, session: Option<&str>) -> R<watchdog_base::panelock::PaneLock> {
    context.locks.hold(pane, session, None).map_err(|e| Fail::Message(format!("{e:?}")))
}

fn list(context: &Context, repo: &Path, group: Option<&str>) -> R<Value> {
    let value = crate::registry::recover(&context.locks, &context.herdr_bin, repo, registry(repo)?)?;
    let mut kept = Vec::new();
    for record in key(&value, "executors")?.as_array().ok_or("'executors'")? {
        if group.is_none() || key(record, "group")?.as_str() == group {
            kept.push(record.clone());
        }
    }
    let mut result = value.clone();
    result["executors"] = Value::Array(kept);
    Ok(result)
}

fn matching<'a>(executors: &'a mut [Value], group: &str, ticket: &str) -> R<Vec<&'a mut Value>> {
    let mut found = Vec::new();
    for record in executors.iter_mut() {
        if key(record, "group").map_err(Fail::Message)?.as_str() == Some(group) && key(record, "ticket")?.as_str() == Some(ticket) {
            found.push(record);
        }
    }
    Ok(found)
}

fn check(context: &Context, repo: &Path, group: &str, ticket: &str, step: i64, summary: &str) -> R<Value> {
    if !(1..=3).contains(&step) || strip(summary).is_empty() {
        return Err("Checagem exige etapa 1–3 e resumo".to_string().into());
    }
    let _held = hold(context, &format!("kit:{}", py_path_str(repo)), None)?;
    let mut data = registry(repo)?;
    let executors = data.get_mut("executors").and_then(Value::as_array_mut).ok_or("'executors'")?;
    let mut matches = matching(executors, group, ticket)?;
    if matches.len() != 1 {
        return Err("Executor sem correspondência única no grupo".to_string().into());
    }
    let record = matches.remove(0);
    let map = record.as_object_mut().ok_or(Fail::Declined)?;
    let checks = map.entry("checks").or_insert_with(|| json!([])).as_array_mut().ok_or(Fail::Declined)?;
    if step as usize != checks.len() + 1 {
        return Err("Registre cada checagem em ordem, sem repetir etapas".to_string().into());
    }
    checks.push(json!({"step": step, "checked_at": number(now()), "summary": strip(summary)}));
    let result = Value::Object(map.clone());
    save(repo, &data)?;
    Ok(result)
}

// -- abrir -----------------------------------------------------------------------------------------------

struct Contract<'a> {
    context: &'a Context,
    record: &'a Value,
    config: &'a Config,
}

fn ledger_issue(repo: &Path, acceptance: &str) -> R<String> {
    let path = repo.join(acceptance);
    if path.is_file() {
        let source = read_text(&path)?;
        if let Some(rest) = source.strip_prefix("---\n") {
            if let Some((header, _)) = rest.split_once("\n---") {
                for line in header.lines() {
                    if let Some(number) = line.strip_prefix("number:") {
                        let number = number.trim_matches([' ', '\t']);
                        if !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()) {
                            return Ok(number.to_string());
                        }
                    }
                }
            }
        }
    }
    let name = acceptance.rsplit('/').next().unwrap_or(acceptance);
    let n = name.bytes().take_while(|c| c.is_ascii_digit()).count();
    if n > 0 && (n == name.len() || matches!(name.as_bytes()[n], b'-' | b'.')) {
        return Ok(name[..n].to_string());
    }
    Err("Ledger record needs an issue number in the acceptance pointer or its frontmatter".into())
}

fn ledger_step(c: &Contract) -> R<String> {
    if c.config.task_ledger.is_empty() { return Ok(String::new()); }
    let r = c.record;
    let repo = Path::new(text(r, "project")?);
    let worktree = Path::new(text(r, "worktree")?).strip_prefix(repo).map_err(|e| e.to_string())?;
    let issue = ledger_issue(repo, text(r, "acceptance")?)?;
    let prefix = format!("{} · {} (#{issue}) · {}: ", repo.file_name().unwrap_or_default().to_string_lossy(), text(r, "ticket")?, py_path_str(worktree));
    let agent = if r.get("harness").and_then(Value::as_str) == Some("claude") { "claude-code" } else { "codex-cli" };
    let model = text(r, "model")?;
    let template = read_text(&c.context.root.join("docs/templates/task-ledger-contract.md"))?;
    // Substitute only template tokens, keeping command/model contents literal.
    let mut body = String::new();
    let mut rest = template.as_str();
    while let Some((before, after)) = rest.split_once("{{") {
        body.push_str(before);
        let Some((name, tail)) = after.split_once("}}") else { body.push_str("{{"); rest = after; break };
        body.push_str(match name {
            "command" => &c.config.task_ledger, "prefix" => &prefix,
            "agent" => agent, "model" => model, _ => return Err("Unknown ledger template token".into()),
        });
        rest = tail;
    }
    body.push_str(rest);
    body.push('\n');
    Ok(body)
}

fn contract(c: &Contract) -> R<String> {
    let r = c.record;
    let dispatch_path = c.context.root.join("docs/dispatch.md");
    let dispatch = py_path_str(&dispatch_path);
    let mut words = vec![py_path_str(&c.context.root.join("watchdog")), "aviso".into(), "--lider".into(), text(r, "leader")?.into(), "--pane".into(), text(r, "pane")?.into(), "--ticket".into(), text(r, "ticket")?.into()];
    if let Some(session) = r.get("herdr_session").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        words.extend(["--session".to_string(), session.to_string()]);
    }
    let notice = words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ");
    let (group, project, worktree, branch, pane, leader) = (text(r, "group")?, text(r, "project")?, text(r, "worktree")?, text(r, "branch")?, text(r, "pane")?, text(r, "leader")?);
    let (acceptance, spec) = (text(r, "acceptance")?, text(r, "spec")?);
    let template = read_text(&dispatch_path)?;
    let ledger = ledger_step(c)?;
    if let Some(axis) = r.get("review_axis").and_then(Value::as_str).filter(|a| !a.is_empty()) {
        let marker = format!("### Contrato-modelo {axis}\n");
        let body = template.split_once(marker.as_str()).ok_or("list index out of range")?.1;
        let body = body.split("\n### ").next().unwrap_or("");
        let (base, head, report) = (text(r, "review_base")?, text(r, "review_head")?, text(r, "report")?);
        return Ok(format!(
            "Revisor {axis} · grupo {group}\nProjeto: {project}\nWorktree: {worktree}\nBranch: {branch}\nPane próprio: {pane}\nPane líder: {leader}\nIntervalo fixo: {base}..{head}\nAceite: {acceptance}\nSpec/plano: {spec}\nRelatório: {report}\nLeia {dispatch}.\n\n{body}\n{ledger}Aviso após salvar: {notice} pronto --commit {head} --testes 'revisão somente leitura' --resumo 'Relatório {report}; N achados; pior: SEVERIDADE'\nDúvida não decidida: {notice} BLOQUEIO --duvida TEXTO\n"
        ));
    }
    let footer = template.split_once("## Rodapé comum do contrato\n").ok_or("list index out of range")?.1;
    let footer = footer.split("### CLI de aviso").next().unwrap_or("");
    let glossary = if Path::new(project).join("GLOSSARY.md").is_file() { "GLOSSARY.md, " } else { "" };
    let footer = if glossary.is_empty() { footer.replace(" e `GLOSSARY.md`", "") } else { footer.to_string() };
    let harness = r.get("harness").and_then(Value::as_str).unwrap_or("codex");
    Ok(format!(
        "Executor {ticket} · grupo {group}\nHarness e modelo deste executor: {harness} · {model}\nProjeto: {project}\nWorktree: {worktree}\nBranch: {branch}\nPane próprio: {pane}\nPane líder: {leader}\nAceite: {acceptance}\nSpec/plano: {spec}\nLeia {glossary}AGENTS.md (## Dispatch) e {dispatch}.\nConfiguração do projeto:\n{config}\n\n{footer}\nAntes do último commit: git merge {integration}; execute os testes obrigatórios do Dispatch. Não abra outros executores.\n{ledger}Pronto: {notice} pronto --commit SHA --testes RESULTADO --resumo RESUMO\nDúvida não decidida: {notice} BLOQUEIO --duvida TEXTO\n",
        ticket = text(r, "ticket")?,
        model = text(r, "model")?,
        config = c.config.dispatch,
        integration = quote(&c.config.integration),
    ))
}

fn pane_value(call: Result<Value, watchdog_base::herdr::HerdrError>, name: &str) -> Result<Value, String> {
    let result = call.map_err(|e| e.to_string())?;
    Ok(key(&result, name)?.clone())
}

fn checked(api: &Herdr, pane: &Value) -> Result<Value, String> {
    let live = pane_value(api.pane_get(text(pane, "pane_id")?), "pane")?;
    if key(&live, "terminal_id")? != key(pane, "terminal_id")? {
        return Err("Pane terminal changed; refusing to rearrange it".into());
    }
    Ok(live)
}

fn native_session(live: &Value) -> Value {
    match live.get("agent_session").filter(|v| v.as_object().is_some_and(|m| !m.is_empty())) {
        Some(native) if native.get("kind").and_then(Value::as_str) == Some("id") => native.get("value").cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn is_ready_group(r: &Value, group: &str, workspace: &str, session: Option<&str>) -> Result<bool, String> {
    Ok(key(r, "group")?.as_str() == Some(group)
        && key(r, "workspace")?.as_str() == Some(workspace)
        && r.get("herdr_session").and_then(Value::as_str) == session
        && key(r, "state")?.as_str() == Some("ready"))
}

fn open(context: &Context, repo: &Path, a: &Abrir) -> R<Value> {
    let ticket_ok = {
        let t = a.ticket.as_bytes();
        !t.is_empty() && t.len() <= 40 && t[0].is_ascii_alphanumeric() && t.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
    };
    if !ticket_ok {
        return Err("Ticket deve ser um identificador simples".to_string().into());
    }
    if a.capacidade < 1 {
        return Err("Capacidade deve ser positiva".to_string().into());
    }
    let config = configuration(repo)?;
    if !config.task_ledger.is_empty() { ledger_issue(repo, &a.aceite)?; }
    let harness = a.harness.clone().unwrap_or_else(|| config.harness.clone()).to_lowercase();
    if !HARNESSES.contains(&harness.as_str()) {
        return Err("Harness deve ser codex ou claude".to_string().into());
    }
    let model = a.modelo.clone().unwrap_or_else(|| config.model.clone());
    if harness == "claude" && !["claude", "opus", "sonnet", "haiku", "fable"].iter().any(|p| model.starts_with(p)) {
        return Err(format!("Modelo {model} não é do Claude; informe --modelo").into());
    }
    let mut base = git(repo, &["rev-parse", "--verify", &format!("refs/heads/{}", config.integration)])?;
    let reviewing = a.revisor.is_some() || a.base.is_some() || a.fim.is_some();
    let (mut review_base, mut review_head) = (String::new(), String::new());
    if reviewing {
        let (Some(_), Some(b), Some(h)) = (a.revisor.as_ref(), a.base.as_ref(), a.fim.as_ref()) else {
            return Err("Revisor exige eixo, base e fim do intervalo".to_string().into());
        };
        review_base = git(repo, &["rev-parse", "--verify", "--end-of-options", &format!("{b}^{{commit}}")])?;
        review_head = git(repo, &["rev-parse", "--verify", "--end-of-options", &format!("{h}^{{commit}}")])?;
        base = review_head.clone();
    }
    let api = Herdr::new(context.herdr_bin.clone(), a.session.clone());
    let _held = hold(context, &format!("kit:{}", py_path_str(repo)), None)?;
    let mut data = registry(repo)?;
    {
        let existing = data.get("executors").and_then(Value::as_array).ok_or("'executors'")?;
        for r in existing {
            if key(r, "ticket")?.as_str() == Some(&a.ticket) && key(r, "group")?.as_str() == Some(&a.grupo) {
                return Err("Executor já registrado; confira antes de repetir".to_string().into());
            }
        }
    }
    ignored_directories(repo)?;
    let run_dir = repo.join(".watchdog/run").join(today_local());
    std::fs::create_dir_all(&run_dir).map_err(|e| disk::os_error_message(&e, Some(&run_dir)))?;
    let identity = disk::uuid4_hex();
    let branch = format!("watchdog/{}/{}", &identity[..8], a.ticket);
    let tree = repo.join(".worktrees").join(&a.ticket);
    if tree.exists() {
        return Err("Worktree já existe; preserve e confira antes de repetir".to_string().into());
    }
    let mut record = json!({
        "id": identity, "project": py_path_str(repo), "group": a.grupo, "ticket": a.ticket, "leader": a.lider,
        "workspace": a.workspace, "leva": a.leva, "dependencies": a.depende,
        "branch": branch, "integration": config.integration, "base": base, "worktree": py_path_str(&tree),
        "acceptance": a.aceite, "spec": a.spec, "harness": harness, "model": model, "effort": config.effort,
        "herdr_session": a.session, "pane": null, "terminal": null, "session": null, "tab": null,
        "contract": py_path_str(&run_dir.join(format!("{}-{}-contrato.md", a.ticket, &identity[..8]))),
        "state": "preparing", "operation": "worktree", "created": today_local(), "created_at": number(now()),
    });
    if let Some(axis) = &a.revisor {
        let m = record.as_object_mut().unwrap();
        m.insert("review_axis".into(), json!(axis));
        m.insert("review_base".into(), json!(review_base));
        m.insert("review_head".into(), json!(review_head));
        m.insert("report".into(), json!(py_path_str(&run_dir.join(format!("{}-{}-relatorio.md", a.ticket, &identity[..8])))));
    }
    data["executors"].as_array_mut().unwrap().push(record);
    let index = data["executors"].as_array().unwrap().len() - 1;
    save(repo, &data)?;
    let outcome = launch(context, repo, a, &config, &api, &mut data, index, &tree, &branch, &base, &identity, &harness, &model);
    match outcome {
        Ok(()) => Ok(data["executors"][index].clone()),
        Err(error) => {
            let error = crate::progress::error_text(&error);
            let record = data["executors"][index].as_object_mut().unwrap();
            record.insert("state".into(), json!("failed"));
            record.insert("error".into(), json!(error));
            save(repo, &data)?;
            Err(format!("Abertura não confirmada; recursos preservados, sem repetição automática: {error}").into())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn launch(context: &Context, repo: &Path, a: &Abrir, config: &Config, api: &Herdr, data: &mut Value, index: usize, tree: &Path, branch: &str, base: &str, identity: &str, harness: &str, model: &str) -> Result<(), String> {
    macro_rules! record {
        () => {
            data["executors"][index].as_object_mut().unwrap()
        };
    }
    git(repo, &["worktree", "add", "-b", branch, &py_path_str(tree), base])?;
    record!().insert("operation".into(), json!("pane"));
    save(repo, data)?;
    // Tarefas dependentes seguem a leva da dependencia; olha a ocupacao viva, inclusive de panes que o kit nao criou.
    let mut eligible: Vec<Value> = Vec::new();
    for (i, r) in data["executors"].as_array().unwrap().iter().enumerate() {
        if i != index && is_ready_group(r, &a.grupo, &a.workspace, a.session.as_deref())? {
            eligible.push(r.clone());
        }
    }
    let mut candidates: Vec<Value> = Vec::new();
    for r in eligible.iter().rev() {
        if a.depende.iter().any(|d| Some(d.as_str()) == key(r, "ticket").ok().and_then(Value::as_str)) {
            candidates.push(r.clone());
        }
    }
    for r in eligible.iter().rev() {
        if key(r, "leva")?.as_str() == Some(&a.leva) && !candidates.contains(r) {
            candidates.push(r.clone());
        }
    }
    let mut target: Option<Value> = None;
    if !candidates.is_empty() {
        let live = pane_value(api.pane_list(&a.workspace), "panes")?;
        let live = live.as_array().ok_or("'panes'")?;
        for candidate in &candidates {
            let mut members = Vec::new();
            for p in live {
                if key(p, "tab_id")? == key(candidate, "tab")? {
                    members.push(p);
                }
            }
            let mut anchor = None;
            for p in &members {
                if key(p, "pane_id")? == key(candidate, "pane")? && key(p, "terminal_id")? == key(candidate, "terminal")? {
                    anchor = Some((*p).clone());
                    break;
                }
            }
            if let Some(found) = anchor.filter(|_| (members.len() as i64) < a.capacidade) {
                record!().insert("leva".into(), key(candidate, "leva")?.clone());
                target = Some(found);
                break;
            }
        }
    }
    let pane = match &target {
        Some(anchor) => pane_value(api.pane_split_down(text(anchor, "pane_id")?, &py_path_str(tree)), "pane")?,
        None => pane_value(api.tab_create(&a.workspace, &py_path_str(tree), &a.leva), "root_pane")?,
    };
    {
        let (id, terminal, tab) = (key(&pane, "pane_id")?.clone(), key(&pane, "terminal_id")?.clone(), key(&pane, "tab_id")?.clone());
        let m = record!();
        m.insert("pane".into(), id);
        m.insert("terminal".into(), terminal);
        m.insert("tab".into(), tab);
        m.insert("operation".into(), json!("start"));
    }
    save(repo, data)?;
    let file = PathBuf::from(text(&data["executors"][index], "contract")?);
    let body = contract(&Contract { context, record: &data["executors"][index], config }).map_err(|f| match f {
        Fail::Message(m) => m,
        Fail::Declined => "contract".into(),
    })?;
    std::fs::write(&file, &body).map_err(|e| disk::os_error_message(&e, Some(&file)))?;
    let argv = agent_arguments(harness, model, &config.effort, &config.permissions);
    api.agent_start(&format!("wd-{}", &identity[..12]), harness, text(&data["executors"][index], "pane")?, 15000, &argv).map_err(|e| e.to_string())?;
    let live = checked(api, &pane)?;
    if live.get("agent").and_then(Value::as_str) != Some(harness) {
        return Err("Harness do executor não confirmado".into());
    }
    record!().insert("session".into(), native_session(&live));
    record!().insert("operation".into(), json!("contract"));
    save(repo, data)?;
    {
        // Spec #66, historia 36: o contrato entra pela porta de envio da Entrega, que segura a trava do pane.
        let pane_id = text(&data["executors"][index], "pane")?.to_string();
        let prompt = read_text(&file).map_err(|f| match f {
            Fail::Message(m) => m,
            Fail::Declined => "contract".into(),
        })?;
        let entrega = Entrega { locks: context.locks.clone(), herdr_bin: context.herdr_bin.clone(), watcher: context.watcher.clone() };
        let receipt = file.with_extension("receipt.json");
        write_atomic_at(&receipt, dumps(&json!(false), STATE).as_bytes()).map_err(|e| e.to_string())?;
        record!().insert("contract_receipt".into(), json!(py_path_str(&receipt)));
        save(repo, data)?;
        let callback = json!({"path": py_path_str(&receipt), "expected": false, "value": true});
        match send_confirming(&entrega, &pane_id, &prompt, a.session.as_deref(), &SendOptions::default(), Some(callback)) {
            Ok(_) => {}
            Err(SendError::Pending(_)) => {
                record!().insert("state".into(), json!("waiting_contract"));
                record!().insert("delivery_status".into(), json!(format!(
                    "Contrato guardado; esvazie o compositor ou aperte Enter no pane {pane_id}; confirmação automática, sem reenviar.")));
                save(repo, data)?;
                return Ok(());
            }
            Err(SendError::Failed(m)) => return Err(m),
        }
    }
    let live = checked(api, &pane)?;
    if live.get("agent").and_then(Value::as_str) != Some(harness) {
        return Err("Harness mudou após submissão do contrato".into());
    }
    record!().insert("session".into(), native_session(&live));
    record!().insert("state".into(), json!("ready"));
    record!().insert("operation".into(), Value::Null);
    save(repo, data)?;
    Ok(())
}

// -- encerrar --------------------------------------------------------------------------------------------

fn entries(values: &[String], fields: &[&str]) -> R<Vec<Map<String, Value>>> {
    let mut result = Vec::new();
    for value in values {
        let parts: Vec<&str> = value.splitn(fields.len(), '|').map(strip).collect();
        if parts.len() != fields.len() || parts.iter().any(|p| p.is_empty()) {
            return Err(format!("Use {}, sem campos vazios", fields.join("|")).into());
        }
        result.push(fields.iter().zip(parts).map(|(k, v)| (k.to_string(), json!(v))).collect());
    }
    Ok(result)
}

/// `^(?:\d{4}-\d{2}-\d{2} )?(T\d+)\b`
fn ticket_alias(title: &str) -> Option<&str> {
    let b = title.as_bytes();
    let dated = b.len() >= 11 && (0..11).all(|i| match i {
        4 | 7 => b[i] == b'-',
        10 => b[i] == b' ',
        _ => b[i].is_ascii_digit(),
    });
    let rest = if dated { &title[11..] } else { title };
    let tail = rest.strip_prefix('T')?;
    let n = tail.bytes().take_while(u8::is_ascii_digit).count();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    if n == 0 || tail[n..].chars().next().is_some_and(word) {
        return None;
    }
    Some(&rest[..1 + n])
}

fn finish(context: &Context, repo: &Path, group: &str, completed: &[String], blocked: &[String]) -> R<Value> {
    let _lock = watchdog_todo::snapshot::locked(repo, &context.state).map_err(|e| Fail::Message(e.0))?;
    let mut state = match watchdog_todo::long_run::record(repo, &context.state) {
        Ok(state) => state,
        Err(e) if e.0 == "Grupo do long run inválido" => return Err(Fail::Message(e.0)),
        Err(_) => return Err(Fail::Declined),
    };
    let members: Vec<String> = state.as_ref().and_then(|s| s.get("members")).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let valid = state.as_ref().is_some_and(|s| !members.is_empty() && s.get("base").and_then(Value::as_str) == Some(group));
    if !valid {
        return Err("Grupo ausente ou alterado; confira o grupo atual".to_string().into());
    }
    let state = state.as_mut().unwrap();
    let snapshot = watchdog_todo::Snapshot::read(repo).map_err(|e| Fail::Message(e.0))?;
    let tasks = watchdog_todo::long_run::members(&snapshot, &members);
    let resolve = |selector: &str| -> R<(String, String, bool)> {
        let mut matches = Vec::new();
        for (member, task) in members.iter().zip(&tasks) {
            let Some(task) = task else { continue };
            let alias = ticket_alias(&task.title).unwrap_or(&task.title);
            let bare = member.strip_prefix("id:").unwrap_or(member);
            if [member.as_str(), task.id.as_str(), task.title.as_str(), alias, bare].contains(&selector) {
                matches.push((member.clone(), alias.to_string(), task.done));
            }
        }
        if matches.len() != 1 {
            return Err(format!("Tarefa fora do grupo ou sem correspondência única: {selector}").into());
        }
        Ok(matches.remove(0))
    };
    let mut done = entries(completed, &["ticket", "evidence"])?;
    let mut waiting = entries(blocked, &["ticket", "reason", "next_step"])?;
    let mut reported = Vec::new();
    for (index, item) in done.iter_mut().chain(waiting.iter_mut()).enumerate() {
        let (identity, label, is_done) = resolve(item["ticket"].as_str().unwrap())?;
        item.insert("identity".into(), json!(identity));
        item.insert("ticket".into(), json!(label));
        if index < completed.len() && !is_done {
            return Err("Tarefa concluída precisa estar concluída no TODO".to_string().into());
        }
        reported.push(identity);
    }
    let (mut want, mut got) = (members.clone(), reported);
    want.sort();
    got.sort();
    if want != got {
        return Err("Resumo deve listar cada tarefa do grupo uma única vez".to_string().into());
    }
    let s = |m: &Map<String, Value>, k: &str| m[k].as_str().unwrap().to_string();
    let mut lines: Vec<String> = waiting.iter().map(|i| format!("Bloqueada {} · motivo: {} · próximo passo: {}", s(i, "ticket"), s(i, "reason"), s(i, "next_step"))).collect();
    lines.extend(done.iter().map(|i| format!("Concluída {} · evidência: {}", s(i, "ticket"), s(i, "evidence"))));
    let body = lines.join("\n");
    let mut title = format!("Meta encerrada · {} de {}", done.len(), tasks.len());
    if !waiting.is_empty() {
        let parts: Vec<String> = waiting.iter().map(|i| format!("{} · {} · próximo passo: {}", s(i, "ticket"), s(i, "reason"), s(i, "next_step"))).collect();
        title += &format!(" · {}", parts.join("; "));
    }
    let mut notices = state.get("notices").cloned().filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
    if notices.get("ended").and_then(|e| e.get("body")).and_then(Value::as_str) == Some(body.as_str()) {
        return Ok(notices);
    }
    let event = json!({"title": title, "body": body, "completed": done, "blocked": waiting});
    notices["ended"] = event;
    state["notices"] = notices;
    let path = watchdog_todo::long_run::relative_path(repo);
    let write = |state: &Value| context.state.write_atomic(&path, dumps(state, STATE).as_bytes()).map_err(|e| Fail::Message(disk::os_error_message(&e, None)));
    write(state)?;
    // Grava antes da chamada de desktop: uma falha nao esconde o aviso, e repetir o evento nao notifica de novo.
    if let Err(error) = notify_send(&title, &body) {
        state["notices"]["ended"]["notification_error"] = json!(error);
        write(state)?;
    }
    Ok(state["notices"].clone())
}

// Questions share the TODO lock and state format with Python's progress_notices.
fn question(context: &Context, repo: &Path, group: &str, ticket: &str, question: Option<&str>) -> R<Value> {
    let _lock = watchdog_todo::snapshot::locked(repo, &context.state).map_err(|e| Fail::Message(e.0))?;
    let mut state = watchdog_todo::long_run::record(repo, &context.state).map_err(|e| Fail::Message(e.0))?
        .ok_or("Grupo ausente ou alterado; confira o grupo atual")?;
    let members = state.get("members").and_then(Value::as_array).ok_or(Fail::Declined)?;
    if members.is_empty() || state.get("base").and_then(Value::as_str) != Some(group) {
        return Err("Grupo ausente ou alterado; confira o grupo atual".into());
    }
    let members: Vec<String> = members.iter().map(|v| v.as_str().map(String::from).ok_or(Fail::Declined)).collect::<R<_>>()?;
    let snapshot = watchdog_todo::Snapshot::read(repo).map_err(|e| Fail::Message(e.0))?;
    let tasks = watchdog_todo::long_run::members(&snapshot, &members);
    let mut found = Vec::new();
    for (member, task) in members.iter().zip(&tasks) {
        let Some(task) = task else { continue };
        let label = ticket_alias(&task.title).unwrap_or(&task.title);
        if [member.as_str(), task.id.as_str(), task.title.as_str(), label, member.strip_prefix("id:").unwrap_or(member)].contains(&ticket) {
            found.push((member.clone(), label.to_string()));
        }
    }
    if found.len() != 1 { return Err(format!("Tarefa fora do grupo ou sem correspondência única: {ticket}").into()); }
    let (identity, label) = found.remove(0);
    let mut notices = state.get("notices").cloned().unwrap_or_else(|| json!({}));
    let mut questions = notices.get("questions").cloned().unwrap_or_else(|| json!({}));
    let questions_map = questions.as_object_mut().ok_or(Fail::Declined)?;
    let event = if let Some(body) = question {
        if strip(body).is_empty() { return Err("Informe a dúvida encaminhada ao Vini".into()); }
        if questions_map.get(&identity).and_then(|v| v.get("body")).and_then(Value::as_str) == Some(strip(body)) { return Ok(notices); }
        let event = json!({"title": format!("pergunta de {label} aguarda você"), "body": strip(body)});
        questions_map.insert(identity.clone(), event.clone());
        Some(event)
    } else { questions_map.remove(&identity); None };
    notices["questions"] = questions;
    state["notices"] = notices;
    let path = watchdog_todo::long_run::relative_path(repo);
    let write = |v: &Value| context.state.write_atomic(&path, dumps(v, STATE).as_bytes()).map_err(|e| Fail::Message(disk::os_error_message(&e, None)));
    write(&state)?;
    if let Some(event) = event {
        if let Err(error) = notify_send(event["title"].as_str().unwrap(), event["body"].as_str().unwrap()) {
            state["notices"]["questions"][&identity]["notification_error"] = json!(error);
            write(&state)?;
        }
    }
    Ok(state["notices"].clone())
}

fn unblock(context: &Context, repo: &Path, group: &str, ticket: &str) -> R<Value> {
    let _held = hold(context, &format!("kit:{}", py_path_str(repo)), None)?;
    let mut data = registry(repo)?;
    let executors = data.get_mut("executors").and_then(Value::as_array_mut).ok_or("'executors'")?;
    let mut matches = matching(executors, group, ticket)?;
    if matches.len() != 1 { return Err("Executor sem correspondência única no grupo".into()); }
    let record = matches.remove(0);
    record.as_object_mut().ok_or(Fail::Declined)?.remove("blocked");
    let result = record.clone();
    save(repo, &data)?;
    Ok(result)
}

fn close_issue(repo: &Path, issue: i64, copy: &str, comment: &str) -> R<Value> {
    let path = resolve(&repo.join(copy));
    if !path.starts_with(repo) || !path.is_file() { return Err("Cópia local deve existir dentro do projeto".into()); }
    let contents = read_text(&path)?;
    let after = contents.strip_prefix("---\n").ok_or("Cópia local precisa de cabeçalho YAML válido")?;
    let end = after.match_indices("\n---").find(|(i, _)| after[i+4..].is_empty() || after[i+4..].starts_with('\n'))
        .map(|(i, _)| i).ok_or("Cópia local precisa de cabeçalho YAML válido")?;
    let header = &after[..end];
    // Match Python's ^number:\s*<issue>\s*$, including whitespace over newlines.
    let valid_number = line_starts(header).into_iter().any(|i| header[i..].strip_prefix("number:").is_some_and(|s| {
        let s = s.trim_start_matches(is_space);
        s.strip_prefix(&issue.to_string()).is_some_and(|tail| tail.is_empty() || (tail.starts_with(is_space) && tail.trim_start_matches(is_space).len() < tail.len() && tail.chars().take_while(|c| *c != '\n').all(is_space)))
    }));
    if !valid_number { return Err("Número da cópia não corresponde à issue".into()); }
    if strip(comment).is_empty() { return Err("Comentário de evidências obrigatório".into()); }
    let parse = |raw: String| serde_json::from_str::<Value>(&raw).map_err(|e| Fail::Message(format!("Invalid issue response: {e}")));
    let existing = parse(watchdog_base::git::issue_view(repo, issue, false)?)?;
    if existing.get("number").and_then(Value::as_i64) != Some(issue) { return Err("Issue consultada não corresponde ao número solicitado".into()); }
    ignored_directories(repo)?;
    let folder = repo.join(".watchdog/run").join(today_local());
    disk::mkdir_private(&folder).map_err(|e| disk::os_error_message(&e, Some(&folder)))?;
    let evidence = folder.join(format!("{issue}-{}-comentario.md", &disk::uuid4_hex()[..8]));
    write_atomic_at(&evidence, comment.as_bytes()).map_err(|e| disk::os_error_message(&e, Some(&evidence)))?;
    if !key(&existing, "comments")?.as_array().ok_or("Invalid issue response")?.iter().any(|c| c.get("body").and_then(Value::as_str) == Some(comment)) {
        watchdog_base::git::issue_comment(repo, issue, &evidence)?;
    }
    if text(&existing, "state")?.to_uppercase() != "CLOSED" { watchdog_base::git::issue_close(repo, issue)?; }
    let current = parse(watchdog_base::git::issue_view(repo, issue, true)?)?;
    if current.get("number").and_then(Value::as_i64) != Some(issue) || text(&current, "state")?.to_uppercase() != "CLOSED" {
        return Err("Fechamento não confirmado; confira issue antes de repetir".into());
    }
    let labels = key(&current, "labels")?.as_array().ok_or("Invalid issue response")?.iter().map(|v| key(v, "name").cloned().map_err(Fail::Message)).collect::<R<Vec<_>>>()?;
    let fields = [("number", issue.to_string()), ("title", watchdog_base::pyjson::quote(text(&current, "title")?, false)),
        ("state", "closed".into()), ("labels", dumps(&json!(labels), watchdog_base::pyjson::COMPACT)),
        ("url", text(&current, "url")?.into()), ("updated", today_local())];
    let mut lines: Vec<String> = header.split('\n').map(String::from).collect();
    for (name, value) in fields {
        let prefix = format!("{name}:");
        let mut found = false;
        for line in &mut lines { if line.starts_with(&prefix) { *line = format!("{name}: {value}"); found = true; } }
        if !found { lines.push(format!("{name}: {value}")); }
    }
    let mut result = format!("---\n{}\n---\n\n{}\n", lines.join("\n"), text(&current, "body")?);
    let comments = key(&current, "comments")?.as_array().ok_or("Invalid issue response")?;
    if !comments.is_empty() { result += "\n## Comentários\n"; }
    for entry in comments {
        result += &format!("\n### {} · {}\n\n{}\n", text(entry, "createdAt")?, text(key(entry, "author")?, "login")?, text(entry, "body")?);
    }
    write_atomic_at(&path, result.as_bytes()).map_err(|e| disk::os_error_message(&e, Some(&path)))?;
    Ok(json!({"issue": issue, "state": "closed", "copy": py_path_str(&path), "comment": py_path_str(&evidence)}))
}

// -- porta -----------------------------------------------------------------------------------------------

fn print(value: &Value) -> Answer {
    Answer::done(0, format!("{}\n", dumps(value, PRETTY_UTF8)), "")
}

pub fn run(context: &Context, kit: &Kit) -> Answer {
    let absolute = |repo: &str| resolve(&context.cwd.join(repo));
    let result = match kit {
        Kit::Fechar { repo, issue, copia, comentario } => close_issue(&absolute(repo), *issue, copia, comentario),
        Kit::Perguntar { repo, grupo, ticket, duvida } => question(context, &absolute(repo), grupo, ticket, duvida.as_deref()),
        Kit::Desbloquear { repo, grupo, ticket } => unblock(context, &absolute(repo), grupo, ticket),
        Kit::Abrir(a) => open(context, &absolute(&a.repo), a),
        Kit::Listar { repo, grupo } => list(context, &absolute(repo), grupo.as_deref()),
        Kit::Checar { repo, grupo, ticket, etapa, resumo } => check(context, &absolute(repo), grupo, ticket, *etapa, resumo),
        Kit::Encerrar { repo, grupo, concluida, bloqueada } => finish(context, &absolute(repo), grupo, concluida, bloqueada),
    };
    match result {
        Ok(value) => print(&value),
        Err(Fail::Declined) => Answer::NotMine,
        Err(Fail::Message(message)) => Answer::done(1, "", format!("Watchdog kit: {message}\n")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_section_follows_the_python_regex() {
        // `^## Dispatch\s*\n(.*?)(?=^## |\Z)`: o corpo vai ate o proximo `## ` no inicio de linha.
        let text = "## A\nx\n## Dispatch  \n\nBranch: b\nm\n## Outra\ny\n";
        assert_eq!(dispatch_section(text), Some("Branch: b\nm\n"));
        assert_eq!(dispatch_section("## Dispatch\n"), Some(""));
        assert_eq!(dispatch_section("## Dispatch extra\nx\n"), None);
        assert_eq!(dispatch_section("sem secao\n"), None);
    }

    #[test]
    fn labelled_values_take_the_first_line_after_the_label() {
        let section = "Modelo dos executores: `m`\nEsforço dos executores:\n   médio\nVazio:   \n";
        assert_eq!(labelled(section, "Modelo dos executores"), Some("`m`"));
        assert_eq!(labelled(section, "Esforço dos executores"), Some("médio"));
        assert_eq!(labelled(section, "Vazio"), None);
        assert_eq!(labelled(section, "Ausente"), None);
    }

    #[test]
    fn ticket_alias_skips_a_date_and_needs_a_word_boundary() {
        assert_eq!(ticket_alias("T12 Titulo"), Some("T12"));
        assert_eq!(ticket_alias("2026-11-30 T7 feito"), Some("T7"));
        assert_eq!(ticket_alias("T12x"), None);
        assert_eq!(ticket_alias("Tarefa"), None);
    }

    #[test]
    fn shell_words_are_quoted_like_shlex() {
        assert_eq!(quote("integration"), "integration");
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), "'it'\"'\"'s'");
        assert_eq!(quote(""), "''");
    }
}
