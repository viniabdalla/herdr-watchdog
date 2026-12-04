//! Issue #63 criterion 3; leader ruling: service only, no normal Tasks action.
use std::{fs, process::Command};
use watchdog_base::disk::uuid4_hex;
use watchdog_despacho::checkpoint;
#[test]
fn checkpoint_commits_once_locally_refuses_stale_and_never_pushes() {
    let root = std::env::temp_dir().join(format!("watchdog-checkpoint-{}", uuid4_hex()));
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git").arg("-C").arg(&root).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@example.invalid"]);
    git(&["commit", "--allow-empty", "-qm", "base"]);
    // A local bare remote makes any accidental push observable without network.
    let remote = root.join("remote.git");
    assert!(Command::new("git").args(["init", "--bare", "-q"]).arg(&remote).status().unwrap().success());
    git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    fs::write(root.join(".gitignore"), "remote.git/\n").unwrap();
    fs::write(root.join("file with spaces"), "content").unwrap();
    let expected = checkpoint::pending(&root).unwrap().unwrap();
    fs::write(root.join("other"), "new").unwrap();
    assert!(checkpoint::commit(&root, &expected, "checkpoint")
        .unwrap_err()
        .contains("changed after confirmation"));
    assert_eq!(git(&["rev-list", "--count", "HEAD"]), "1");
    let expected = checkpoint::pending(&root).unwrap().unwrap();
    let result = checkpoint::commit(&root, &expected, "checkpoint").unwrap().unwrap();
    assert!(result.created);
    assert_eq!(result.files.len(), 3);
    assert_eq!(git(&["rev-list", "--count", "HEAD"]), "2");
    assert!(checkpoint::pending(&root).unwrap().unwrap().is_empty());
    assert!(!checkpoint::commit(&root, &[], "checkpoint").unwrap().unwrap().created);
    assert!(fs::read_dir(remote.join("refs/heads")).unwrap().next().is_none());
    fs::remove_dir_all(root).unwrap();
}
