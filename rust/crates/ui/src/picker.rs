//! Os seletores interativos (ratatui/crossterm): escolher o layout e escolher a conversa.
//! Esc (ou q) volta antes de qualquer mutacao: este modulo nem recebe o Herdr.
//! Porta de `watchdog_app/picker.py`; a logica das teclas e pura (`layout_step`, `conversation_step`)
//! para ser testada sem terminal.
use crate::layouts::{preset, PRESETS};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Text};
use ratatui::widgets::Paragraph;
use ratatui::{DefaultTerminal, Frame};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use watchdog_identidade::Binding;

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Continue,
    Cancel,
    Done,
}

/// `choose_layout`: setas e j/k percorrem, 1 a 4 escolhem direto, Enter aplica, Esc/q cancela.
pub fn layout_step(selected: i64, key: KeyCode) -> (i64, Step) {
    match key {
        KeyCode::Esc | KeyCode::Char('q') => (selected, Step::Cancel),
        KeyCode::Enter => (selected, Step::Done),
        KeyCode::Char('j') | KeyCode::Down => (selected % 4 + 1, Step::Continue),
        KeyCode::Char('k') | KeyCode::Up => ((selected - 2).rem_euclid(4) + 1, Step::Continue),
        KeyCode::Char(c @ '1'..='4') => (c as i64 - '0' as i64, Step::Continue),
        _ => (selected, Step::Continue),
    }
}

/// `choose_conversation`: as mesmas teclas, circulando pela lista.
pub fn conversation_step(selected: usize, len: usize, key: KeyCode) -> (usize, Step) {
    match key {
        KeyCode::Esc | KeyCode::Char('q') => (selected, Step::Cancel),
        KeyCode::Enter => (selected, Step::Done),
        KeyCode::Char('j') | KeyCode::Down if len > 0 => ((selected + 1) % len, Step::Continue),
        KeyCode::Char('k') | KeyCode::Up if len > 0 => ((selected + len - 1) % len, Step::Continue),
        _ => (selected, Step::Continue),
    }
}

/// `printable_text`: caracteres de controle viram espaco.
pub fn printable(value: &str) -> String {
    value.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// `account_labels`: nome da pasta da conta, estendido quando dois colidem; as padrao viram "Default account".
pub fn account_labels(accounts: &[String], home: &Path) -> Vec<String> {
    let expand = |a: &str| -> PathBuf {
        match a.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None if a == "~" => home.to_path_buf(),
            None => PathBuf::from(a),
        }
    };
    let paths: Vec<PathBuf> = accounts.iter().map(|a| expand(a)).collect();
    let defaults: BTreeSet<PathBuf> = [home.join(".codex"), home.join(".claude")].into_iter().collect();
    let custom: BTreeSet<PathBuf> = paths.iter().filter(|p| !defaults.contains(*p)).cloned().collect();
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let mut depth: HashMap<&PathBuf, usize> = custom.iter().map(|p| (p, 1)).collect();
    let mut labels: HashMap<&PathBuf, String> = custom
        .iter()
        .map(|p| (p, printable(&p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string()))))
        .collect();
    let numbers: HashMap<&PathBuf, usize> = custom.iter().enumerate().map(|(i, p)| (p, i + 1)).collect();
    loop {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for label in labels.values() {
            *counts.entry(label.clone()).or_default() += 1;
        }
        let collisions: Vec<&PathBuf> = custom.iter().filter(|p| counts[&labels[*p]] > 1 || labels[*p] == "Default account").collect();
        if collisions.is_empty() {
            break;
        }
        for path in collisions {
            let all = parts(path);
            if depth[path] < all.len() {
                *depth.get_mut(path).unwrap() += 1;
                let tail = all[all.len() - depth[path]..].join("/");
                labels.insert(path, printable(&tail));
            } else {
                labels.get_mut(path).unwrap().push_str(&format!(" [account {}]", numbers[path]));
            }
        }
    }
    paths.iter().map(|p| if defaults.contains(p) { "Default account".to_string() } else { labels[p].clone() }).collect()
}

fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}

fn reversed(on: bool) -> Style {
    if on { Style::default().add_modifier(Modifier::REVERSED) } else { Style::default() }
}

fn draw_layout(frame: &mut Frame, selected: i64) {
    let area = frame.area();
    let split = (area.width / 2).clamp(12, 34);
    frame.render_widget(Paragraph::new("Watchdog / Choose layout").style(bold()), Rect::new(0, 0, area.width, 1));
    for (index, (number, name, _)) in PRESETS.iter().enumerate() {
        let row = 3 + index as u16 * 2;
        if row < area.height {
            let label: String = format!("{number}. {name}").chars().take(split as usize - 2).collect();
            frame.render_widget(Paragraph::new(label).style(reversed(*number == selected)), Rect::new(0, row, split.saturating_sub(1), 1));
        }
    }
    let drawing = preset(selected).map(|p| p.1).unwrap_or("");
    if split < area.width {
        frame.render_widget(Paragraph::new(Text::from(drawing.lines().map(Line::from).collect::<Vec<_>>())), Rect::new(split, 3, area.width - split, area.height.saturating_sub(3)));
    }
    if area.height >= 3 {
        frame.render_widget(Paragraph::new("Optional Left Undone stays beside Files."), Rect::new(0, area.height - 3, area.width, 1));
        frame.render_widget(Paragraph::new("Arrows / j k: choose   Enter: apply   Esc: cancel"), Rect::new(0, area.height - 2, area.width, 1));
    }
}

fn draw_conversations(frame: &mut Frame, choices: &[Binding], labels: &[String], selected: usize) {
    let area = frame.area();
    frame.render_widget(Paragraph::new("Watchdog / Choose conversation").style(bold()), Rect::new(0, 0, area.width, 1));
    let rows = (area.height.saturating_sub(5)).max(1) as usize;
    let start = (selected + 1).saturating_sub(rows);
    let layout = Layout::vertical(vec![Constraint::Length(1); rows.min(choices.len())]).split(Rect::new(0, 2, area.width, area.height.saturating_sub(2)));
    for (slot, index) in (start..choices.len().min(start + rows)).enumerate() {
        let b = &choices[index];
        let line = printable(&format!("{} · {} · {} · {}", b.kind, b.pane, labels[index], b.session));
        if let Some(rect) = layout.get(slot) {
            frame.render_widget(Paragraph::new(line).style(reversed(index == selected)), *rect);
        }
    }
    if area.height >= 2 {
        frame.render_widget(Paragraph::new("Arrows / j k: choose   Enter: continue   Esc: cancel"), Rect::new(0, area.height - 2, area.width, 1));
    }
}

fn pressed(terminal_event: Event) -> Option<KeyCode> {
    match terminal_event {
        Event::Key(key) if key.kind != KeyEventKind::Release => Some(key.code),
        _ => None,
    }
}

fn event_loop<T>(terminal: &mut DefaultTerminal, mut draw: impl FnMut(&mut Frame), mut step: impl FnMut(KeyCode) -> Step, done: impl FnOnce() -> T) -> Option<T> {
    loop {
        if terminal.draw(|frame| draw(frame)).is_err() {
            return None;
        }
        let Ok(event) = event::read() else { return None };
        let Some(key) = pressed(event) else { continue };
        match step(key) {
            Step::Continue => {}
            Step::Cancel => return None,
            Step::Done => return Some(done()),
        }
    }
}

/// `None` quando o Vini cancela (Esc, q) ou o terminal falha: nada foi tocado.
pub fn choose_layout(default: i64) -> Option<i64> {
    let mut selected = if (1..=4).contains(&default) { default } else { 2 };
    let mut terminal = ratatui::init();
    let current = std::cell::Cell::new(selected);
    let choice = event_loop(
        &mut terminal,
        |frame| draw_layout(frame, current.get()),
        |key| {
            let (next, step) = layout_step(selected, key);
            selected = next;
            current.set(next);
            step
        },
        || current.get(),
    );
    ratatui::restore();
    choice
}

pub fn choose_conversation(choices: &[Binding]) -> Option<Binding> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
    let accounts: Vec<String> = choices.iter().map(|b| b.account.clone()).collect();
    let labels = account_labels(&accounts, &home);
    let mut selected = 0usize;
    let mut terminal = ratatui::init();
    let current = std::cell::Cell::new(0usize);
    let choice = event_loop(
        &mut terminal,
        |frame| draw_conversations(frame, choices, &labels, current.get()),
        |key| {
            let (next, step) = conversation_step(selected, choices.len(), key);
            selected = next;
            current.set(next);
            step
        },
        || current.get(),
    );
    ratatui::restore();
    choice.map(|index| choices[index].clone())
}
