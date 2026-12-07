//! Progress rendering and input. All project, executor, identity and delivery rules live below UI.
use ratatui::{
    crossterm::{
        event::{
            self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
            MouseEventKind,
        },
        execute,
    },
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
use watchdog_base::{
    disk::{self, read_regular, MAX_READ},
    herdr::Herdr,
    process::Process,
    route::Answer,
};
use watchdog_despacho::{progress as agents, registry::panel_records};
use watchdog_identidade::{
    engine::Engine,
    progress::{Progress, View},
    Context,
};
use watchdog_todo::{
    dispatch_preview, long_run,
    snapshot::Task,
};

#[derive(Clone, Default)]
struct Row {
    text: String,
    state: String,
    kind: String,
    pane: String,
    terminal: String,
    ticket: String,
    group: String,
    prompt: String,
    closable: bool,
}
fn row(text: impl Into<String>, state: &str) -> Row {
    Row {
        text: text.into(),
        state: state.into(),
        ..Row::default()
    }
}
fn rule(level: usize, width: usize) -> Row {
    row(
        if level == 1 {
            "━"
        } else if level == 3 {
            "╌"
        } else {
            "─"
        }
        .repeat(width.saturating_sub(2)),
        "rule",
    )
}
fn label(state: &str) -> &'static str {
    match state {
        "blocked" => "Bloqueado",
        "working" => "Trabalhando",
        "done" => "Feito",
        _ => "Ocioso",
    }
}
fn bar(done: usize, total: usize, width: usize) -> String {
    let size = width.saturating_sub(9).clamp(1, 28);
    let filled = if total > 0 { size * done / total } else { 0 };
    format!("[{}{}]", "█".repeat(filled), "░".repeat(size - filled))
}
fn abbr(n: f64) -> String {
    for (size, unit) in [(1000000.0, "M"), (1000.0, "k")] {
        if n >= size {
            let v = n / size;
            let t = if v < 100.0 {
                format!("{v:.1}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_string()
            } else {
                format!("{:.0}", v.round_ties_even())
            };
            return format!("{}{unit}", t.replace('.', ","));
        }
    }
    format!("{n:.0}")
}
fn context(v: &View) -> String {
    match (v.context, v.window) {
        (Some(n), Some(w)) if w > 0.0 => {
            let share = n / w;
            let filled = (10.0 * share.clamp(0.0, 1.0)).round_ties_even() as usize;
            let percent = 100.0 * share;
            let p = if percent > 0.0 && percent < 1.0 {
                "<1".into()
            } else {
                format!("{:.0}", percent.round_ties_even())
            };
            format!(
                "{}/{} {}{} {p}%",
                abbr(n),
                abbr(w),
                "▰".repeat(filled),
                "▱".repeat(10 - filled)
            )
        }
        _ => "Contexto · sem dados".into(),
    }
}
fn ticket(title: &str) -> &str {
    let n = title
        .strip_prefix('T')
        .map_or(0, |r| r.chars().take_while(char::is_ascii_digit).count());
    if n > 0 {
        &title[..n + 1]
    } else {
        title
    }
}

#[derive(Clone)]
struct Screen {
    rows: Vec<Row>,
    leader: Option<String>,
}
struct Monitor {
    process: Process,
    repo: PathBuf,
    file: Option<PathBuf>,
    activity: HashMap<String, Progress>,
    todo_reader: watchdog_todo::snapshot::SnapshotReader,
    toggles: HashMap<String, bool>,
    collapsed: HashMap<String, bool>,
}
impl Monitor {
    fn poll(&mut self, width: usize) -> Screen {
        let state = self.process.state_root();
        let mut rows = vec![];
        let group = long_run::record(&self.repo, &state)
            .ok()
            .flatten()
            .unwrap_or(Value::Null);
        let members: Vec<String> = group["members"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let snapshot = self.todo_reader.read(&self.repo).cloned();
        let mut tasks: Vec<&Task> = vec![];
        if let Ok(snap) = &snapshot {
            let total = snap.tasks.len();
            let done = snap.tasks.iter().filter(|t| t.done).count();
            if !members.is_empty() {
                let matched = long_run::members(snap, &members);
                let d = matched.iter().flatten().filter(|t| t.done).count();
                let n = members.len();
                rows.extend([
                    row("Long run", "ready"),
                    row(
                        format!(
                            "{d} de {n} concluídas · {:.0}% · {} {}",
                            100.0 * d as f64 / n as f64,
                            if n - d == 1 { "falta" } else { "faltam" },
                            n - d
                        ),
                        "done",
                    ),
                    row(bar(d, n, width), "done"),
                ]);
                let missing = matched.iter().filter(|t| t.is_none()).count();
                if missing > 0 {
                    rows.push(row(
                        format!("{missing} sem correspondência única no TODO.md"),
                        "blocked",
                    ));
                }
                rows.push(row("", ""));
                tasks = matched.into_iter().flatten().collect();
            }
            rows.push(row(
                if total == 0 {
                    "Projeto · nenhuma tarefa".into()
                } else {
                    format!(
                        "Projeto · {done} de {total} {}",
                        if total == 1 {
                            "concluída"
                        } else {
                            "concluídas"
                        }
                    )
                },
                "ready",
            ));
            rows.push(row(
                format!(
                    "{}{}",
                    bar(done, total, width),
                    if total > 0 {
                        format!(" {:.0}%", 100.0 * done as f64 / total as f64)
                    } else {
                        String::new()
                    }
                ),
                "done",
            ));
            rows.push(row("", ""));
            if members.is_empty() {
                rows.extend([
                    row(
                        "Long run · selecione tarefas em Tasks e use Despachar (p).",
                        "",
                    ),
                    row("", ""),
                ]);
            }
            if snap.format_version == 1 {
                if let Err(error) = watchdog_todo::history::observe(snap, &state) {
                    rows.push(row(format!("PROJECT · {error}"), "blocked"));
                }
            }
        } else if let Err(e) = &snapshot {
            rows.push(row(format!("PROJECT · {e}"), "blocked"));
        }
        let panes = watchdog_despacho::project_deliveries::project_panes(&self.process, &self.repo, self.file.as_deref());
        let deliveries = watchdog_entrega::held::panel_deliveries(&watchdog_entrega::Entrega::from_process(&self.process), &panes);
        let held = watchdog_entrega::held::panel_lines(&deliveries);
        if !held.is_empty() {
            rows.extend(held.into_iter().map(|t| row(t, "blocked")));
            rows.push(row("", ""));
        }
        rows.extend([rule(1, width), row("AGENTES", "ready")]);
        if let Some(questions) = group["notices"]["questions"].as_object() {
            for q in questions.values() {
                rows.push(row(agents::text(q, "title"), "blocked"));
                rows.extend(agents::text(q, "body").lines().map(|t| row(t, "ready")));
            }
        }
        let (records, errors) = panel_records(&self.repo, &self.process.pane_locks(), &self.process.herdr_bin());
        rows.extend(errors.into_iter().map(|e| row(e, "unavailable")));
        let api = Herdr::new(self.process.herdr_bin(), None);
        let ctx = Context {
            home: self.process.env.home(),
        };
        let motor = Engine::new(&api, &ctx);
        let candidates = motor.candidates().map(|c| c.0).unwrap_or_default();
        let stored = self
            .file
            .as_ref()
            .and_then(|f| read_regular(f, MAX_READ).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let mut problem = String::new();
        let leader = stored.as_ref().and_then(|v| {
            if v["repo"].as_str().map(|p| disk::resolve(Path::new(p))) != Some(self.repo.clone()) {
                problem = "Binding belongs to another project".into();
                return None;
            }
            let pane = v["binding"]["pane"].as_str()?;
            match watchdog_identidade::progress::current(&motor, pane, &candidates) {
                Ok(b) => Some(b),
                Err(e) => {
                    problem = e;
                    None
                }
            }
        });
        let mut live = HashMap::new();
        let mut workspaces: Vec<String> = records
            .iter()
            .filter_map(|r| r["workspace"].as_str().map(String::from))
            .collect();
        if let Some(b) = &leader {
            workspaces.push(b.workspace.clone());
        }
        workspaces.sort();
        workspaces.dedup();
        for workspace in workspaces {
            if let Ok(reply) = api.pane_list(&workspace) {
                if let Some(panes) = reply["panes"].as_array() {
                    for p in panes {
                        live.insert(agents::text(p, "pane_id").to_string(), p.clone());
                    }
                }
            }
        }
        let mut blocked = vec![];
        let mut groups: Vec<(String, String, Vec<(Row, Option<Row>)>)> = vec![];
        for record in &records {
            let pane = agents::text(record, "pane");
            let t = agents::text(record, "ticket");
            let matched: Vec<_> = tasks
                .iter()
                .filter(|task| ticket(&dispatch_preview::title(task)) == t)
                .copied()
                .collect();
            let task = if matched.len() == 1 {
                Some(matched[0])
            } else {
                None
            };
            let Some(status) = agents::state(record, live.get(pane), task) else {
                continue;
            };
            let mut view = View::default();
            if leader.is_some() {
                if let Ok(b) = watchdog_identidade::progress::current(&motor, pane, &candidates) {
                    if !b.history.is_empty() {
                        view = self.activity.entry(pane.into()).or_default().poll(&b);
                    }
                }
            }
            let mut item = row(
                format!(
                    "{t} · {} · {} · {}",
                    if pane.is_empty() { "—" } else { pane },
                    label(status),
                    context(&view)
                ),
                status,
            );
            item.kind = "agent".into();
            item.pane = pane.into();
            item.terminal = agents::text(record, "terminal").into();
            item.ticket = t.into();
            item.closable = ["idle", "done"].contains(&status);
            if status == "blocked" {
                let raw_reason = [
                    agents::text(&record["blocked"], "reason"),
                    agents::text(record, "error"),
                    if record["state"] == "failed" {
                        let op = agents::text(record, "operation");
                        if op.is_empty() {
                            "abertura falhou"
                        } else {
                            op
                        }
                    } else {
                        "bloqueado no Herdr"
                    },
                ]
                .into_iter()
                .find(|v| !v.is_empty())
                .unwrap();
                let reason = agents::error_text(raw_reason);
                if !agents::pane_is_live(record, live.get(pane)) {
                    item.text = format!(
                        "{t} · {} · Bloqueado · {reason}",
                        if pane.is_empty() { "—" } else { pane }
                    );
                } else {
                    item.text += &format!(" · {reason}");
                }
                if agents::pane_is_live(record, live.get(pane)) {
                    item.prompt = agents::prompt(
                        self.process.root.as_deref().unwrap_or(Path::new(".")),
                        &self.repo,
                        record,
                        &reason,
                    );
                } else {
                    item.pane.clear();
                    item.terminal.clear();
                }
                blocked.push(item);
                continue;
            }
            let mine = leader.as_ref().is_none_or(|b| {
                record["leader"] == b.pane
                    || (group.get("base").is_some_and(|v| !v.is_null())
                        && record["group"] == group["base"])
            });
            let key = if !mine {
                "outros"
            } else {
                let tab = agents::text(record, "tab");
                if tab.is_empty() {
                    "—"
                } else {
                    tab
                }
            }
            .to_string();
            let detail = if status == "working" {
                let mut parts = vec![];
                let activity = if !view.current.is_empty() {
                    view.current
                } else {
                    task.map(|t| t.title.clone())
                        .unwrap_or_else(|| agents::text(record, "operation").into())
                };
                if !activity.is_empty() {
                    parts.push(activity);
                }
                let checks = record["checks"].as_array();
                let n = checks.map_or(0, Vec::len);
                if n > 0 && !task.is_some_and(|t| t.done) {
                    parts.push(format!(
                        "checagem inicial {n}/3 · {}",
                        agents::text(&checks.unwrap()[n - 1], "summary")
                    ));
                }
                if n < 3 && record["state"] == "ready" && !task.is_some_and(|t| t.done) {
                    parts.push(format!(
                        "próxima checagem prevista {}/3 aos {} min",
                        n + 1,
                        n + 2
                    ));
                }
                if parts.is_empty() {
                    None
                } else {
                    Some(row(format!("  {}", parts.join(" · ")), ""))
                }
            } else {
                None
            };
            let index = groups.iter().position(|g| g.0 == key).unwrap_or_else(|| {
                groups.push((key.clone(), agents::text(record, "leva").into(), vec![]));
                groups.len() - 1
            });
            groups[index].2.push((item, detail));
        }
        if let Ok(snap) = &snapshot {
            let ids = tasks
                .iter()
                .filter(|t| !t.done)
                .map(|t| t.id.clone())
                .collect::<Vec<_>>();
            for entry in dispatch_preview::classify(snap, &ids).unwrap_or_default() {
                if records
                    .iter()
                    .any(|r| agents::text(r, "ticket") == ticket(&entry.title))
                {
                    continue;
                }
                let (text, prompt) = agents::queue_prompt(&self.repo, &entry);
                let mut item = row(text, "queued");
                item.kind = "queue".into();
                item.ticket = entry.title;
                item.prompt = prompt;
                blocked.push(item);
            }
        }
        if !blocked.is_empty() {
            rows.push(row("BLOQUEADOS", "blocked"));
            rows.extend(blocked);
            rows.push(rule(2, width));
        }
        let leader_pane = leader.as_ref().map(|b| b.pane.clone());
        let mut session_rows = vec![];
        if let Some(b) = leader {
            let status = live
                .get(&b.pane)
                .map(|p| agents::text(p, "agent_status"))
                .unwrap_or("idle");
            let view = self.activity.entry(b.pane.clone()).or_default().poll(&b);
            let mut item = row(
                format!(
                    "Líder · {} · {} · {}",
                    b.pane,
                    label(status),
                    context(&view)
                ),
                status,
            );
            item.kind = "agent".into();
            item.pane = b.pane;
            rows.push(item);
            if status == "working" && !view.current.is_empty() {
                rows.push(row(format!("  {}", view.current), ""));
            }
            if !view.steps.is_empty() {
                let d = view.steps.iter().filter(|(_, s)| s == "completed").count();
                let n = view.steps.len();
                let state = if d == n {
                    "Done"
                } else if view.steps.iter().any(|(_, s)| s == "in_progress") {
                    "Working"
                } else {
                    "Ready"
                };
                session_rows.push(row(format!("SESSION · {state}"), "ready"));
                let size = width.saturating_sub(20).clamp(4, 28);
                let filled = size * d / n;
                session_rows.push(row(
                    format!(
                        "[{}{}] {d}/{n} complete",
                        "#".repeat(filled),
                        "-".repeat(size - filled)
                    ),
                    "ready",
                ));
                if !view.current.is_empty() {
                    session_rows.push(row(format!("Current: {}", view.current), "ready"));
                }
                session_rows.push(row("", ""));
            }
        } else {
            self.activity.clear();
            rows.push(row(
                format!(
                    "● Líder · — · {}",
                    if problem.is_empty() {
                        "identidade indisponível"
                    } else {
                        &problem
                    }
                ),
                "unavailable",
            ));
        }
        groups.sort_by_key(|g| g.0 == "outros");
        for (i, (key, leva, items)) in groups.into_iter().enumerate() {
            rows.push(rule(if i == 0 { 2 } else { 3 }, width));
            let working = items.iter().any(|(r, _)| r.state == "working");
            let collapsed = self
                .toggles
                .get(&key)
                .copied()
                .unwrap_or(key == "outros" || !working);
            self.collapsed.insert(key.clone(), collapsed);
            let mut text = if key == "outros" {
                format!(
                    "Outros · {} {}",
                    items.len(),
                    if items.len() == 1 {
                        "executor"
                    } else {
                        "executores"
                    }
                )
            } else {
                format!(
                    "{}{}",
                    agents::short_tab(&key),
                    if leva.is_empty() {
                        String::new()
                    } else {
                        format!(" · {leva}")
                    }
                )
            };
            if collapsed && key != "outros" {
                let mut counts = vec![];
                for (state, one, many) in [
                    ("working", "trabalhando", "trabalhando"),
                    ("idle", "ocioso", "ociosos"),
                    ("done", "feito", "feitos"),
                ] {
                    let n = items.iter().filter(|(r, _)| r.state == state).count();
                    if n > 0 {
                        counts.push(format!("{n} {}", if n == 1 { one } else { many }));
                    }
                }
                text += &format!(" · {}", counts.join(" · "));
            }
            let mut header = row(
                format!("{} {text}", if collapsed { "▶" } else { "▼" }),
                if working { "working" } else { "idle" },
            );
            header.kind = "header".into();
            header.group = key;
            rows.push(header);
            if !collapsed {
                for (item, detail) in items {
                    rows.push(item);
                    if let Some(d) = detail {
                        rows.push(d);
                    }
                }
            }
        }
        if let Some(ended) = group["notices"].get("ended") {
            let collapsed = self.toggles.get("meta").copied().unwrap_or(true);
            self.collapsed.insert("meta".into(), collapsed);
            rows.push(rule(2, width));
            let mut header = row(
                format!(
                    "{} {}",
                    if collapsed { "▶" } else { "▼" },
                    agents::text(ended, "title")
                ),
                "done",
            );
            header.kind = "header".into();
            header.group = "meta".into();
            rows.push(header);
            if !collapsed {
                rows.extend(
                    agents::text(ended, "body")
                        .lines()
                        .map(|t| row(format!("  {t}"), "")),
                );
            }
        }
        rows.push(row("", ""));
        rows.extend(session_rows);
        Screen {
            rows,
            leader: leader_pane,
        }
    }
}

const FOOTER:&str="j/k · clique seleciona · [ir] [fechar] [unblock] · Enter: grupo/execução · x: fechar run · z: zerar grupo · q: sair";
fn style(state: &str) -> Style {
    let color = match state {
        "blocked" => Color::Red,
        "queued" => Color::Yellow,
        "working" => Color::Green,
        "ready" | "rule" => Color::LightBlue,
        "done" => Color::LightGreen,
        "unavailable" | "idle" => Color::Gray,
        _ => Color::Reset,
    };
    Style::default().fg(color)
}
fn buttons(item: &Row, selected: bool) -> Vec<&'static str> {
    let mut b = vec![];
    if item.kind == "agent" && !item.pane.is_empty() {
        b.push("ir");
    }
    if !item.prompt.is_empty() {
        b.push("unblock");
    }
    if selected && item.closable {
        b.push("fechar");
    }
    b
}

pub fn run(argv: &[String], process: &Process) -> Answer {
    if process.env.get("WATCHDOG_FULL_CONTROLS") == Some("1")
        || argv.get(1).map(String::as_str) != Some("progress")
    {
        return Answer::NotMine;
    }
    let mut repo = process
        .env
        .get("WATCHDOG_REPO")
        .map(PathBuf::from)
        .unwrap_or(process.env.cwd.clone());
    let mut file = process.env.get("WATCHDOG_BINDING_FILE").map(PathBuf::from);
    let mut i = 2;
    while i < argv.len() {
        let arg = &argv[i];
        let (name, inline) = arg
            .split_once('=')
            .map(|(a, b)| (a, Some(b.to_string())))
            .unwrap_or((arg, None));
        if ![
            "--repo",
            "--binding-file",
            "--yazi-client-id",
            "--pane",
            "--session",
            "--layout",
        ]
        .contains(&name)
        {
            return Answer::NotMine;
        }
        let value = if let Some(v) = inline {
            v
        } else {
            i += 1;
            let Some(v) = argv.get(i) else {
                return Answer::NotMine;
            };
            v.clone()
        };
        match name {
            "--repo" => repo = PathBuf::from(value),
            "--binding-file" => file = Some(PathBuf::from(value)),
            _ => {}
        }
        i += 1;
    }
    let repo = disk::resolve(&repo);
    if !process.env.tty {
        return Answer::NotMine;
    }
    let loaded = process.root.as_deref().and_then(watchdog_base::revision::LoadedRevision::capture);
    let presence = match watchdog_base::panel_presence::ProgressPresence::new(process, &repo, file.as_deref(), loaded.as_ref()) {
        Ok(presence) => presence,
        Err(error) => return Answer::Done { code: 1, stdout: vec![], stderr: format!("Progress: {error}\n").into_bytes() },
    };
    let (request_tx, request_rx) = mpsc::channel::<(usize, Option<String>)>();
    let (result_tx, result_rx) = mpsc::channel();
    let mut monitor = Monitor {
        process: process.clone(),
        repo: repo.clone(),
        file,
        activity: HashMap::new(),
        todo_reader: Default::default(),
        toggles: HashMap::new(),
        collapsed: HashMap::new(),
    };
    std::thread::spawn(move || {
        let mut width = 80;
        loop {
            match request_rx.recv_timeout(Duration::from_secs(3)) {
                Ok((w, toggle)) => {
                    width = w;
                    if let Some(key) = toggle {
                        let current = monitor.collapsed.get(&key).copied().unwrap_or(false);
                        monitor.toggles.insert(key, !current);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
            if result_tx.send(monitor.poll(width)).is_err() {
                break;
            }
        }
    });
    let mut terminal = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    let (mut screen, mut selected, mut offset, mut notice, mut sent, mut closing) = (
        Screen {
            rows: vec![],
            leader: None,
        },
        0usize,
        0usize,
        String::new(),
        HashSet::new(),
        None::<Row>,
    );
    let api = Herdr::new(process.herdr_bin(), None);
    let (action_tx, action_rx) = mpsc::channel::<(String, Option<(String, String)>)>();
    let mut busy = false;
    let mut width = 0;
    let mut last_request = Instant::now();
    while !presence.should_exit() {
        while let Ok(next) = result_rx.try_recv() {
            screen = next;
        }
        if let Ok((result, failed)) = action_rx.try_recv() {
            if let Some(key) = failed {
                sent.remove(&key);
            }
            notice = result;
            busy = false;
            let _ = request_tx.send((width, None));
        }
        let area = terminal.size().unwrap_or_default();
        let w = area.width as usize;
        let h = area.height as usize;
        if w != width {
            width = w;
            let _ = request_tx.send((width, None));
            last_request = Instant::now();
        } else if last_request.elapsed() > Duration::from_secs(3) {
            let _ = request_tx.send((width, None));
            last_request = Instant::now();
        }
        selected = selected.min(screen.rows.len().saturating_sub(1));
        let page = h.saturating_sub(5).max(1);
        offset = offset
            .min(selected)
            .min(screen.rows.len().saturating_sub(page));
        if selected >= offset + page {
            offset = selected - page + 1;
        }
        let mut hits = vec![];
        if terminal
            .draw(|frame| {
                let area = frame.area();
                frame.render_widget(
                    Paragraph::new("WATCHDOG / PROGRESS")
                        .style(Style::default().add_modifier(Modifier::BOLD)),
                    Rect::new(0, 0, area.width, 1),
                );
                if h > 1 {
                    frame.render_widget(
                        Paragraph::new(repo.file_name().unwrap_or_default().to_string_lossy()),
                        Rect::new(0, 1, area.width, 1),
                    );
                }
                for (slot, (index, item)) in screen
                    .rows
                    .iter()
                    .enumerate()
                    .skip(offset)
                    .take(page)
                    .enumerate()
                {
                    let y = slot as u16 + 3;
                    if y >= area.height.saturating_sub(2) {
                        break;
                    }
                    let selected = index == selected;
                    let mut st = style(&item.state);
                    if selected && !item.kind.is_empty() {
                        st = st.add_modifier(Modifier::REVERSED);
                    }
                    let names = buttons(item, selected);
                    let labels = names
                        .iter()
                        .map(|s| format!("[{s}]"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let room = w.saturating_sub(
                        2 + if labels.is_empty() {
                            0
                        } else {
                            labels.chars().count() + 1
                        },
                    );
                    let prefix = if ["agent", "queue"].contains(&item.kind.as_str()) {
                        "● "
                    } else {
                        ""
                    };
                    let content: String =
                        format!("{prefix}{}", crate::picker::printable(&item.text))
                            .chars()
                            .take(room)
                            .collect();
                    frame.render_widget(
                        Paragraph::new(Line::from(content)).style(st),
                        Rect::new(0, y, area.width, 1),
                    );
                    let mut x = w.saturating_sub(2 + labels.len());
                    for name in names {
                        let label = format!("[{name}]");
                        frame.render_widget(
                            Paragraph::new(label.clone()).style(st.add_modifier(Modifier::BOLD)),
                            Rect::new(x as u16, y, label.len() as u16, 1),
                        );
                        hits.push((y, x, x + label.len(), index, name));
                        x += label.len() + 1;
                    }
                }
                if h > 0 {
                    frame.render_widget(
                        Paragraph::new(if notice.is_empty() { FOOTER } else { &notice })
                            .style(Style::default().add_modifier(Modifier::DIM)),
                        Rect::new(0, area.height - 1, area.width, 1),
                    );
                }
            })
            .is_err()
        {
            break;
        }
        if !event::poll(Duration::from_millis(100)).unwrap_or(false) {
            continue;
        }
        let Ok(ev) = event::read() else { break };
        let mut action = None;
        let key = match ev {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) { break; }
                k.code
            },
            Event::Mouse(m) => {
                match m.kind {
                    MouseEventKind::ScrollUp => {
                        selected = selected.saturating_sub(3);
                    }
                    MouseEventKind::ScrollDown => {
                        selected += 3;
                    }
                    MouseEventKind::Up(event::MouseButton::Left) => {
                        if m.row >= 3 && (m.row as usize) < h.saturating_sub(2) {
                            selected = offset + m.row as usize - 3;
                            action = hits
                                .iter()
                                .find(|(y, a, b, _, _)| {
                                    *y == m.row
                                        && m.column as usize >= *a
                                        && (m.column as usize) < *b
                                })
                                .map(|v| v.4);
                            if action.is_none()
                                && screen
                                    .rows
                                    .get(selected)
                                    .is_some_and(|r| r.kind == "header")
                            {
                                action = Some("toggle");
                            }
                        }
                    }
                    _ => {}
                }
                KeyCode::Null
            }
            _ => KeyCode::Null,
        };
        if let Some(target) = closing.take() {
            if matches!(key, KeyCode::Char('y' | 'Y')) {
                notice = agents::close(&api, &target.pane, &target.terminal, &target.ticket)
                    .unwrap_or_else(|e| e);
            } else if key != KeyCode::Null {
                notice = "Fechamento cancelado".into();
            } else {
                closing = Some(target);
            }
            continue;
        }
        if matches!(key, KeyCode::Esc | KeyCode::Char('q')) {
            break;
        }
        match key {
            KeyCode::Char('j') | KeyCode::Down => selected += 1,
            KeyCode::Char('k') | KeyCode::Up => selected = selected.saturating_sub(1),
            KeyCode::PageDown => selected += page,
            KeyCode::PageUp => selected = selected.saturating_sub(page),
            KeyCode::Char('z') => {
                notice = long_run::reset(&repo, &process.state_root())
                    .map(|_| "Grupo zerado".into())
                    .unwrap_or_else(|e| e.to_string());
                let _ = request_tx.send((width, None));
            }
            _ => {}
        }
        let Some(item) = screen.rows.get(selected).cloned() else {
            continue;
        };
        if action.is_none() {
            action = match key {
                KeyCode::Char('i') => Some("ir"),
                KeyCode::Char('u') => Some("unblock"),
                KeyCode::Enter if item.kind == "header" => Some("toggle"),
                _ => None,
            };
        }
        match action {
            Some("toggle") => {
                let _ = request_tx.send((width, Some(item.group)));
            }
            Some("ir") if !item.pane.is_empty() => {
                notice = api
                    .agent_focus(&item.pane)
                    .map(|_| format!("Indo para {}", item.pane))
                    .unwrap_or_else(|e| e.to_string());
            }
            Some("fechar") if item.closable => {
                notice = format!(
                    "Fechar {} ({})? Y confirma · outra tecla cancela",
                    item.ticket, item.pane
                );
                closing = Some(item);
            }
            Some("unblock") if !item.prompt.is_empty() => {
                let key = (item.ticket.clone(), item.prompt.clone());
                if sent.contains(&key) {
                    notice = format!("Unblock de {} já enviado ao líder", item.ticket);
                } else if busy {
                    notice = "Entrega em andamento".into();
                } else if let Some(pane) = screen.leader.clone() {
                    busy = true;
                    sent.insert(key.clone());
                    notice = "Enviando Unblock ao líder".into();
                    let tx = action_tx.clone();
                    let entrega = watchdog_entrega::Entrega::from_process(process);
                    std::thread::spawn(move || {
                        let outcome = watchdog_entrega::send(
                            &entrega,
                            &pane,
                            &item.prompt,
                            None,
                            &watchdog_entrega::SendOptions::default(),
                        );
                        let failed = matches!(outcome, Err(watchdog_entrega::SendError::Failed(_)))
                            .then_some(key);
                        let text = match outcome {
                            Ok(_) => format!("Unblock de {} enviado ao líder", item.ticket),
                            Err(watchdog_entrega::SendError::Pending(_)) => {
                                format!("Unblock de {} na fila de entrega do líder", item.ticket)
                            }
                            Err(watchdog_entrega::SendError::Failed(e)) => e,
                        };
                        let _ = tx.send((text, failed));
                    });
                } else {
                    notice = "Líder indisponível; religue o painel".into();
                }
            }
            _ => {}
        }
    }
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    Answer::Exit(0)
}
