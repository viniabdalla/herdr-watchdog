//! Live Progress records, lifecycle events and a panel-owned hint cache.
use std::path::{Path, PathBuf};
use serde_json::{json, Value};
use crate::{disk, process::Process, revision::LoadedRevision};

fn directory(process: &Process) -> PathBuf {
    let root = match process.env.get("XDG_RUNTIME_DIR") {
        Some(runtime) => PathBuf::from(runtime).join("herdr-watchdog"),
        None => PathBuf::from(process.env.get("TMPDIR").unwrap_or("/tmp"))
            .join(format!("herdr-watchdog-{}", unsafe { libc::getuid() })),
    };
    root.join("panel-presence")
}

fn lock_path(process: &Process) -> PathBuf {
    directory(process).parent().unwrap().join("panel-presence.lock")
}

fn presence_lock(process: &Process) -> std::io::Result<disk::FileLock> {
    let path = lock_path(process);
    std::fs::create_dir_all(path.parent().unwrap())?;
    disk::lock_exclusive(&path)
}

fn started(pid: &str) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<_> = stat.rsplit_once(") ")?.1.split_whitespace().collect();
    if fields.first() == Some(&"Z") { return None; }
    fields.get(19).map(|s| s.to_string())
}

pub fn register(process: &Process, repo: &Path, binding: Option<&Path>, loaded: Option<&LoadedRevision>) {
    register_role(process, repo, binding, loaded, "progress");
}

pub fn register_role(process: &Process, repo: &Path, binding: Option<&Path>, loaded: Option<&LoadedRevision>, role: &str) {
    let Ok(_lock) = presence_lock(process) else { return };
    let pid = std::process::id();
    let record = json!({"pid": pid, "started": started(&pid.to_string()),
        "repo": disk::resolve(repo), "binding": binding.map(disk::resolve).map(|p| p.display().to_string()).unwrap_or_default(),
        "role": role, "root": loaded.map(|l| &l.root), "branch": loaded.map(|l| &l.branch), "revision": loaded.map(|l| &l.revision)});
    let _ = disk::write_atomic_at(&directory(process).join(format!("{pid}.json")), &serde_json::to_vec(&record).unwrap());
}

/// Normal exits publish closure; signal handlers only set a flag, never touch files.
pub struct ProgressPresence {
    path: PathBuf,
    lock: PathBuf,
    started: Option<String>,
    stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    signals: Vec<signal_hook::SigId>,
}
impl ProgressPresence {
    pub fn new(process: &Process, repo: &Path, binding: Option<&Path>, loaded: Option<&LoadedRevision>) -> std::io::Result<Self> {
        let pid = std::process::id();
        let mut guard = Self {
            path: directory(process).join(format!("{pid}.json")),
            lock: lock_path(process),
            started: started(&pid.to_string()),
            stopped: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            signals: vec![],
        };
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM, signal_hook::consts::SIGHUP] {
            guard.signals.push(signal_hook::flag::register(signal, guard.stopped.clone())?);
        }
        register(process, repo, binding, loaded);
        Ok(guard)
    }
    pub fn should_exit(&self) -> bool { self.stopped.load(std::sync::atomic::Ordering::Relaxed) }
}
impl Drop for ProgressPresence {
    fn drop(&mut self) {
        let _lock = disk::lock_exclusive(&self.lock).ok();
        let record = _lock.as_ref().and_then(|_| disk::read_regular(&self.path, disk::MAX_READ).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        if record.is_some_and(|r| r["pid"].as_u64() == Some(std::process::id() as u64)
            && r["role"].as_str().unwrap_or("progress") == "progress"
            && r["started"].as_str() == self.started.as_deref()) {
            let _ = std::fs::remove_file(&self.path);
        }
        for signal in self.signals.drain(..) { signal_hook::low_level::unregister(signal); }
    }
}

struct Presence {
    pid: u64,
    started: String,
    revision: Option<String>,
}
fn presence(process: &Process, repo: &Path, binding: Option<&Path>) -> Vec<Presence> {
    let Ok(_lock) = presence_lock(process) else { return vec![] };
    let repo = disk::resolve(repo).display().to_string();
    let binding = binding.map(disk::resolve).map(|p| p.display().to_string()).unwrap_or_default();
    let mut live = vec![];
    for path in disk::directory_entries(&directory(process)) {
        let Some(record) = disk::read_regular(&path, disk::MAX_READ).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
        let Some(pid) = record["pid"].as_u64() else { continue };
        let stamp = record["started"].as_str();
        if stamp.is_none() || started(&pid.to_string()).as_deref() != stamp {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        if record["role"].as_str().unwrap_or("progress") == "progress" && record["repo"].as_str() == Some(repo.as_str()) && record["binding"].as_str() == Some(binding.as_str()) {
            live.push(Presence { pid, started: stamp.unwrap().to_owned(), revision: record["revision"].as_str().map(str::to_owned) });
        }
    }
    live
}
fn hint(records: &[Presence], loaded: Option<&LoadedRevision>) -> &'static str {
    if records.is_empty() { return "Progress fechado"; }
    if loaded.is_none() || records.iter().any(|r| r.revision.as_deref() != loaded.map(|l| l.revision.as_str())) {
        return "Progress em outra versão";
    }
    ""
}
pub fn progress_hint(process: &Process, repo: &Path, binding: Option<&Path>, loaded: Option<&LoadedRevision>) -> &'static str {
    hint(&presence(process, repo, binding), loaded)
}

#[derive(Default)]
struct DirectoryChanges {
    path: Option<PathBuf>,
    stamp: Option<std::time::SystemTime>,
    tried: bool,
    #[cfg(target_os = "linux")]
    fd: Option<std::os::fd::OwnedFd>,
}
impl DirectoryChanges {
    #[cfg(target_os = "linux")]
    fn open(path: &Path) -> Option<std::os::fd::OwnedFd> {
        use std::os::{fd::{FromRawFd, AsRawFd}, unix::ffi::OsStrExt};
        let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 { return None; }
        let fd = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) };
        let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_FROM | libc::IN_MOVED_TO
            | libc::IN_CREATE | libc::IN_DELETE | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF;
        if unsafe { libc::inotify_add_watch(fd.as_raw_fd(), path.as_ptr(), mask) } < 0 { return None; }
        Some(fd)
    }
    fn changed(&mut self, path: &Path) -> bool {
        if self.path.as_deref() != Some(path) {
            self.path = Some(path.to_owned());
            self.stamp = None;
            self.tried = false;
            #[cfg(target_os = "linux")]
            { self.fd = None; }
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            if !self.tried {
                self.tried = true;
                self.fd = Self::open(path);
                if self.fd.is_some() { return true; } // Attach before the first scan.
            }
            if let Some(fd) = &self.fd {
                let fd = fd.as_raw_fd();
                let mut changed = false;
                let mut buffer = [0u8; 4096];
                loop {
                    let size = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len()) };
                    if size < 0 {
                        if std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock { return changed; }
                        self.fd = None;
                        break;
                    }
                    if size == 0 { return changed; }
                    changed = true;
                    let mut offset = 0;
                    while offset + 16 <= size as usize {
                        let mask = u32::from_ne_bytes(buffer[offset+4..offset+8].try_into().unwrap());
                        let len = u32::from_ne_bytes(buffer[offset+12..offset+16].try_into().unwrap()) as usize;
                        if mask & (libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 {
                            self.fd = None;
                            self.tried = false;
                            return true;
                        }
                        offset += 16 + len;
                    }
                }
            }
        }
        let stamp = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
        let changed = self.stamp != stamp;
        self.stamp = stamp; // Capture before scanning; concurrent registration stays visible.
        if changed && stamp.is_some() { self.tried = false; }
        changed
    }
}

/// Recompute on record events/input, with a per-record crash probe every ten seconds.
#[derive(Default)]
pub struct ProgressHint {
    key: Option<(PathBuf, PathBuf, Option<PathBuf>, Option<String>)>,
    changes: DirectoryChanges,
    checked: Option<std::time::Instant>,
    dirty: bool,
    records: Vec<Presence>,
    hint: &'static str,
}
impl ProgressHint {
    pub fn invalidate(&mut self) { self.dirty = true; }

    pub fn read(&mut self, process: &Process, repo: &Path, binding: Option<&Path>, loaded: Option<&LoadedRevision>) -> &'static str {
        let dir = directory(process);
        let key = (dir.clone(), disk::resolve(repo), binding.map(disk::resolve), loaded.map(|l| l.revision.clone()));
        let changed = self.changes.changed(&dir);
        let mut recompute = self.dirty || self.key.as_ref() != Some(&key) || changed;
        if !recompute && !self.records.is_empty()
            && self.checked.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(10)) {
            self.checked = Some(std::time::Instant::now());
            recompute = self.records.iter().any(|r| started(&r.pid.to_string()).as_deref() != Some(r.started.as_str()));
        }
        if recompute {
            self.records = presence(process, repo, binding);
            self.hint = hint(&self.records, loaded);
            self.key = Some(key);
            self.checked = Some(std::time::Instant::now());
            self.dirty = false;
        }
        self.hint
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dead_presence_is_removed_and_live_presence_is_preserved() {
        // #94 FIX2 Change 2 / Acceptance: Python and Rust share the liveness protocol.
        let root = std::env::temp_dir().join(format!("presence-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let process = Process {
            env: crate::env::Env::new(std::collections::HashMap::from([
                ("XDG_RUNTIME_DIR".into(), root.display().to_string())
            ]), root.clone(), false),
            prog: "test".into(), exe: None, root: None, python: "python3".into(),
        };
        register(&process, &root, None, None);
        let dir = directory(&process);
        let own = dir.join(format!("{}.json", std::process::id()));
        let original = std::fs::read(&own).unwrap();
        let gone = dir.join("gone.json");
        let reused = dir.join("reused.json");
        std::fs::write(&gone, json!({"pid":999999999u64,"started":"1"}).to_string()).unwrap();
        std::fs::write(&reused, json!({"pid":std::process::id(),"started":"wrong"}).to_string()).unwrap();
        progress_hint(&process, &root, None, None);
        assert!(!gone.exists());
        assert!(!reused.exists());
        assert_eq!(std::fs::read(&own).unwrap(), original);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod event_tests {
    use super::*;
    #[test]
    fn progress_guard_publishes_open_and_closed_events_and_idle_reads_reuse_records() {
        // #94 leader update: lifecycle events replace polling; unchanged refreshes do not scan.
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("presence-events-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let process = Process {
            env: crate::env::Env::new(std::collections::HashMap::from([
                ("XDG_RUNTIME_DIR".into(), root.display().to_string())
            ]), root.clone(), false),
            prog: "test".into(), exe: None, root: None, python: "python3".into(),
        };
        let mut hint = ProgressHint::default();
        assert_eq!(hint.read(&process, &root, None, None), "Progress fechado");
        let presence = ProgressPresence::new(&process, &root, None, None).unwrap();
        assert_eq!(hint.read(&process, &root, None, None), "Progress em outra versão");
        let dir = directory(&process);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        let answers: Vec<_> = (0..20).map(|_| hint.read(&process, &root, None, None)).collect();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(answers.iter().all(|answer| *answer == "Progress em outra versão"));
        drop(presence);
        assert_eq!(hint.read(&process, &root, None, None), "Progress fechado");
        std::fs::remove_dir_all(root).unwrap();
    }
}
