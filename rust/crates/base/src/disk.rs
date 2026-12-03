//! Disco do Watchdog (DRAWERS.md, Base): leitura limitada de arquivo regular,
//! gravacao atomica na pasta de estado, trava `flock` igual a do Python e troca
//! atomica de arquivo do projeto.
//!
//! Nunca faz: gravar fora da pasta de estado ([`StateRoot`] recusa caminhos que
//! escapam dela) ou fora do arquivo de projeto que o chamador mandou trocar
//! ([`replace_via_exchange`]); nao sabe o que e TODO.
use crate::pytext;
use crate::sha256::sha256_hex;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Component, Path, PathBuf};

/// Limite de leitura de arquivos de projeto e de estado (16 MiB).
pub const MAX_READ: u64 = 16 * 1024 * 1024;

/// Texto de um `OSError` do Python: `[Errno 2] No such file or directory: 'caminho'`.
pub fn os_error_message(error: &io::Error, path: Option<&Path>) -> String {
    match error.raw_os_error() {
        Some(code) => {
            let text = unsafe { CStr::from_ptr(libc::strerror(code)) }.to_string_lossy().into_owned();
            match path {
                Some(p) => format!("[Errno {code}] {text}: {}", pytext::repr(&p.to_string_lossy())),
                None => format!("[Errno {code}] {text}"),
            }
        }
        None => error.to_string(),
    }
}

/// `str(Path(p))`: separadores duplicados e `.` somem, como no `pathlib`.
pub fn py_path_str(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let absolute = raw.starts_with('/');
    let double = raw.starts_with("//") && !raw.starts_with("///");
    let parts: Vec<&str> = raw.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    let joined = parts.join("/");
    if absolute {
        format!("{}{}", if double { "//" } else { "/" }, joined)
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

/// `Path(p).resolve()` nao estrito: absolutiza, resolve links do trecho que existe.
pub fn resolve(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut done = PathBuf::from("/");
    let mut pending: Vec<OsString> = absolute
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_os_string()),
            Component::ParentDir => Some(OsString::from("..")),
            _ => None,
        })
        .collect();
    pending.reverse();
    let mut hops = 0;
    while let Some(part) = pending.pop() {
        if part == ".." {
            done.pop();
            continue;
        }
        let next = done.join(&part);
        match fs::symlink_metadata(&next) {
            Ok(meta) if meta.file_type().is_symlink() && hops < 40 => {
                hops += 1;
                if let Ok(target) = fs::read_link(&next) {
                    if target.is_absolute() {
                        done = PathBuf::from("/");
                    }
                    for c in target.components().rev() {
                        match c {
                            Component::Normal(n) => pending.push(n.to_os_string()),
                            Component::ParentDir => pending.push("..".into()),
                            _ => {}
                        }
                    }
                    continue;
                }
                done = next;
            }
            _ => done = next,
        }
    }
    done
}

pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

/// Le um arquivo regular ate `max` bytes. Diretorio, FIFO ou excesso viram erro
/// (o Python lia qualquer coisa, sem limite; aqui um arquivo gigante ou um FIFO
/// nao trava o Watchdog).
pub fn read_regular(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let mut file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(path)?;
    let meta = file.metadata()?;
    if meta.is_dir() {
        return Err(io::Error::from_raw_os_error(libc::EISDIR));
    }
    if !meta.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file"));
    }
    if meta.len() > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("file larger than {max} bytes")));
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    (&mut file).take(max + 1).read_to_end(&mut data)?;
    if data.len() as u64 > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("file larger than {max} bytes")));
    }
    Ok(data)
}

/// Por que a leitura de arquivo de projeto foi recusada (`read_regular` do Python:
/// `O_NOFOLLOW`, arquivo regular com um unico link, limite de bytes). Quem le o
/// arquivo e a Base: nenhuma gaveta repete essa checagem (ticket T28).
#[derive(Debug)]
pub enum Refusal {
    /// O arquivo nao existe (`ENOENT`); o chamador decide se isso e erro.
    Missing(io::Error),
    /// Nao abriu sem seguir link (symlink, permissao, componente que nao e pasta).
    Unsafe,
    /// Abriu, mas nao e arquivo regular com um unico link.
    NotRegular,
    /// Diretorio: o Python abre (`O_RDONLY`) e so falha no `fdopen`, citando o descritor.
    Directory(i32),
    TooLarge,
    Io(io::Error),
}

impl Refusal {
    /// Texto do `RuntimeError`/`OSError` do Python para este caminho.
    pub fn message(&self, path: &Path) -> String {
        let shown = py_path_str(path);
        match self {
            Refusal::Missing(e) | Refusal::Io(e) => os_error_message(e, Some(Path::new(&shown))),
            Refusal::Unsafe => format!("Unsafe file: {shown}"),
            Refusal::Directory(fd) => format!("[Errno {}] Is a directory: {fd}", libc::EISDIR),
            Refusal::NotRegular => format!("Regular file with a single link required: {shown}"),
            Refusal::TooLarge => "File exceeds byte limit".to_string(),
        }
    }
}

/// Leitura limitada que recusa symlink, FIFO, diretorio e arquivo com mais de um link.
/// Com `missing_ok`, arquivo ausente vira `Ok(None)`.
pub fn read_strict(path: &Path, max: u64, missing_ok: bool) -> Result<Option<Vec<u8>>, Refusal> {
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.raw_os_error() == Some(libc::ENOENT) => {
            return if missing_ok { Ok(None) } else { Err(Refusal::Missing(e)) };
        }
        Err(_) => return Err(Refusal::Unsafe),
    };
    let meta = file.metadata().map_err(Refusal::Io)?;
    if meta.is_dir() {
        return Err(Refusal::Directory(file.as_raw_fd()));
    }
    if !meta.is_file() || std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
        return Err(Refusal::NotRegular);
    }
    let mut data = Vec::new();
    (&mut file).take(max + 1).read_to_end(&mut data).map_err(Refusal::Io)?;
    if data.len() as u64 > max {
        return Err(Refusal::TooLarge);
    }
    Ok(Some(data))
}

/// `mkdir(parents=True, exist_ok=True, mode=0o700)`: so a pasta final recebe 0700.
pub fn mkdir_private(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(parent) = dir.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        other => other,
    }
}

pub fn fsync_directory(dir: &Path) -> io::Result<()> {
    let file = OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY).open(dir)?;
    file.sync_all()
}

/// `store.atomic` num caminho que o chamador ja decidiu (registro de executores do projeto, registros
/// de entrega em `pane-locks`): temporario `<nome sem sufixo>.tmp.<pid>` ao lado, fsync, rename, fsync da pasta.
pub fn write_atomic_at(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    mkdir_private(parent)?;
    let stem = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = match stem.rfind('.') {
        Some(i) if i > 0 => stem[..i].to_string(),
        _ => stem,
    };
    let temporary = parent.join(format!("{stem}.tmp.{}", std::process::id()));
    let result = (|| {
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
        fs::rename(&temporary, path)?;
        fsync_directory(parent)
    })();
    let _ = fs::remove_file(&temporary);
    result
}

/// Pasta de estado do Watchdog. O chamador entrega os valores de ambiente ja lidos.
#[derive(Clone, Debug)]
pub struct StateRoot(PathBuf);

impl StateRoot {
    pub fn new(path: impl Into<PathBuf>) -> StateRoot {
        StateRoot(path.into())
    }

    /// `WATCHDOG_STATE_DIR`, senao `$XDG_STATE_HOME/herdr-watchdog`, senao `~/.local/state/herdr-watchdog`.
    pub fn from_env_values(watchdog_state_dir: Option<&OsStr>, xdg_state_home: Option<&OsStr>, home: Option<&OsStr>) -> StateRoot {
        if let Some(dir) = watchdog_state_dir {
            return StateRoot(PathBuf::from(dir));
        }
        let base = match xdg_state_home {
            Some(x) => PathBuf::from(x),
            None => PathBuf::from(home.unwrap_or_else(|| OsStr::new("/"))).join(".local/state"),
        };
        StateRoot(base.join("herdr-watchdog"))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Caminho dentro da pasta de estado; `..` ou caminho absoluto sao recusados.
    pub fn join(&self, relative: impl AsRef<Path>) -> io::Result<PathBuf> {
        let rel = relative.as_ref();
        if rel.as_os_str().is_empty() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "path escapes the Watchdog state folder"));
        }
        Ok(self.0.join(rel))
    }

    /// Gravacao atomica: temporario ao lado, fsync, rename, fsync da pasta (como `store.atomic`).
    pub fn write_atomic(&self, relative: impl AsRef<Path>, bytes: &[u8]) -> io::Result<()> {
        write_atomic_at(&self.join(relative)?, bytes)
    }

    /// Chave de arquivos por projeto: sha256 do caminho do projeto.
    pub fn key_for(path: &Path) -> String {
        sha256_hex(py_path_str(path).as_bytes())
    }
}

/// Trava exclusiva por `flock(2)`: a mesma chamada que o Python usa, entao as duas
/// linguagens se esperam. Solta ao sair de escopo.
pub struct FileLock {
    _file: File,
}

pub fn lock_exclusive(path: &Path) -> io::Result<FileLock> {
    let file = OpenOptions::new().append(true).create(true).open(path)?;
    loop {
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
            return Ok(FileLock { _file: file });
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Tentativa sem espera: `Ok(None)` quando outra pessoa segura a trava.
pub fn try_lock_exclusive(path: &Path) -> io::Result<Option<FileLock>> {
    let file = OpenOptions::new().append(true).create(true).open(path)?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(FileLock { _file: file }));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::EWOULDBLOCK) {
        Ok(None)
    } else {
        Err(error)
    }
}

/// Troca atomica de dois nomes (`renameat2` com `RENAME_EXCHANGE`).
#[cfg(target_os = "linux")]
pub fn exchange(source: &Path, target: &Path) -> io::Result<()> {
    let a = CString::new(source.as_os_str().as_bytes())?;
    let b = CString::new(target.as_os_str().as_bytes())?;
    let rc = unsafe { libc::renameat2(libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_EXCHANGE) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "linux"))]
pub fn exchange(_source: &Path, _target: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Atomic exchange is unavailable on this platform"))
}

/// Arquivo temporario novo (`O_EXCL`, modo 0600) ao lado de um arquivo de projeto.
pub fn temp_file_beside(dir: &Path, prefix: &str) -> io::Result<(File, PathBuf)> {
    for _ in 0..100 {
        let suffix: String = random_bytes::<6>().iter().map(|b| format!("{b:02x}")).collect();
        let path = dir.join(format!("{prefix}{suffix}"));
        match OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buffer = [0u8; N];
    if let Ok(mut f) = File::open("/dev/urandom") {
        if f.read_exact(&mut buffer).is_ok() {
            return buffer;
        }
    }
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) ^ (std::process::id() as u128) << 64;
    for (i, b) in buffer.iter_mut().enumerate() {
        *b = (seed >> ((i % 16) * 8)) as u8 ^ (i as u8).wrapping_mul(131);
    }
    buffer
}

/// UUID versao 4 em texto canonico minusculo.
pub fn uuid4() -> String {
    let mut b = random_bytes::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: Vec<String> = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", h[0..4].concat(), h[4..6].concat(), h[6..8].concat(), h[8..10].concat(), h[10..16].concat())
}

pub fn uuid4_hex() -> String {
    uuid4().replace('-', "")
}

/// `os.umask(0o077)`: o Watchdog so cria arquivos e pastas privados.
pub fn set_private_umask() {
    unsafe {
        libc::umask(0o077);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wd-base-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn state_root_refuses_paths_that_escape() {
        let root = StateRoot::new("/tmp/state");
        assert!(root.join("../x").is_err());
        assert!(root.join("/etc/passwd").is_err());
        assert!(root.join("a/../../b").is_err());
        assert_eq!(root.join("a/b.json").unwrap(), PathBuf::from("/tmp/state/a/b.json"));
    }

    #[test]
    fn state_root_from_env_values() {
        let r = StateRoot::from_env_values(Some(OsStr::new("/w")), Some(OsStr::new("/x")), Some(OsStr::new("/h")));
        assert_eq!(r.path(), Path::new("/w"));
        let r = StateRoot::from_env_values(None, Some(OsStr::new("/x")), Some(OsStr::new("/h")));
        assert_eq!(r.path(), Path::new("/x/herdr-watchdog"));
        let r = StateRoot::from_env_values(None, None, Some(OsStr::new("/h")));
        assert_eq!(r.path(), Path::new("/h/.local/state/herdr-watchdog"));
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temporary() {
        let dir = scratch("atomic");
        let root = StateRoot::new(dir.join("state"));
        root.write_atomic("sub/a.json", b"one").unwrap();
        root.write_atomic("sub/a.json", b"two").unwrap();
        assert_eq!(fs::read(dir.join("state/sub/a.json")).unwrap(), b"two");
        let names: Vec<_> = fs::read_dir(dir.join("state/sub")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![OsString::from("a.json")]);
        assert_eq!(fs::metadata(dir.join("state/sub/a.json")).unwrap().permissions().mode() & 0o777, 0o600);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_regular_is_bounded_and_refuses_non_regular_files() {
        let dir = scratch("read");
        fs::write(dir.join("f"), b"12345").unwrap();
        assert_eq!(read_regular(&dir.join("f"), 5).unwrap(), b"12345");
        assert!(read_regular(&dir.join("f"), 4).is_err());
        let e = read_regular(&dir, 10).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EISDIR));
        let fifo = CString::new(dir.join("p").as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(read_regular(&dir.join("p"), 10).is_err());
        let missing = read_regular(&dir.join("nope"), 10).unwrap_err();
        assert_eq!(
            os_error_message(&missing, Some(&dir.join("nope"))),
            format!("[Errno 2] No such file or directory: '{}'", dir.join("nope").display())
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_strict_refuses_links_special_files_and_excess() {
        // Ticket T28: symlink e arquivo nao regular sao recusados pela Base, nao por cada chamador.
        let dir = scratch("strict");
        fs::write(dir.join("f"), b"12345").unwrap();
        assert_eq!(read_strict(&dir.join("f"), 5, false).unwrap().unwrap(), b"12345");
        assert!(matches!(read_strict(&dir.join("f"), 4, false), Err(Refusal::TooLarge)));
        assert!(read_strict(&dir.join("none"), 5, true).unwrap().is_none());
        assert!(matches!(read_strict(&dir.join("none"), 5, false), Err(Refusal::Missing(_))));
        std::os::unix::fs::symlink(dir.join("f"), dir.join("link")).unwrap();
        assert!(matches!(read_strict(&dir.join("link"), 5, true), Err(Refusal::Unsafe)));
        std::os::unix::fs::symlink(dir.join("nada"), dir.join("dangling")).unwrap();
        assert!(matches!(read_strict(&dir.join("dangling"), 5, true), Err(Refusal::Unsafe)));
        assert!(matches!(read_strict(&dir, 5, false), Err(Refusal::Directory(_))));
        fs::hard_link(dir.join("f"), dir.join("twin")).unwrap();
        assert!(matches!(read_strict(&dir.join("f"), 5, false), Err(Refusal::NotRegular)));
        fs::remove_file(dir.join("twin")).unwrap();
        let fifo = CString::new(dir.join("p").as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(matches!(read_strict(&dir.join("p"), 5, false), Err(Refusal::NotRegular)));
        assert_eq!(Refusal::Unsafe.message(&dir.join("link")), format!("Unsafe file: {}", dir.join("link").display()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lock_is_exclusive_between_holders() {
        let dir = scratch("lock");
        let path = dir.join("x.lock");
        let held = lock_exclusive(&path).unwrap();
        assert!(try_lock_exclusive(&path).unwrap().is_none());
        drop(held);
        assert!(try_lock_exclusive(&path).unwrap().is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn exchange_swaps_two_names() {
        let dir = scratch("exchange");
        fs::write(dir.join("a"), "A").unwrap();
        fs::write(dir.join("b"), "B").unwrap();
        exchange(&dir.join("a"), &dir.join("b")).unwrap();
        assert_eq!(fs::read(dir.join("a")).unwrap(), b"B");
        assert_eq!(fs::read(dir.join("b")).unwrap(), b"A");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn resolve_keeps_missing_tail_and_follows_links() {
        let dir = scratch("resolve");
        fs::create_dir_all(dir.join("real")).unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
        let canonical = fs::canonicalize(&dir).unwrap();
        assert_eq!(resolve(&dir.join("link/nope/../x")), canonical.join("real/x"));
        assert_eq!(py_path_str(Path::new("a//b/./c")), "a/b/c");
        assert_eq!(py_path_str(Path::new("")), ".");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn uuid4_is_canonical() {
        let id = uuid4();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert_ne!(uuid4(), id);
    }
}

/// Sorted directory inventory. Missing/unreadable folders have no entries.
pub fn directory_entries(path: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<_> = fs::read_dir(path).into_iter().flatten().filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    entries
}

/// Resolve project aliases and prefer the canonical mount only for the same directory.
/// Spec #78 L62: both device and inode must match.
pub fn canonical_project(path: &Path) -> PathBuf {
    use std::os::unix::fs::MetadataExt;
    let resolved = resolve(path);
    if let Ok(relative) = resolved.strip_prefix("/run/media/tropico/KINGSTON240/nextcloud") {
        let candidate = Path::new("/mnt/nextcloud").join(relative);
        if let (Ok(source), Ok(target)) = (std::fs::metadata(&resolved), std::fs::metadata(&candidate)) {
            if source.dev() == target.dev() && source.ino() == target.ino() {
                return candidate;
            }
        }
    }
    resolved
}
