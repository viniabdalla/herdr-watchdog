//! Onde estao o Left Undone e o estado dele, a partir do ambiente ja interpretado na entrada.
use crate::pathx;
use std::path::{Path, PathBuf};
use watchdog_base::env::Env;

pub fn lu_roots(env: &Env, ctx_home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![];
    if let Some(root) = env.get("WATCHDOG_LEFT_UNDONE_ROOT") {
        roots.push(pathx::expanduser(Path::new(root), ctx_home));
    }
    if let Some(exe) = env.which("left-undone") {
        let real = pathx::resolve(&exe);
        roots.extend(real.ancestors().skip(1).map(Path::to_path_buf));
    }
    roots
}

pub fn lu_state(env: &Env, home: &Path) -> PathBuf {
    if let Some(dir) = env.get("LEFT_UNDONE_STATE_DIR") {
        return PathBuf::from(dir);
    }
    let state = env.get("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/state"));
    state.join("left-undone-herdr")
}
