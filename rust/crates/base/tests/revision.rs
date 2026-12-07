//! #88 L21–25: the captured revision stays fixed; only its checkout branch tip refreshes.
use std::path::Path;
use watchdog_base::{git::git, revision::LoadedRevision};

fn commit(repo: &Path, message: &str) {
    git(repo, &["-c", "user.name=Test", "-c", "user.email=test@example.invalid",
        "commit", "--allow-empty", "-qm", message]).unwrap();
}

#[test]
fn main_and_dev_count_only_their_own_branch_since_start() {
    let repo = std::env::temp_dir().join(format!("watchdog-revision-{}", std::process::id()));
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]).unwrap();
    commit(&repo, "base");
    let loaded = LoadedRevision::capture(&repo).unwrap();
    assert_eq!(loaded.status(), Some(("main", 0)));
    commit(&repo, "next");
    assert_eq!(loaded.status(), Some(("main", 1)));
    git(&repo, &["checkout", "-qb", "feature"]).unwrap();
    let dev = LoadedRevision::capture(&repo).unwrap();
    commit(&repo, "dev one");
    commit(&repo, "dev two");
    assert_eq!(dev.status(), Some(("dev", 2)));
    assert_eq!(loaded.status(), Some(("main", 1)));
    git(&repo, &["reset", "--hard", "HEAD~1"]).unwrap();
    assert_eq!(dev.status(), Some(("dev", 1)));
    git(&repo, &["reset", "--hard", "HEAD~2"]).unwrap();
    assert_eq!(dev.status(), None); // L22: never claim current after a rewind.
    std::fs::remove_dir_all(repo).unwrap();
}

#[test]
fn subdirectories_follow_the_parent_checkouts_ref_changes() {
    // #94 round 3 item 2: caching preserves Git's existing parent-checkout discovery.
    let repo = std::env::temp_dir().join(format!("watchdog-revision-nested-{}", std::process::id()));
    let nested = repo.join("src");
    std::fs::create_dir_all(&nested).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]).unwrap();
    commit(&repo, "base");
    let loaded = LoadedRevision::capture(&nested).unwrap();
    assert_eq!(loaded.status(), Some(("main", 0)));
    commit(&repo, "next");
    assert_eq!(loaded.status(), Some(("main", 1)));
    std::fs::remove_dir_all(repo).unwrap();
}
