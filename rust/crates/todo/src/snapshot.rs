//! Foto do TODO.md: tarefas, secao, estado e identidade, mais a regra de que
//! nenhuma edicao parte de uma foto velha.
use crate::format::{self, MigrationRecord, Values};
use crate::{Error, Result};
use std::path::{Path, PathBuf};
use watchdog_base::disk::{self, StateRoot};
use watchdog_base::pytext::{decode_utf8, is_space, is_printable, plain, rstrip, splitlines_keepends, strip};
use watchdog_base::sha256::sha256_hex;

pub const SECTIONS: [&str; 4] = ["In progress", "Next", "Blocked", "Done"];

pub fn alias(plain_heading: &str) -> Option<&'static str> {
    Some(match plain_heading {
        "in progress" | "em andamento" => "In progress",
        "next" | "proximo" => "Next",
        "blocked" | "bloqueado" => "Blocked",
        "done" | "feito" => "Done",
        "triagem" | "triage" => "Triage",
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub section: &'static str,
    pub text: String,
    pub done: bool,
    pub start: usize,
    pub end: usize,
    pub title: String,
    pub summary: String,
    pub execution: String,
    pub acceptance: String,
    pub origin: String,
    pub reference: String,
    pub reason: String,
    pub historical: bool,
}

impl Task {
    /// Campo pelo nome interno (`summary`, `origin`...); `id` devolve a identidade.
    pub fn field(&self, name: &str) -> &str {
        match name {
            "id" => &self.id,
            "summary" => &self.summary,
            "execution" => &self.execution,
            "acceptance" => &self.acceptance,
            "origin" => &self.origin,
            "reference" => &self.reference,
            "reason" => &self.reason,
            _ => "",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub repo: PathBuf,
    pub raw: Vec<u8>,
    pub digest: String,
    pub tasks: Vec<Task>,
    pub triage: Vec<Task>,
    pub format_version: u8,
    pub migrations: Vec<MigrationRecord>,
}

/// `^(\s*[-*] )\[([ xX])\] (.+?)\s*$` -> (caractere da caixa, titulo).
pub fn task_match(line: &str) -> Option<(char, &str)> {
    let rest = line.trim_start_matches(is_space);
    let rest = rest.strip_prefix(['-', '*'])?.strip_prefix(' ')?.strip_prefix('[')?;
    let mut chars = rest.chars();
    let mark = chars.next().filter(|c| matches!(c, ' ' | 'x' | 'X'))?;
    let rest = chars.as_str().strip_prefix("] ")?;
    let body = rstrip(rest);
    if !body.is_empty() {
        return Some((mark, body));
    }
    // So espacos depois do "] ": o titulo e o primeiro caractere, se nao for a quebra de linha.
    let first = rest.chars().next().filter(|c| *c != '\n')?;
    Some((mark, &rest[..first.len_utf8()]))
}

/// `^\s*(`{3,}|~{3,})(.*)$` -> (cerca, resto).
pub(crate) fn fence_match(line: &str) -> Option<(String, &str)> {
    let rest = line.trim_start_matches(is_space);
    let c = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = rest.chars().take_while(|x| *x == c).count();
    if n < 3 {
        return None;
    }
    Some((c.to_string().repeat(n), &rest[n..]))
}

fn read_raw(repo: &Path) -> Result<Vec<u8>> {
    let path = repo.join("TODO.md");
    if disk::is_symlink(&path) {
        return Err(Error::new("TODO.md is a symlink; edit the real project file instead"));
    }
    disk::read_regular(&path, disk::MAX_READ).map_err(|e| Error::os(&e, Some(&path)))
}

/// Read-only panel cache; mutations continue to validate the current bytes.
#[derive(Default)]
pub struct SnapshotReader {
    cached: Option<(PathBuf, std::time::SystemTime, u64, Snapshot)>,
}
impl SnapshotReader {
    pub fn read(&mut self, repo: &Path) -> Result<&Snapshot> {
        let repo = disk::resolve(repo);
        let path = repo.join("TODO.md");
        let metadata = std::fs::symlink_metadata(&path).map_err(|e| Error::os(&e, Some(&path)))?;
        if metadata.file_type().is_symlink() {
            return Err(Error::new("TODO.md is a symlink; edit the real project file instead"));
        }
        let modified = metadata.modified().map_err(|e| Error::os(&e, Some(&path)))?;
        let size = metadata.len();
        if self.cached.as_ref().is_none_or(|(p, m, n, _)| p != &repo || *m != modified || *n != size) {
            let snapshot = Snapshot::read(&repo)?;
            self.cached = Some((repo, modified, size, snapshot));
        }
        Ok(&self.cached.as_ref().unwrap().3)
    }
}

impl Snapshot {
    pub fn read(repo: &Path) -> Result<Snapshot> {
        let repo = disk::resolve(repo);
        Snapshot::parse(&repo, &read_raw(&repo)?)
    }

    pub fn parse(repo: &Path, raw: &[u8]) -> Result<Snapshot> {
        let repo = disk::resolve(repo);
        let text = decode_utf8(raw).map_err(Error)?;
        let lines = splitlines_keepends(text);
        let version = format::version(&lines)?;
        let mut tasks: Vec<Task> = Vec::new();
        let mut section: Option<&'static str> = None;
        let mut fence: Option<String> = None;
        let mut skip = 0;
        let mut historical = false;
        let mut migrations = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let line = *line;
            if index < skip {
                continue;
            }
            if version == 1 && fence.is_none() && matches!(strip(line), format::HISTORY_BEGIN | format::HISTORY_END) {
                let begin = strip(line) == format::HISTORY_BEGIN;
                if begin == historical || (begin && section != Some("Done")) {
                    return format::error(index + 1, "delimitador de histórico fora de Feito ou sem par");
                }
                historical = begin;
                continue;
            }
            if version == 1 && fence.is_none() && line.starts_with(format::MIGRATION_PREFIX) {
                if !rstrip(line).ends_with(" -->") || historical {
                    return format::error(index + 1, "metadados de migração inválidos");
                }
                migrations.push(format::migration_record(rstrip(line), index + 1)?);
            }
            // Atencao: o Python segue adiante depois de ler a migracao (nao ha `continue`).
            if let Some((token, rest)) = fence_match(line) {
                match &fence {
                    None => fence = Some(token),
                    Some(open) => {
                        if token.starts_with(open.chars().next().unwrap())
                            && token.len() >= open.len()
                            && strip(rest).is_empty()
                        {
                            fence = None;
                        }
                    }
                }
                continue;
            }
            if fence.is_some() {
                continue;
            }
            if let Some(heading) = line.strip_prefix("## ") {
                if historical {
                    return format::error(index + 1, "seção dentro do histórico delimitado");
                }
                section = alias(&plain(strip(heading)));
            }
            let matched = task_match(line);
            if version == 1 && matched.is_some() && section.is_none() {
                return format::error(index + 1, "tarefa fora de seção de estado conhecida");
            }
            let (Some((mark, title)), Some(section)) = (matched, section) else { continue };
            if version == 1 && !historical && !(line.starts_with("- [") || line.starts_with("* [")) {
                return format::error(index + 1, "tarefa deve começar sem recuo");
            }
            let mut end = index + 1;
            if version == 1 && !historical {
                while end < lines.len() && (strip(lines[end]).is_empty() || lines[end].starts_with([' ', '\t'])) {
                    end += 1;
                }
                while end > index + 1 && strip(lines[end - 1]).is_empty() {
                    end -= 1;
                }
                skip = end;
            } else {
                while end < lines.len()
                    && !strip(lines[end]).is_empty()
                    && lines[end].chars().next().is_some_and(is_space)
                    && task_match(lines[end]).is_none()
                {
                    end += 1;
                }
            }
            let mut text = title.to_string();
            for s in &lines[index + 1..end] {
                text.push(' ');
                text.push_str(strip(s));
            }
            let mut key = sha256_hex(format!("{index}\0{}", lines[index..end].concat()).as_bytes());
            let checked = mark.eq_ignore_ascii_case(&'x');
            let mut values = Values::default();
            if version == 1 && !historical {
                if strip(title).is_empty() || title.chars().count() > 500 || title.chars().any(|c| !is_printable(c)) {
                    return format::error(index + 1, "título deve ter de 1 a 500 caracteres imprimíveis");
                }
                values = format::fields(&lines, index, end)?;
                text = format!("{title}\n{}", lines[index + 1..end].concat().trim_end_matches(['\r', '\n']));
                key = values.get("id").to_string();
                if tasks.iter().any(|t| t.id == key) {
                    return format::error(index + 1, &format!("ID duplicado: {key}"));
                }
                if checked != (section == "Done") {
                    return format::error(index + 1, "checkbox e estado da tarefa são incompatíveis");
                }
            } else if historical {
                if !checked {
                    return format::error(index + 1, "histórico deve conter somente tarefas concluídas");
                }
                key = format!("history:{key}");
            }
            tasks.push(Task {
                id: key,
                section,
                text,
                done: checked || section == "Done",
                start: index,
                end,
                title: title.to_string(),
                summary: values.get("summary").to_string(),
                execution: values.get("execution").to_string(),
                acceptance: values.get("acceptance").to_string(),
                origin: values.get("origin").to_string(),
                reference: values.get("reference").to_string(),
                reason: values.get("reason").to_string(),
                historical,
            });
        }
        if historical {
            return format::error(lines.len(), "histórico sem delimitador final");
        }
        if version == 1 && fence.is_some() {
            return format::error(lines.len(), "bloco de código sem fechamento");
        }
        let retired: Vec<&String> =
            migrations.iter().filter(|r: &&MigrationRecord| r.kind == "identity").flat_map(|r| r.ids.iter().map(|(o, _)| o)).collect();
        if tasks.iter().any(|t| retired.contains(&&t.id)) {
            return format::error(1, "ID aposentado reutilizado; revisar mudança de identidade explícita");
        }
        let (triage, tasks) = tasks.into_iter().partition(|task| task.section == "Triage");
        Ok(Snapshot { repo, raw: raw.to_vec(), digest: sha256_hex(raw), tasks, triage, format_version: version, migrations })
    }

    pub fn selected(&self, ids: &[String]) -> Result<Vec<&Task>> {
        let wanted: std::collections::HashSet<&String> = ids.iter().collect();
        let chosen: Vec<&Task> = self.tasks.iter().filter(|t| wanted.contains(&t.id)).collect();
        if chosen.len() != wanted.len() || chosen.iter().any(|t| t.done) || chosen.is_empty() {
            return Err(Error::new("Selection is empty, completed or no longer matches the task list"));
        }
        Ok(chosen)
    }

    /// Le o arquivo de novo e recusa se mudou desde a foto.
    pub fn assert_current(&self) -> Result<Snapshot> {
        // Validate bytes on every edit/observation without parsing identical content.
        if sha256_hex(&read_raw(&self.repo)?) != self.digest {
            return Err(Error::new("Task list changed; review and select the tasks again"));
        }
        Ok(self.clone())
    }

    pub fn text(&self) -> &str {
        decode_utf8(&self.raw).unwrap_or("")
    }

    /// Human-declared summary, including the legacy indented Resumo field.
    /// Never falls back to execution/acceptance text (Python task_summary).
    pub fn human_summary(&self, task: &Task) -> String {
        if !task.summary.is_empty() { return task.summary.clone(); }
        for line in self.text().lines().skip(task.start + 1).take(task.end.saturating_sub(task.start + 1)) {
            if let Some(summary) = line.trim().strip_prefix("Resumo:") {
                let summary = summary.trim();
                return if summary.is_empty() { "Resumo ainda não informado.".into() } else { summary.into() };
            }
        }
        if task.done { "Conclusão registrada no histórico.".into() } else { "Resumo ainda não informado.".into() }
    }

    pub fn retired_ids(&self) -> Vec<&String> {
        self.migrations.iter().filter(|r| r.kind == "identity").flat_map(|r| r.ids.iter().map(|(o, _)| o)).collect()
    }
}

/// `single_line()` do Python.
pub fn single_line(value: &str, label: &str) -> Result<String> {
    if strip(value).is_empty() || value.chars().count() > 500 {
        return Err(Error(format!("{label} text is empty or too long")));
    }
    if value.chars().any(|c| !is_printable(c)) {
        return Err(Error(format!("{label} must be a single line of printable text")));
    }
    Ok(strip(value).to_string())
}

/// Trava por projeto: uma por caminho de projeto na pasta de estado.
pub struct Locked {
    _lock: disk::FileLock,
}

pub fn locked(repo: &Path, root: &StateRoot) -> Result<Locked> {
    disk::mkdir_private(root.path()).map_err(|e| Error::os(&e, Some(root.path())))?;
    let path = root.join(format!("todo-{}.lock", StateRoot::key_for(repo))).map_err(|e| Error::os(&e, None))?;
    Ok(Locked { _lock: disk::lock_exclusive(&path).map_err(|e| Error::os(&e, Some(&path)))? })
}

#[cfg(test)]
mod panel_cache_tests {
    use super::*;
    #[test]
    fn unchanged_panel_reads_reuse_snapshot_and_changes_are_visible() {
        // #94 FIX2 Change 4: panels only parse again when mtime/size changes.
        let root = std::env::temp_dir().join(format!("todo-panel-cache-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("TODO.md");
        std::fs::write(&path, "## Next\n- [ ] First\n").unwrap();
        let mut reader = SnapshotReader::default();
        assert_eq!(reader.read(&root).unwrap().tasks[0].title, "First");
        // An unchanged mtime and size must avoid reading/parsing the bytes again.
        let metadata = std::fs::metadata(&path).unwrap();
        let modified = metadata.modified().unwrap();
        std::fs::write(&path, vec![0xff; metadata.len() as usize]).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(modified)).unwrap();
        for _ in 0..20 {
            assert_eq!(reader.read(&root).unwrap().tasks[0].title, "First");
        }
        std::fs::write(&path, "## Done\n- [x] Second\n").unwrap();
        assert!(reader.read(&root).unwrap().tasks[0].done);
        std::fs::remove_file(&path).unwrap();
        assert!(reader.read(&root).is_err());
        std::os::unix::fs::symlink(root.join("missing"), &path).unwrap();
        assert!(reader.read(&root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
