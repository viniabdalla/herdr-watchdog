//! `Path.expanduser()` do Python; `resolve` e o da Base.
use std::path::{Path, PathBuf};

pub fn expanduser(path: &Path, home: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if text == "~" {
        home.to_path_buf()
    } else if let Some(rest) = text.strip_prefix("~/") {
        home.join(rest)
    } else {
        path.to_path_buf()
    }
}

/// `Path.resolve()`: uma so implementacao, a da Base.
pub use watchdog_base::disk::resolve;
