//! The code revision loaded by a panel, independent of the project it displays.
//! Capture once at startup; the original checkout branch alone is reread.
use std::path::{Path, PathBuf};
use crate::git::git;
use std::os::unix::fs::MetadataExt;

#[derive(Clone, Debug)]
pub struct LoadedRevision {
    pub root: PathBuf,
    pub branch: String,
    pub revision: String,
    pub channel: &'static str,
    cache: std::sync::Arc<std::sync::Mutex<StatusCache>>,
}

type Stamp = Option<(u64, u64, std::time::SystemTime, u64, u32)>;
#[derive(Default, Debug)]
struct StatusCache {
    paths: Vec<PathBuf>,
    stamp: Option<Vec<Stamp>>,
    value: Option<(&'static str, u64)>,
}
fn stamp(path: &Path) -> Stamp {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.dev(), metadata.ino(), metadata.modified().ok()?, metadata.len(), metadata.mode()))
}

impl LoadedRevision {
    pub fn capture(root: &Path) -> Option<Self> {
        let branch = git(root, &["symbolic-ref", "-q", "HEAD"]).ok()?;
        let revision = git(root, &["rev-parse", "--verify", "HEAD"]).ok()?;
        let channel = if branch == "refs/heads/main" { "main" } else { "dev" };
        Some(Self { root: root.into(), branch, revision, channel, cache: Default::default() })
    }

    pub fn invalidate(&self) {
        if let Ok(mut cache) = self.cache.lock() { cache.stamp = None; }
    }

    fn ref_paths(&self) -> Option<Vec<PathBuf>> {
        let marker = self.root.ancestors().map(|root| root.join(".git"))
            .find(|marker| marker.exists()).unwrap_or_else(|| self.root.join(".git"));
        let mut gitdir = marker.clone();
        let mut paths = vec![];
        if marker.is_file() {
            let text = std::fs::read_to_string(&marker).ok()?;
            gitdir = marker.parent()?.join(text.trim().strip_prefix("gitdir: ")?);
            paths.push(marker);
        }
        let link = gitdir.join("commondir");
        let common = if link.is_file() {
            gitdir.join(std::fs::read_to_string(&link).ok()?.trim())
        } else { gitdir.clone() };
        paths.push(link);
        for path in [gitdir.join("HEAD"), gitdir.join(&self.branch), common.join(&self.branch),
                     common.join("packed-refs"), common.join("shallow")] {
            if !paths.contains(&path) { paths.push(path); }
        }
        Some(paths)
    }

    fn status_with(&self, compute: impl FnOnce() -> Option<(&'static str, u64)>) -> Option<(&'static str, u64)> {
        let mut cache = self.cache.lock().ok()?;
        if !cache.paths.is_empty() {
            let current: Vec<_> = cache.paths.iter().map(|p| stamp(p)).collect();
            if cache.stamp.as_ref() == Some(&current) { return cache.value; }
        }
        cache.paths = self.ref_paths()?;
        cache.stamp = Some(cache.paths.iter().map(|p| stamp(p)).collect());
        cache.value = compute();
        cache.value
    }

    pub fn status(&self) -> Option<(&'static str, u64)> {
        self.status_with(|| self.compute_status())
    }

    fn compute_status(&self) -> Option<(&'static str, u64)> {
        let tip = git(&self.root, &["rev-parse", "--verify", &self.branch]).ok()?;
        if tip == self.revision {
            return Some((self.channel, 0));
        }
        git(&self.root, &["merge-base", "--is-ancestor", &self.revision, &tip]).ok()?;
        let count = git(&self.root, &["rev-list", "--count", &format!("{}..{tip}", self.revision)]).ok()?.parse().ok()?;
        Some((self.channel, count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_badge_only_recomputes_on_ref_change_or_input() {
        // #94 round 3 item 2: no git computation during twenty unchanged badge refreshes.
        let root = std::env::temp_dir().join(format!("revision-idle-{}", std::process::id()));
        let refs = root.join(".git/refs/heads");
        std::fs::create_dir_all(&refs).unwrap();
        std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/dev\n").unwrap();
        std::fs::write(refs.join("dev"), "first\n").unwrap();
        let loaded = LoadedRevision { root: root.clone(), branch: "refs/heads/dev".into(),
            revision: "first".into(), channel: "dev", cache: Default::default() };
        let mut checks = 0;
        for _ in 0..20 {
            assert_eq!(loaded.status_with(|| { checks += 1; Some(("dev", 0)) }), Some(("dev", 0)));
        }
        assert_eq!(checks, 1);
        std::fs::write(refs.join("dev"), "next revision\n").unwrap();
        assert_eq!(loaded.status_with(|| { checks += 1; Some(("dev", 1)) }), Some(("dev", 1)));
        assert_eq!(checks, 2);
        loaded.invalidate();
        loaded.status_with(|| { checks += 1; Some(("dev", 1)) });
        assert_eq!(checks, 3);
        std::fs::remove_dir_all(root).unwrap();
    }
}
