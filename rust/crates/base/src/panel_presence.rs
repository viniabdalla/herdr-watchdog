//! Loaded revisions of live Progress processes; interoperable with Python panels.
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
    let pid = std::process::id();
    let record = json!({"pid": pid, "started": started(&pid.to_string()),
        "repo": disk::resolve(repo), "binding": binding.map(disk::resolve).map(|p| p.display().to_string()).unwrap_or_default(),
        "role": role, "root": loaded.map(|l| &l.root), "branch": loaded.map(|l| &l.branch), "revision": loaded.map(|l| &l.revision)});
    let _ = disk::write_atomic_at(&directory(process).join(format!("{pid}.json")), &serde_json::to_vec(&record).unwrap());
}

fn option<'a>(argv: &'a [String], name: &str) -> Option<&'a str> {
    for (i, arg) in argv.iter().enumerate() {
        if arg == name { return argv.get(i + 1).map(String::as_str); }
        if let Some(value) = arg.strip_prefix(&format!("{name}=")) { return Some(value); }
    }
    None
}

pub fn progress_hint(process: &Process, repo: &Path, binding: Option<&Path>, loaded: Option<&LoadedRevision>) -> &'static str {
    let repo = disk::resolve(repo).display().to_string();
    let binding = binding.map(disk::resolve).map(|p| p.display().to_string()).unwrap_or_default();
    let mut live = std::collections::HashMap::new();
    let mut revisions: Vec<Option<String>> = vec![];
    for path in disk::directory_entries(&directory(process)) {
        let Some(record) = disk::read_regular(&path, disk::MAX_READ).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
        let Some(pid) = record["pid"].as_u64() else { continue };
        let Some(stamp) = record["started"].as_str() else { continue };
        if started(&pid.to_string()).as_deref() != Some(stamp) { continue; }
        if record["role"].as_str().unwrap_or("progress") == "progress" && record["repo"].as_str() == Some(repo.as_str()) && record["binding"].as_str() == Some(binding.as_str()) {
            revisions.push(record["revision"].as_str().map(str::to_owned));
        }
        live.insert(pid, ());
    }
    // Pre-protocol panels are open, with an unknown (therefore different) revision.
    for path in disk::directory_entries(Path::new("/proc")) {
        let Some(pid) = path.file_name().and_then(|s| s.to_str()).and_then(|s| s.parse::<u64>().ok()) else { continue };
        if live.contains_key(&pid) { continue; }
        let Ok(bytes) = std::fs::read(path.join("cmdline")) else { continue };
        let argv: Vec<_> = String::from_utf8_lossy(&bytes).trim_end_matches('\0').split('\0').map(str::to_owned).collect();
        let panel = argv.windows(2).any(|w| w[0] == "panel" && w[1] == "progress");
        let preview = argv.windows(2).any(|w| Path::new(&w[0]).file_name().and_then(|n| n.to_str()) == Some("watchdog-preview.py") && w[1] == "progress");
        if !(panel || preview) || started(&pid.to_string()).is_none() { continue; }
        let resolve = |s: &str| disk::resolve(&path.join("cwd").join(s)).display().to_string();
        let file = option(&argv, "--binding-file");
        let matches = if !binding.is_empty() {
            file.map(resolve).as_deref() == Some(binding.as_str())
        } else {
            file.is_none() && option(&argv, "--repo").map(resolve).as_deref() == Some(repo.as_str())
        };
        if matches { revisions.push(None); }
    }
    if revisions.is_empty() { return "Progress fechado"; }
    if loaded.is_none() || revisions.iter().any(|r| r.as_deref() != loaded.map(|l| l.revision.as_str())) {
        return "Progress em outra versão";
    }
    ""
}
