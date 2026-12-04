//! Third Tasks view: presentation and input only. Policies live in lower drawers.
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    text::Line,
};
use serde_json::Value;
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};
use watchdog_curador::review::{self, Review};
pub struct Job {
    receiver: mpsc::Receiver<Result<Review, String>>,
    cancel: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn identity(context: &Context) -> watchdog_identidade::Context {
    watchdog_identidade::Context {
        home: context.process.env.home(),
        left_undone_state: watchdog_identidade::roots::lu_state(&context.process.env, &context.process.env.home()),
    }
}
fn source(context: &Context) -> Result<watchdog_identidade::Binding, String> {
    link::complete_link(
        context.binding_file.as_ref().ok_or("No conversation binding")?,
        &context.repo,
        &api(context),
        &identity(context),
    )
    .map_err(|e| e.to_string())
}

use watchdog_base::herdr::Herdr;
use watchdog_despacho::{selection::Context, skills};
use watchdog_identidade::link;
use watchdog_todo::snapshot::Snapshot;

pub enum Action {
    Sending(mpsc::Receiver<Result<String, String>>),
    Reviewing(Job),
    Proposals {
        review: Review,
        selected: HashSet<usize>,
        cursor: usize,
        confirm: bool,
    },
    Skill {
        offer: skills::Offer,
        cursor: usize,
    },
    Leaders {
        choices: Vec<Value>,
        cursor: usize,
    },
}
fn api(context: &Context) -> Herdr {
    Herdr::new(context.process.herdr_bin(), context.process.env.get("WATCHDOG_SESSION").map(str::to_string))
}
pub fn open(context: &Context, snapshot: &Snapshot, ids: &[String], key: char) -> Result<Action, String> {
    if key == 'r' || key == 'R' {
        let binding = source(context)?;
        let source = review::latest(&binding)?.ok_or("No completed reply is available yet")?;
        let snapshot = snapshot.clone();
        let process = context.process.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _ = sender.send(review::review(&process, &snapshot, source, &worker_cancel, key == 'R'));
        });
        Ok(Action::Reviewing(Job {
            receiver,
            cancel,
            worker: Some(worker),
        }))
    } else if key == 'L' {
        let leader = context.leader()?;
        Ok(Action::Leaders {
            choices: link::choices(&api(context), &leader.workspace).map_err(|e| e.to_string())?,
            cursor: 0,
        })
    } else {
        let offer = skills::preview(context, key, snapshot, ids)?;
        let cursor = offer.prompt.len();
        Ok(Action::Skill { offer, cursor })
    }
}
pub fn rows(action: &Action) -> Vec<Line<'static>> {
    let mut rows = vec![];
    match action {
        Action::Sending(_) => rows.push(Line::from("Aguardando a skill no destino escolhido")),
        Action::Reviewing(_) => rows.push(Line::from("Codex: reviewing completed reply · Esc: cancelar")),
        Action::Proposals {
            review,
            selected,
            cursor,
            confirm,
        } => {
            rows.push(Line::from(if *confirm {
                "Only confirm after checking the selected changes. y/Enter: aplicar · Esc: cancelar"
            } else {
                "Review Curator · propostas · Space: selecionar · a: aplicar · Esc: voltar"
            }));
            rows.push(Line::from(format!("Last completed reply: {}", review.source.timestamp)));
            rows.push(Line::from("Proposals only — TODO.md has not changed."));
            for (i, action) in review.actions.iter().enumerate() {
                rows.push(Line::from(crate::picker::printable(&format!(
                    "{} [{}] {}: {}",
                    if *cursor == i { "▸" } else { " " },
                    if selected.contains(&i) { "+" } else { " " },
                    action.kind.to_uppercase(),
                    action.text.as_deref().unwrap_or("")
                ))));
                if let Some(reason) = &action.reason {
                    rows.push(Line::from(crate::picker::printable(&format!("Reason: {reason}"))));
                }
                rows.push(Line::from(crate::picker::printable(&format!(
                    "Quote: {}",
                    action.evidence.as_deref().unwrap_or("")
                ))));
            }
            if review.actions.is_empty() {
                rows.push(Line::from("No task changes are supported by this reply."));
            }
            for error in &review.rejected {
                rows.push(Line::from(crate::picker::printable(&format!("Withheld: {error}"))));
            }
        }
        Action::Skill { offer, cursor } => {
            rows.push(Line::from("Comando para o líder · confirme antes de enviar"));
            rows.push(Line::from(format!("Pane do líder: {} · Harness: {}", offer.binding.pane, offer.binding.kind)));
            rows.push(Line::from(crate::picker::printable(&offer.warning)));
            rows.push(Line::from(crate::picker::printable(&format!(
                "{}▏{}",
                &offer.prompt[..*cursor],
                &offer.prompt[*cursor..]
            ))));
            rows.push(Line::from("Enter: enviar · Esc: cancelar · Ctrl-U: limpar · digite para editar"));
        }
        Action::Leaders { choices, cursor } => {
            rows.push(Line::from("Trocar líder · panes com agente neste workspace"));
            for (i, agent) in choices.iter().enumerate() {
                rows.push(Line::from(format!(
                    "{} {} · {}",
                    if i == *cursor { "▸" } else { " " },
                    agent["pane_id"].as_str().unwrap_or(""),
                    agent["agent"].as_str().unwrap_or("")
                )));
            }
            if choices.is_empty() {
                rows.push(Line::from("Nenhum pane com Claude ou Codex neste workspace."));
            }
            rows.push(Line::from("j/k: escolher · Enter: ligar · Esc: cancelar"));
        }
    }
    rows
}
pub fn key(mut action: Action, key: KeyEvent, context: &Context) -> Result<(Option<Action>, Option<String>), String> {
    if key.code == KeyCode::Esc && !matches!(action, Action::Sending(_)) {
        return Ok((None, None));
    }
    if key.code == KeyCode::Char('R') {
        if let Action::Proposals { review, .. } = &action {
            return open(context, &review.snapshot, &[], 'R').map(|next| (Some(next), None));
        }
    }
    match &mut action {
        Action::Sending(_) => {}
        Action::Reviewing(_) => {}
        Action::Proposals {
            review,
            selected,
            cursor,
            confirm,
        } => match key.code {
            KeyCode::Enter | KeyCode::Char('y') if *confirm => {
                let live = source(context)?;
                let actions = review::confirmed(review, &live, selected)?;
                watchdog_todo::edit::change(&review.snapshot, &actions, &context.process.state_root()).map_err(|e| e.to_string())?;
                return Ok((None, Some(format!("Applied {} proposal(s)", actions.len()))));
            }
            KeyCode::Char('a') if !*confirm => {
                if selected.is_empty() {
                    return Err("Select at least one verified proposal".into());
                }
                *confirm = true;
            }
            KeyCode::Char(' ') if !*confirm => {
                if !selected.remove(cursor) && *cursor < review.actions.len() {
                    selected.insert(*cursor);
                }
            }
            KeyCode::Char('j') | KeyCode::Down if !*confirm => *cursor = (*cursor + 1).min(review.actions.len().saturating_sub(1)),
            KeyCode::Char('k') | KeyCode::Up if !*confirm => *cursor = cursor.saturating_sub(1),
            _ => {}
        },
        Action::Skill { offer, cursor } => {
            let text = &mut offer.prompt;
            match key.code {
                KeyCode::Enter => {
                    let Action::Skill { offer, .. } = action else { unreachable!() };
                    let context = context.clone();
                    let (sender, receiver) = mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = sender.send(skills::deliver(&context, &offer));
                    });
                    return Ok((Some(Action::Sending(receiver)), None));
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    text.clear();
                    *cursor = 0;
                }
                KeyCode::Left => *cursor = text[..*cursor].char_indices().last().map(|(i, _)| i).unwrap_or(0),
                KeyCode::Right => *cursor += text[*cursor..].chars().next().map(char::len_utf8).unwrap_or(0),
                KeyCode::Home => *cursor = 0,
                KeyCode::End => *cursor = text.len(),
                KeyCode::Backspace if *cursor > 0 => {
                    let before = text[..*cursor].char_indices().last().unwrap().0;
                    text.replace_range(before..*cursor, "");
                    *cursor = before;
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    text.insert(*cursor, c);
                    *cursor += c.len_utf8();
                }
                _ => {}
            }
        }
        Action::Leaders { choices, cursor } => match key.code {
            KeyCode::Char('j') | KeyCode::Down => *cursor = (*cursor + 1).min(choices.len().saturating_sub(1)),
            KeyCode::Char('k') | KeyCode::Up => *cursor = cursor.saturating_sub(1),
            KeyCode::Enter | KeyCode::Char(' ') if !choices.is_empty() => {
                let file = context.binding_file.as_ref().ok_or("No conversation binding")?;
                let api = api(context);
                let identity = watchdog_identidade::Context {
                    home: context.process.env.home(),
                    left_undone_state: watchdog_identidade::roots::lu_state(&context.process.env, &context.process.env.home()),
                };
                let engine = watchdog_identidade::engine::Engine::new(&api, &identity);
                let candidates = watchdog_identidade::discover(&engine, &context.repo).map(|(v, _)| v).unwrap_or_default();
                let binding =
                    link::choose(file, &context.repo, choices[*cursor]["pane_id"].as_str().unwrap_or(""), &api, &candidates).map_err(|e| e.to_string())?;
                return Ok((None, Some(format!("Líder ligado · {}", binding.pane))));
            }
            _ => {}
        },
    }
    Ok((Some(action), None))
}

pub fn poll(action: &mut Option<Action>) -> Option<String> {
    if let Some(Action::Sending(receiver)) = action.as_ref() {
        return match receiver.try_recv() {
            Ok(result) => {
                *action = None;
                Some(result.unwrap_or_else(|e| e))
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                *action = None;
                Some("Envio interrompido; confira a entrega salva".into())
            }
            _ => None,
        };
    }
    let Some(Action::Reviewing(job)) = action.as_ref() else { return None };
    match job.receiver.try_recv() {
        Ok(Ok(review)) => {
            let selected = (0..review.actions.len()).collect();
            *action = Some(Action::Proposals {
                review,
                selected,
                cursor: 0,
                confirm: false,
            });
            None
        }
        Ok(Err(e)) => {
            *action = None;
            Some(e)
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            *action = None;
            Some("Codex review interrupted".into())
        }
        _ => None,
    }
}

/// Read the current pane every time; session changes invalidate cached review state.
pub fn automatic(context: &Context, snapshot: &Snapshot, previous: &mut String) -> Result<Option<Action>, String> {
    let binding = source(context)?;
    let Some(reply) = review::latest(&binding)? else { return Ok(None) };
    let key = format!("{}:{}:{}:{}", binding.pane, binding.kind, binding.session, reply.key);
    if *previous == key {
        return Ok(None);
    }
    *previous = key;
    open(context, snapshot, &[], 'r').map(Some)
}
pub fn status(action: &Option<Action>) -> String {
    match action {
        Some(Action::Reviewing(_)) => "Codex: reviewing the last completed reply…".into(),
        Some(Action::Proposals { review, .. }) => format!("Codex: {} suggestions · {} rejected · press r", review.actions.len(), review.rejected.len()),
        _ => String::new(),
    }
}

pub fn delivering(action: &Option<Action>) -> bool {
    matches!(action, Some(Action::Sending(_)))
}
pub fn menu(context: &Context) -> Vec<Line<'static>> {
    let mut rows = vec![Line::from(
        "[Review Curator r] [Verify Leader v] [Despachar p] [Implementar aqui h] [Versões V] [Session Notes N] [Trocar líder L]",
    )];
    if let Ok(leader) = context.leader() {
        rows.push(Line::from(
            skills::installed(context, &leader)
                .iter()
                .map(|(key, command)| format!("[{command} {key}]"))
                .collect::<Vec<_>>()
                .join(" "),
        ));
    }
    rows
}
