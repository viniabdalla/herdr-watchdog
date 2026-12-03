//! Shared by the build script and the entry: hash template names and exact bytes
//! in sorted order. Length prefixes keep file boundaries unambiguous.
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use watchdog_base::sha256::sha256_hex;

pub fn digest(directory: &Path) -> io::Result<String> {
    fn collect(directory: &Path, relative: &Path, bytes: &mut Vec<u8>) -> io::Result<()> {
        let mut entries =
            fs::read_dir(directory.join(relative))?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = relative.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                collect(directory, &name, bytes)?;
            } else {
                let raw = fs::read(entry.path())?;
                let name = name.as_os_str().as_bytes();
                bytes.extend_from_slice(&(name.len() as u64).to_be_bytes());
                bytes.extend_from_slice(name);
                bytes.extend_from_slice(&(raw.len() as u64).to_be_bytes());
                bytes.extend_from_slice(&raw);
            }
        }
        Ok(())
    }
    let mut bytes = Vec::new();
    collect(directory, Path::new(""), &mut bytes)?;
    Ok(sha256_hex(&bytes))
}
