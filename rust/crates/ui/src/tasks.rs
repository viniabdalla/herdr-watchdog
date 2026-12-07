//! Tasks list and send preview. Only navigation, selection and presentation live
//! here; TODO parses tasks, Despacho offers/commits, Identidade owns the link,
//! and Entrega projects held deliveries. No task/group/identity policy here.
use ratatui::{
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    text::{Line, Span},
    style::{Color, Style},
    widgets::{Paragraph, Wrap},
    Frame,
};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use watchdog_base::{disk, process::Process, revision::LoadedRevision, route::Answer};
use watchdog_despacho::selection::{Context, Offer};
use watchdog_entrega::{
    held::{panel_deliveries, HeldDelivery},
    Entrega,
};
use watchdog_todo::{dispatch_preview, snapshot::Snapshot};

fn title_line(width: u16, status: Option<(&str, u64)>) -> Line<'static> {
    const TITLE: &str = "WATCHDOG / TASKS";
    let Some((channel, behind)) = status else { return Line::from(TITLE) };
    let badge = format!("{channel} {}", if behind == 0 { "✓".into() } else { format!("↓{behind}") });
    let used = TITLE.len() + unicode_width::UnicodeWidthStr::width(badge.as_str());
    if width as usize <= used {
        return Line::from(TITLE);
    }
    Line::from(vec![Span::raw(TITLE), Span::raw(" ".repeat(width as usize - used)),
        Span::styled(badge, Style::default().fg(if behind == 0 { Color::Green } else { Color::Yellow }))])
}

pub fn handle(args: &[String], process: &Process) -> Answer {
    if args.get(0).map(String::as_str) != Some("panel") || args.get(1).map(String::as_str) != Some("tasks") {
        return Answer::NotMine;
    }
    if process.env.get("WATCHDOG_FULL_CONTROLS") == Some("1") {
        return Answer::NotMine;
    }
    let mut repo = process.env.get("WATCHDOG_REPO").map(PathBuf::from).unwrap_or_else(|| process.env.cwd.clone());
    let mut binding = process.env.get("WATCHDOG_BINDING_FILE").map(PathBuf::from);
    let mut i = 2;
    while i < args.len() {
        let Some(value) = args.get(i + 1) else { return Answer::NotMine };
        match args[i].as_str() {
            "--repo" => repo = PathBuf::from(value),
            "--binding-file" => binding = Some(PathBuf::from(value)),
            "--session" | "--pane" | "--yazi-client-id" => {}
            _ => return Answer::NotMine,
        }
        i += 2;
    }
    if !process.env.tty || process.root.is_none() {
        return Answer::NotMine;
    }
    let context = Context {
        process: process.clone(),
        repo: disk::resolve(&repo),
        binding_file: binding,
    };
    let mut ui = Tasks::new(context);
    let mut terminal = ratatui::init();
    let result = ui.run(&mut terminal);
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

struct Tasks {
    loaded_revision: Option<LoadedRevision>,
    progress_hint: &'static str,
    presence: watchdog_base::panel_presence::ProgressHint,
    todo_reader: watchdog_todo::snapshot::SnapshotReader,
    revision_status: Option<(&'static str, u64)>,
    context: Context,
    snapshot: Option<Snapshot>,
    selected: BTreeSet<String>,
    expanded: BTreeSet<String>,
    cursor: usize,
    preview: Option<Offer>,
    scroll: u16,
    notice: String,
    held: Vec<HeldDelivery>,
    discard: Option<HeldDelivery>,
    quit: bool,
    action: Option<crate::tasks_actions::Action>,
    curator: Option<crate::tasks_actions::Action>,
    curator_key: String,
    actions_visible: bool,
    curator_status: String,
    next_review: Instant,
    sending: Option<mpsc::Receiver<Result<String, String>>>,
}

impl Tasks {
    fn new(context: Context) -> Self {
        let loaded_revision = context.process.root.as_deref().and_then(LoadedRevision::capture);
        watchdog_base::panel_presence::register_role(&context.process, &context.repo, context.binding_file.as_deref(), loaded_revision.as_ref(), "tasks");
        let mut ui = Self {
            loaded_revision,
            revision_status: None,
            progress_hint: "",
            presence: Default::default(),
            todo_reader: Default::default(),
            context,
            snapshot: None,
            selected: BTreeSet::new(),
            expanded: BTreeSet::new(),
            cursor: 0,
            preview: None,
            scroll: 0,
            notice: String::new(),
            held: vec![],
            discard: None,
            quit: false,
            action: None,
            curator: None,
            curator_key: String::new(),
            actions_visible: false,
            curator_status: String::new(),
            next_review: Instant::now(),
            sending: None,
        };
        ui.refresh();
        ui
    }
    fn refresh(&mut self) {
        self.progress_hint = self.presence.read(&self.context.process, &self.context.repo, self.context.binding_file.as_deref(), self.loaded_revision.as_ref());
        self.revision_status = self.loaded_revision.as_ref().and_then(LoadedRevision::status);
        if let Some(notice) = crate::tasks_actions::poll(&mut self.action) {
            self.notice = notice;
        }
        if self.preview.is_none() {
            match self.todo_reader.read(&self.context.repo).cloned() {
                Ok(snapshot) => {
                    self.selected.retain(|id| snapshot.tasks.iter().any(|t| &t.id == id));
                    self.cursor = self.cursor.min(snapshot.tasks.len().saturating_sub(1));
                    self.snapshot = Some(snapshot);
                }
                Err(e) => self.notice = e.to_string(),
            }
        }
        if let Some(notice) = crate::tasks_actions::poll(&mut self.curator) {
            self.curator_status = notice;
        }
        let status = crate::tasks_actions::status(&self.curator);
        if !status.is_empty() {
            self.curator_status = status;
        }
        if Instant::now() >= self.next_review && self.action.is_none() {
            self.next_review = Instant::now() + Duration::from_secs(5);
            if let Some(snapshot) = &self.snapshot {
                match crate::tasks_actions::automatic(&self.context, snapshot, &mut self.curator_key) {
                    Ok(Some(action)) => {
                        self.curator = Some(action);
                        self.curator_status = crate::tasks_actions::status(&self.curator);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        self.curator = None;
                        self.curator_status = e;
                    }
                }
            }
        }
        let panes = watchdog_despacho::project_deliveries::project_panes(&self.context.process, &self.context.repo, self.context.binding_file.as_deref());
        self.held = panel_deliveries(&Entrega::from_process(&self.context.process), &panes);
        if let Some(receiver) = &self.sending {
            match receiver.try_recv() {
                Ok(result) => {
                    if result.is_ok() {
                        self.selected.clear();
                        self.cursor = 0;
                        self.scroll = 0;
                    }
                    self.notice = result.unwrap_or_else(|e| e);
                    self.sending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.notice = "Envio interrompido; confira o pane e a entrega salva".into();
                    self.sending = None;
                }
                _ => {}
            }
        }
    }
    fn draw(&self, frame: &mut Frame) {
        let area = frame.area();
        let mut lines = vec![title_line(area.width, self.revision_status), Line::from(self.context.repo.display().to_string())];
        if !self.progress_hint.is_empty() {
            lines.push(Line::from(self.progress_hint));
        }
        for line in watchdog_entrega::held::panel_lines(&self.held) {
            lines.push(Line::from(crate::picker::printable(&line)));
        }
        if !self.held.is_empty() {
            lines.push(Line::from("x descarta a entrega mais antiga · não toca no pane"));
        }
        if self.quit {
            lines.push(Line::from("Quit Tasks? y: confirm · n/Esc: cancel"));
        } else if let Some(item) = &self.discard {
            lines.push(Line::from(format!("Descartar entrega · {}", item.pane)));
            lines.push(Line::from("Enter: confirmar · Esc: cancelar"));
        } else if let Some(action) = &self.action {
            lines.extend(crate::tasks_actions::rows(action));
        } else if let Some(offer) = &self.preview {
            lines.extend(crate::tasks_preview::rows(offer));
        } else if let Some(snapshot) = &self.snapshot {
            let height = area.height.saturating_sub(lines.len() as u16 + 5).max(1) as usize;
            lines.extend(crate::tasks_list::rows(snapshot, &self.selected, &self.expanded, self.cursor, height));
        }
        if self.actions_visible && self.action.is_none() && self.preview.is_none() {
            lines.extend(crate::tasks_actions::menu(&self.context));
        }
        if self.action.is_none() && self.preview.is_none() {
            lines.push(Line::from(if self.actions_visible {
                "[Ocultar ações] ?: ações"
            } else {
                "[Mostrar ações] ?: ações"
            }));
        }
        if self.sending.is_some() {
            lines.push(Line::from("Aguardando envio ao líder · compositor vazio"));
        }
        lines.push(Line::from(crate::picker::printable(&self.curator_status)));
        lines.push(Line::from(crate::picker::printable(&self.notice)));
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).scroll((self.scroll, 0)), area);
    }
    fn run(&mut self, terminal: &mut ratatui::DefaultTerminal) -> Result<(), String> {
        let mut refreshed = Instant::now();
        loop {
            if refreshed.elapsed() >= Duration::from_millis(500) {
                self.refresh();
                refreshed = Instant::now();
            }
            terminal.draw(|f| self.draw(f)).map_err(|e| e.to_string())?;
            if !event::poll(Duration::from_millis(100)).map_err(|e| e.to_string())? {
                continue;
            }
            let input = event::read().map_err(|e| e.to_string())?;
            self.presence.invalidate();
            if let Some(loaded) = &self.loaded_revision { loaded.invalidate(); }
            self.progress_hint = self.presence.read(&self.context.process, &self.context.repo, self.context.binding_file.as_deref(), self.loaded_revision.as_ref());
            let Event::Key(key) = input else {
                continue;
            };
            if key.kind == KeyEventKind::Release {
                continue;
            }
            if key.code == KeyCode::Char('q') && key.modifiers.contains(KeyModifiers::CONTROL) {
                if self.sending.is_some() || crate::tasks_actions::delivering(&self.action) {
                    self.notice = "Aguarde a entrega ser confirmada ou guardada antes de sair".into();
                } else {
                    self.quit = true;
                }
                continue;
            }
            if self.quit {
                match key.code {
                    KeyCode::Char('y') => return Ok(()),
                    KeyCode::Esc | KeyCode::Char('n') => self.quit = false,
                    _ => {}
                }
                continue;
            }
            if self.discard.is_some() {
                match key.code {
                    KeyCode::Esc => self.discard = None,
                    KeyCode::Enter => {
                        let item = self.discard.take().unwrap();
                        self.notice =
                            watchdog_entrega::recovery::discard(&Entrega::from_process(&self.context.process), &item.pane, &item.id, item.session.as_deref())
                                .map(|_| format!("Entrega descartada · {}", item.pane))
                                .unwrap_or_else(|e| e.message().to_string());
                        self.refresh();
                    }
                    _ => {}
                }
                continue;
            }
            if self.action.is_some() {
                let action = self.action.take().unwrap();
                match crate::tasks_actions::key(action, key, &self.context) {
                    Ok((next, notice)) => {
                        self.action = next;
                        if let Some(notice) = notice {
                            if notice.starts_with("Líder ligado") {
                                self.curator = None;
                                self.curator_key.clear();
                                self.next_review = Instant::now();
                            }
                            self.notice = notice;
                        }
                    }
                    Err(e) => self.notice = e,
                }
                continue;
            }
            if self.preview.is_some() {
                match key.code {
                    KeyCode::Esc => {
                        self.preview = None;
                        self.scroll = 0;
                    }
                    KeyCode::Down | KeyCode::Char('j') => self.scroll = self.scroll.saturating_add(1),
                    KeyCode::Up | KeyCode::Char('k') => self.scroll = self.scroll.saturating_sub(1),
                    KeyCode::Char('i') => {
                        let offer = self.preview.as_ref().unwrap();
                        let mut ids = offer.ids.clone();
                        for task in &offer.classification.classification {
                            for id in &task.outside {
                                if !ids.contains(id) {
                                    ids.push(id.clone());
                                }
                            }
                        }
                        match self.context.preview(&offer.snapshot, &ids, &offer.mode) {
                            Ok(o) => {
                                self.preview = Some(o);
                                self.scroll = 0;
                            }
                            Err(e) => self.notice = e,
                        }
                    }
                    KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('!') if self.sending.is_none() => {
                        let offer = self.preview.take().unwrap();
                        let allow = key.code == KeyCode::Char('!');
                        if !offer.verify && dispatch_preview::blocked(&offer.classification) && !allow {
                            self.notice = "Nenhuma tarefa livre. Escolha incluir, cancelar ou mandar assim mesmo.".into();
                            self.preview = Some(offer);
                            continue;
                        }
                        let context = Context {
                            process: self.context.process.clone(),
                            repo: self.context.repo.clone(),
                            binding_file: self.context.binding_file.clone(),
                        };
                        let (sender, receiver) = mpsc::channel();
                        self.sending = Some(receiver);
                        self.scroll = 0;
                        std::thread::spawn(move || {
                            let _ = sender.send(context.deliver(&offer, allow));
                        });
                    }
                    _ => {}
                }
                continue;
            }
            let Some(snapshot) = self.snapshot.as_ref() else { continue };
            match key.code {
                KeyCode::Down | KeyCode::Char('j') => self.cursor = (self.cursor + 1).min(snapshot.tasks.len().saturating_sub(1)),
                KeyCode::Up | KeyCode::Char('k') => self.cursor = self.cursor.saturating_sub(1),
                KeyCode::Enter | KeyCode::Right | KeyCode::Left => {
                    if let Some(task) = snapshot.tasks.get(self.cursor) {
                        if !self.expanded.remove(&task.id) {
                            self.expanded.insert(task.id.clone());
                        }
                    }
                }
                KeyCode::Char(' ') => {
                    if let Some(task) = snapshot.tasks.get(self.cursor) {
                        match snapshot.selected(&[task.id.clone()]) {
                            Ok(_) => {
                                if !self.selected.remove(&task.id) {
                                    self.selected.insert(task.id.clone());
                                }
                            }
                            Err(e) => self.notice = e.to_string(),
                        }
                    }
                }
                KeyCode::PageDown => self.scroll = self.scroll.saturating_add(10),
                KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
                KeyCode::Home => {
                    self.cursor = 0;
                    self.scroll = 0;
                }
                KeyCode::Char(c @ ('p' | 'h' | 'v')) if self.sending.is_none() => {
                    let mode = match c {
                        'h' => "here",
                        'v' => "verify",
                        _ => "dispatch",
                    };
                    match self.context.preview(snapshot, &self.selected.iter().cloned().collect::<Vec<_>>(), mode) {
                        Ok(offer) => {
                            self.preview = Some(offer);
                            self.scroll = 0;
                            self.notice.clear();
                        }
                        Err(e) => self.notice = e,
                    }
                }
                KeyCode::Char('?') => self.actions_visible = !self.actions_visible,
                KeyCode::Char('V') => {
                    self.notice = crate::session_notes::versions(&self.context).unwrap_or_else(|e| e);
                }
                KeyCode::Char('N') => {
                    self.notice = crate::session_notes::open(&self.context).unwrap_or_else(|e| e);
                }
                KeyCode::Char('r') if self.sending.is_none() && self.curator.is_some() => {
                    self.action = self.curator.take();
                    self.scroll = 0;
                }
                KeyCode::Char(c @ ('1'..='6' | 'L' | 'r' | 'R')) if self.sending.is_none() => {
                    match crate::tasks_actions::open(&self.context, snapshot, &self.selected.iter().cloned().collect::<Vec<_>>(), c) {
                        Ok(action) => {
                            self.action = Some(action);
                            self.scroll = 0;
                            self.notice.clear();
                        }
                        Err(e) => self.notice = e,
                    }
                }
                KeyCode::Char('x') => {
                    self.refresh();
                    self.discard = self.held.first().cloned();
                }
                _ => {}
            }
        }
    }
}
