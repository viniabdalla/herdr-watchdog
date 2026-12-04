//! Artifacts rendering and input. Curador supplies evidence and handles Files activation.
use ratatui::{
    crossterm::{
        event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseEventKind},
        execute,
    },
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use serde_json::Value;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use watchdog_base::{disk, process::Process, route::Answer};

pub fn run(args: &[String], process: &Process) -> Answer {
    if !process.env.tty || process.env.get("WATCHDOG_FULL_CONTROLS") == Some("1") {
        return Answer::NotMine;
    }
    let mut repo = process.env.get("WATCHDOG_REPO").map(PathBuf::from).unwrap_or_else(|| process.env.cwd.clone());
    let mut file = process.env.get("WATCHDOG_BINDING_FILE").map(PathBuf::from);
    let mut client = None;
    let mut i = 2;
    while i < args.len() {
        let Some(value) = args.get(i + 1) else {
            return Answer::NotMine;
        };
        match args[i].as_str() {
            "--repo" => repo = PathBuf::from(value),
            "--binding-file" => file = Some(PathBuf::from(value)),
            "--yazi-client-id" => client = Some(value.clone()),
            "--pane" | "--session" => {}
            _ => return Answer::NotMine,
        }
        i += 2;
    }
    let repo = disk::resolve(&watchdog_identidade::pathx::expanduser(&repo, &process.env.home()));
    let loaded = process.root.as_deref().and_then(watchdog_base::revision::LoadedRevision::capture);
    watchdog_base::panel_presence::register_role(process, &repo, file.as_deref(), loaded.as_ref(), "artifacts");
    let mut terminal = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    let result = (|| -> Result<(), String> {
        let (mut selected, mut offset) = (0usize, 0usize);
        let mut rows: Vec<(String, Option<String>)> = vec![];
        let mut refreshed = Instant::now() - Duration::from_secs(2);
        let mut message = String::new();
        let mut previous_width = 0;
        loop {
            let size = terminal.size().map_err(|e| e.to_string())?;
            if refreshed.elapsed() >= Duration::from_secs(1) || size.width != previous_width {
                let source = contents(process, &repo, file.as_deref()).unwrap_or_else(|e| vec![(format!("Cannot read source: {e}"), None)]);
                rows = wrap_rows(source, size.width.saturating_sub(3).max(4) as usize);
                previous_width = size.width;
                refreshed = Instant::now();
            }
            selected = selected.min(rows.len().saturating_sub(1));
            let page = size.height.saturating_sub(5).max(1) as usize;
            offset = offset.min(selected);
            if selected >= offset + page {
                offset = selected - page + 1;
            }
            terminal
                .draw(|frame| {
                    let area = frame.area();
                    let mut lines = vec![
                        Line::from("WATCHDOG MVP / ARTIFACTS"),
                        Line::from(format!("{} · disposable preview", repo.file_name().unwrap_or_default().to_string_lossy())),
                        Line::from(""),
                    ];
                    for (index, (text, _)) in rows.iter().enumerate().skip(offset).take(page) {
                        lines.push(Line::styled(
                            crate::picker::printable(text),
                            if index == selected {
                                Style::default().add_modifier(Modifier::REVERSED)
                            } else {
                                Style::default()
                            },
                        ));
                    }
                    frame.render_widget(Paragraph::new(lines), area);
                    let footer = if message.is_empty() {
                        "j/k scroll · q exit · Enter/click: reveal in Files"
                    } else {
                        &message
                    };
                    frame.render_widget(
                        Paragraph::new(crate::picker::printable(footer)),
                        ratatui::layout::Rect::new(0, area.height.saturating_sub(1), area.width, 1),
                    );
                })
                .map_err(|e| e.to_string())?;
            if !event::poll(Duration::from_millis(100)).map_err(|e| e.to_string())? {
                continue;
            }
            let input = event::read().map_err(|e| e.to_string())?;
            let mut activate = false;
            match input {
                Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('j') | KeyCode::Down => selected += 1,
                    KeyCode::Char('k') | KeyCode::Up => selected = selected.saturating_sub(1),
                    KeyCode::PageDown | KeyCode::Char(' ') => selected += page,
                    KeyCode::PageUp => selected = selected.saturating_sub(page),
                    KeyCode::Home => selected = 0,
                    KeyCode::End => selected = rows.len().saturating_sub(1),
                    KeyCode::Enter => activate = true,
                    _ => {}
                },
                Event::Mouse(mouse)
                    if matches!(mouse.kind, MouseEventKind::Up(event::MouseButton::Left)) && mouse.row >= 3 && (mouse.row as usize) < page + 3 =>
                {
                    selected = (offset + mouse.row as usize - 3).min(rows.len().saturating_sub(1));
                    activate = true;
                }
                _ => {}
            }
            if activate {
                if let Some((_, Some(name))) = rows.get(selected) {
                    message = watchdog_curador::panel::reveal(process, &repo, file.as_deref(), client.as_deref(), name)
                        .map(|_| "Revealed in Files".into())
                        .unwrap_or_else(|e| e);
                }
            }
        }
    })();
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    match result {
        Ok(()) => Answer::Exit(0),
        Err(e) => Answer::Done {
            code: 1,
            stdout: vec![],
            stderr: format!("Watchdog: {e}\n").into_bytes(),
        },
    }
}

fn contents(process: &Process, repo: &std::path::Path, file: Option<&std::path::Path>) -> Result<Vec<(String, Option<String>)>, String> {
    let mut rows = vec![];
    if let Some(file) = file {
        let data = watchdog_curador::panel::evidence(process, repo, file)?;
        rows.extend([
            ("AI tool evidence · current file bytes have independent provenance".into(), None),
            (String::new(), None),
        ]);
        for entry in data["artifacts"].as_array().into_iter().flatten() {
            let path = entry["path"].as_str().unwrap_or("");
            let target = (entry["state"] == "present").then(|| path.to_string());
            rows.push((format!("{path} · {}", entry["summary"].as_str().unwrap_or("")), target.clone()));
            rows.push((
                format!(
                    "  {}",
                    entry["evidence"].as_array().and_then(|e| e.last()).and_then(Value::as_str).unwrap_or("")
                ),
                target,
            ));
            rows.push((String::new(), None));
        }
        rows.extend(
            data["issues"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|s| (s.into(), None)),
        );
        if data["incomplete"] == true {
            rows.push(("Partial transcript; incomplete records withheld".into(), None));
        }
    } else {
        let path = repo.join("docs/preview-artifacts.json");
        let raw = disk::read_regular(&path, disk::MAX_READ).map_err(|e| e.to_string())?;
        let entries: Vec<Value> = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        rows.extend([("Manual artifact list — automatic tracking not connected".into(), None), (String::new(), None)]);
        for entry in entries {
            let path = entry["path"].as_str().unwrap_or("");
            rows.push((format!("{path} · {}", entry["agent"].as_str().unwrap_or("")), Some(path.into())));
            rows.push((format!("  {}", entry["summary"].as_str().unwrap_or("")), Some(path.into())));
            rows.push((String::new(), None));
        }
    }
    Ok(rows)
}

/// Wrap before drawing so keyboard and mouse selection address the same visible rows.
fn wrap_rows(source: Vec<(String, Option<String>)>, width: usize) -> Vec<(String, Option<String>)> {
    use unicode_width::UnicodeWidthChar;
    let mut rows = vec![];
    for (text, target) in source {
        let clean = crate::picker::printable(&text);
        let mut line = String::new();
        let mut used = 0;
        for word in clean.split_whitespace() {
            let length: usize = word.chars().map(|c| c.width().unwrap_or(0)).sum();
            if used > 0 && used + 1 + length > width {
                rows.push((line, target.clone()));
                line = "  ".into();
                used = 2;
            } else if used > 0 && !line.trim().is_empty() {
                line.push(' ');
                used += 1;
            }
            for c in word.chars() {
                let size = c.width().unwrap_or(0);
                if used + size > width {
                    rows.push((line, target.clone()));
                    line = "  ".into();
                    used = 2;
                }
                line.push(c);
                used += size;
            }
        }
        rows.push((line, target));
    }
    rows
}
