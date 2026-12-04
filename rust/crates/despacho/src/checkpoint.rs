//! Confirm exactly the displayed file list in one local commit; never push.
//! Service only: the normal Tasks UI has no checkpoint action (issue #63).
use std::path::Path;
use watchdog_base::{disk, git};
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub code: String,
    pub path: String,
}
#[derive(Debug)]
pub struct Saved {
    pub sha: String,
    pub files: Vec<String>,
    pub created: bool,
    pub parent: Option<String>,
}
pub fn pending(repo: &Path) -> Result<Option<Vec<Change>>, String> {
    if git::git(repo, &["rev-parse", "--show-toplevel"]).ok().as_deref() != Some(disk::resolve(repo).to_string_lossy().as_ref()) {
        return Ok(None);
    }
    // Porcelain has significant leading spaces. Base's raw Git operation preserves them.
    let raw = git::git_raw(repo, &["status", "--porcelain=v1", "-z", "--untracked-files=all"])?;
    let text = String::from_utf8_lossy(&raw);
    let mut parts = text.split('\0');
    let mut changes = vec![];
    while let Some(item) = parts.next() {
        if item.len() < 3 {
            continue;
        }
        let code = &item[..2];
        changes.push(Change {
            code: code.into(),
            path: item[3..].into(),
        });
        if code.starts_with(['R', 'C']) {
            parts.next();
        }
    }
    Ok(Some(changes))
}
pub fn describe(changes: &[Change]) -> Vec<String> {
    changes
        .iter()
        .map(|c| {
            let key = if c.code == "??" {
                '?'
            } else if c.code.contains('U') {
                'U'
            } else {
                c.code.chars().find(|c| *c != ' ').unwrap_or(' ')
            };
            let label = match key {
                'M' => "Modified",
                'A' => "Added",
                'D' => "Deleted",
                'R' => "Renamed",
                'C' => "Copied",
                'T' => "Type changed",
                'U' => "Conflict",
                '?' => "New",
                _ => "Changed",
            };
            format!("{label}: {}", c.path)
        })
        .collect()
}
pub fn commit(repo: &Path, expected: &[Change], message: &str) -> Result<Option<Saved>, String> {
    let Some(current) = pending(repo)? else { return Ok(None) };
    if current != expected {
        return Err("Project files changed after confirmation; review the checkpoint again".into());
    }
    let head = git::git(repo, &["rev-parse", "HEAD"])?;
    if current.is_empty() {
        return Ok(Some(Saved {
            sha: head,
            files: vec![],
            created: false,
            parent: None,
        }));
    }
    let conflicts: Vec<_> = current
        .iter()
        .filter(|c| c.code.contains('U') || matches!(c.code.as_str(), "AA" | "DD"))
        .map(|c| c.path.as_str())
        .collect();
    if !conflicts.is_empty() {
        return Err(format!("Resolve merge conflicts first: {}", conflicts.join(", ")));
    }
    git::git(repo, &["add", "-A", "--", "."])?;
    git::git(repo, &["commit", "-q", "-m", message])?;
    let sha = git::git(repo, &["rev-parse", "HEAD"])?;
    if pending(repo)?.is_some_and(|c| !c.is_empty()) {
        return Err(format!("Checkpoint {} was created, but new changes appeared meanwhile", &sha[..8]));
    }
    Ok(Some(Saved {
        sha,
        files: current.into_iter().map(|c| c.path).collect(),
        created: true,
        parent: Some(head),
    }))
}
