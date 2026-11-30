//! Edicoes do TODO.md a partir de uma foto: tudo ou nada, sob trava, com copia
//! do original e sem nunca sobrescrever uma versao concorrente.
use crate::format::{self, Values, FIELDS};
use crate::snapshot::{alias, locked, single_line, Snapshot};
use crate::{history, Error, Result};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use watchdog_base::clock::today_local;
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::pytext::{decode_utf8, plain, splitlines_keepends, strip};

#[derive(Clone, Debug, Default)]
pub struct Action {
    /// `add`, `done`, `blocked`, `start`, `next` ou `reopen`.
    pub kind: String,
    pub id: Option<String>,
    pub text: Option<String>,
    pub reason: Option<String>,
    pub evidence: Option<String>,
    /// Campos extras de uma tarefa nova no formato com ID (`summary`, `origin`...).
    pub fields: Values,
}

impl Action {
    pub fn of(kind: &str) -> Action {
        Action { kind: kind.to_string(), ..Action::default() }
    }

    pub fn with_id(mut self, id: &str) -> Action {
        self.id = Some(id.to_string());
        self
    }

    pub fn with_text(mut self, text: &str) -> Action {
        self.text = Some(text.to_string());
        self
    }

    pub fn with_reason(mut self, reason: &str) -> Action {
        self.reason = Some(reason.to_string());
        self
    }
}

fn key_error(name: &str) -> Error {
    Error(format!("'{name}'"))
}

/// Remove o prefixo `AAAA-MM-DD ` de um titulo (`^\d{4}-\d{2}-\d{2} `).
pub fn strip_date(title: &str) -> &str {
    let b = title.as_bytes();
    let shape = b.len() >= 11
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && b[10] == b' ';
    if shape {
        &title[11..]
    } else {
        title
    }
}

fn find_section(output: &[String], section: &str) -> Option<usize> {
    let mut fence: Option<String> = None;
    for (index, line) in output.iter().enumerate() {
        let rest = line.trim_start_matches(watchdog_base::pytext::is_space);
        if let Some(c) = rest.chars().next().filter(|c| matches!(c, '`' | '~')) {
            let n = rest.chars().take_while(|x| *x == c).count();
            if n >= 3 {
                let token = c.to_string().repeat(n);
                match &fence {
                    None => fence = Some(token),
                    Some(open) => {
                        if token.starts_with(open.chars().next().unwrap()) && token.len() >= open.len() && strip(&rest[n..]).is_empty() {
                            fence = None;
                        }
                    }
                }
                continue;
            }
        }
        if fence.is_none() {
            if let Some(h) = line.strip_prefix("## ") {
                if alias(&plain(strip(h))) == Some(section) {
                    return Some(index + 1);
                }
            }
        }
    }
    None
}

/// Aplica um conjunto confirmado de acoes, tudo ou nada.
pub fn change(snapshot: &Snapshot, actions: &[Action], root: &StateRoot) -> Result<Snapshot> {
    let _lock = locked(&snapshot.repo, root)?;
    snapshot.assert_current()?;
    let text = decode_utf8(&snapshot.raw).map_err(Error)?;
    let lines = splitlines_keepends(text);
    let newline = if snapshot.raw.windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
    let mut removed = std::collections::HashSet::new();
    let mut inserts: Vec<(&'static str, Vec<String>)> = Vec::new();
    let mut touched = std::collections::HashSet::new();
    let mut titles: std::collections::HashSet<String> =
        snapshot.tasks.iter().map(|t| strip_date(&t.title).to_lowercase()).collect();
    let add = |inserts: &mut Vec<(&'static str, Vec<String>)>, section: &'static str, content: String| {
        match inserts.iter_mut().find(|(s, _)| *s == section) {
            Some((_, items)) => items.push(content),
            None => inserts.push((section, vec![content])),
        }
    };
    for action in actions {
        let kind = action.kind.as_str();
        if kind == "add" {
            let text = single_line(action.text.as_deref().ok_or_else(|| key_error("text"))?, "Task")?;
            if titles.contains(&text.to_lowercase()) {
                return Err(Error::new("Task is already recorded; closed tasks are not reopened"));
            }
            titles.insert(text.to_lowercase());
            if snapshot.format_version == 1 {
                let mut values = Values::default();
                for (_, name) in FIELDS {
                    values.set(name, action.fields.get(name).to_string());
                }
                values.set("id", disk::uuid4());
                add(&mut inserts, "Next", format::render(&text, &values, false, newline)?);
            } else {
                add(&mut inserts, "Next", format!("- [ ] {text}{newline}"));
            }
            continue;
        }
        if !matches!(kind, "done" | "blocked" | "start" | "next" | "reopen") {
            return Err(Error::new("Unknown task action"));
        }
        let key = action.id.as_deref().ok_or_else(|| key_error("id"))?;
        let task = snapshot.tasks.iter().find(|t| t.id == key);
        let conflict = touched.contains(key) || task.is_none_or(|t| t.done != (kind == "reopen"));
        if conflict {
            return Err(Error::new("Task action conflicts with the current selection"));
        }
        let task = task.unwrap();
        touched.insert(key.to_string());
        removed.extend(task.start..task.end);
        let mut title = task.title.split(" — Blocked: ").next().unwrap_or("").to_string();
        let section: &'static str = match kind {
            "done" => "Done",
            "blocked" => "Blocked",
            "start" => "In progress",
            _ => "Next",
        };
        if kind == "blocked" {
            let reason = single_line(action.reason.as_deref().ok_or_else(|| key_error("reason"))?, "Blocker")?;
            title.push_str(" — Blocked: ");
            title.push_str(&reason);
        }
        if kind == "done" {
            title = format!("{} {}", today_local(), title);
        }
        let mut content = format!("{}{}{}", if kind == "done" { "- [x] " } else { "- [ ] " }, title, newline);
        content.push_str(&lines[task.start + 1..task.end].concat());
        if snapshot.format_version == 1 {
            let mut values = Values::default();
            for (_, name) in FIELDS {
                values.set(name, task.field(name).to_string());
            }
            let reason = if kind == "blocked" {
                single_line(action.reason.as_deref().ok_or_else(|| key_error("reason"))?, "Blocker")?
            } else {
                String::new()
            };
            values.set("reason", reason);
            content = format::render(&task.title, &values, kind == "done", newline)?;
        }
        add(&mut inserts, section, content);
    }
    if actions.is_empty() {
        return Ok(snapshot.clone());
    }
    let mut output: Vec<String> =
        lines.iter().enumerate().filter(|(i, _)| !removed.contains(i)).map(|(_, l)| l.to_string()).collect();
    for (section, additions) in inserts {
        let position = match find_section(&output, section) {
            Some(p) => p,
            None => {
                if let Some(last) = output.last_mut() {
                    if !last.ends_with(['\n', '\r']) {
                        last.push_str(newline);
                    }
                }
                output.push(newline.to_string());
                output.push(format!("## {section}{newline}"));
                output.len()
            }
        };
        if position > 0 && !output[position - 1].ends_with(['\n', '\r']) {
            output[position - 1].push_str(newline);
        }
        output.splice(position..position, additions);
    }
    let result = output.concat();
    let mut metadata: Vec<String> = splitlines_keepends(&result).iter().map(|s| s.to_string()).collect();
    if metadata.first().is_some_and(|l| strip(l) == "---") {
        for index in 1..metadata.len() {
            if strip(&metadata[index]) == "---" {
                break;
            }
            if metadata[index].starts_with("atualizado:") {
                let ending = if metadata[index].ends_with("\r\n") { "\r\n" } else { "\n" };
                metadata[index] = format!("atualizado: {}{ending}", today_local());
            }
        }
    }
    replace_locked(snapshot, metadata.concat().as_bytes(), root, actions)
}

/// Valida antes de gravar; usa a mesma troca atomica e a mesma protecao contra salvamento concorrente.
pub fn replace(snapshot: &Snapshot, raw: &[u8], root: &StateRoot) -> Result<Snapshot> {
    let _lock = locked(&snapshot.repo, root)?;
    replace_locked(snapshot, raw, root, &[])
}

pub(crate) fn preserve(path: &Path, backup: &Path) {
    // Guarda tambem o inode: um editor ainda pode te-lo aberto para escrita.
    let destination = backup.join(format!("{}.md", disk::uuid4_hex()));
    if fs::rename(path, &destination).is_err() {
        if let Ok(bytes) = fs::read(path) {
            if fs::write(&destination, bytes).is_ok() {
                let _ = fs::set_permissions(&destination, fs::Permissions::from_mode(0o600));
            }
        }
    }
}

/// Com a trava do TODO ja segura.
pub fn replace_locked(snapshot: &Snapshot, raw: &[u8], root: &StateRoot, actions: &[Action]) -> Result<Snapshot> {
    Snapshot::parse(&snapshot.repo, raw)?;
    snapshot.assert_current()?;
    history::prepare(snapshot, raw, root, actions)?;
    let backup = root
        .path()
        .join("todo-backups")
        .join(StateRoot::key_for(&snapshot.repo));
    disk::mkdir_private(&backup).map_err(|e| Error::os(&e, Some(&backup)))?;
    let archived = backup.join(format!("{}.md", snapshot.digest));
    if !archived.exists() {
        fs::write(&archived, &snapshot.raw).map_err(|e| Error::os(&e, Some(&archived)))?;
        let _ = fs::set_permissions(&archived, fs::Permissions::from_mode(0o600));
    }
    let path = snapshot.repo.join("TODO.md");
    let mode = fs::metadata(&path).map_err(|e| Error::os(&e, Some(&path)))?.permissions().mode() & 0o7777;
    let (mut file, temporary) =
        disk::temp_file_beside(&snapshot.repo, ".watchdog-todo-").map_err(|e| Error::os(&e, Some(&snapshot.repo)))?;
    let mut exchanged = false;
    let outcome = (|| -> Result<()> {
        file.write_all(raw).map_err(|e| Error::os(&e, Some(&temporary)))?;
        file.flush().map_err(|e| Error::os(&e, Some(&temporary)))?;
        file.sync_all().map_err(|e| Error::os(&e, Some(&temporary)))?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(mode)).map_err(|e| Error::os(&e, Some(&temporary)))?;
        snapshot.assert_current()?;
        disk::exchange(&temporary, &path).map_err(|e| Error::os(&e, None))?;
        exchanged = true;
        let read = |p: &Path| fs::read(p).map_err(|e| Error::os(&e, Some(p)));
        let displaced = read(&temporary)?;
        if displaced != snapshot.raw {
            // Restaura o salvamento concorrente. Se outro editor salvar durante a
            // restauracao, guarda essa versao mais nova e a restaura.
            let mut expected = raw.to_vec();
            for _ in 0..8 {
                let candidate = read(&temporary)?;
                let saved = backup.join(format!("{}.md", disk::uuid4_hex()));
                fs::write(&saved, &candidate).map_err(|e| Error::os(&e, Some(&saved)))?;
                let _ = fs::set_permissions(&saved, fs::Permissions::from_mode(0o600));
                disk::exchange(&temporary, &path).map_err(|e| Error::os(&e, None))?;
                let displaced = read(&temporary)?;
                if displaced == expected {
                    break;
                }
                expected = candidate;
            }
            return Err(Error(format!(
                "Task list changed during save; competing versions preserved in {}",
                disk::py_path_str(&backup)
            )));
        }
        Ok(())
    })();
    if exchanged && temporary.exists() {
        preserve(&temporary, &backup);
    } else {
        let _ = fs::remove_file(&temporary);
    }
    outcome?;
    let current = Snapshot::read(&snapshot.repo)?;
    history::finish(&current, root)
        .map_err(|e| Error(format!("TODO saved; project history pending recovery: {e}")))?;
    Ok(current)
}
