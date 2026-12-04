//! The code revision loaded by a panel, independent of the project it displays.
//! Capture once at startup; the original checkout branch alone is reread.
use std::path::{Path, PathBuf};
use crate::git::git;

#[derive(Clone, Debug)]
pub struct LoadedRevision {
    pub root: PathBuf,
    pub branch: String,
    pub revision: String,
    pub channel: &'static str,
}

impl LoadedRevision {
    pub fn capture(root: &Path) -> Option<Self> {
        let branch = git(root, &["symbolic-ref", "-q", "HEAD"]).ok()?;
        let revision = git(root, &["rev-parse", "--verify", "HEAD"]).ok()?;
        let channel = if branch == "refs/heads/main" { "main" } else { "dev" };
        Some(Self { root: root.into(), branch, revision, channel })
    }

    pub fn status(&self) -> Option<(&'static str, u64)> {
        let tip = git(&self.root, &["rev-parse", "--verify", &self.branch]).ok()?;
        if tip == self.revision {
            return Some((self.channel, 0));
        }
        git(&self.root, &["merge-base", "--is-ancestor", &self.revision, &tip]).ok()?;
        let count = git(&self.root, &["rev-list", "--count", &format!("{}..{tip}", self.revision)]).ok()?.parse().ok()?;
        Some((self.channel, count))
    }
}
