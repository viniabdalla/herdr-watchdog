//! Leitura de transcripts, so leitura e sempre com limite. Nenhum conteudo e
//! executado: cada linha e so interpretada como JSON (ficha da Identidade,
//! "nunca executa conteudo de um transcript"). Porta de `transcripts.py`.
use crate::error::{os_error, runtime, IdentityError};
use watchdog_base::sha256::sha256_hex;
use serde_json::Value;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(not(target_os = "linux"))]
const O_NONBLOCK: i32 = 0x4;

#[derive(Debug, Default)]
pub struct Batch {
    pub records: Vec<Value>,
    pub reset: bool,
    pub catching_up: bool,
    pub unavailable: String,
    pub incomplete: bool,
    pub discarded: bool,
}

pub struct Reader {
    path: PathBuf,
    budget: usize,
    max_line: usize,
    identity: Option<(u64, u64)>,
    pub cursor: u64,
    offset: u64,
    pending: Vec<u8>,
    dropping: bool,
    anchor: Vec<u8>,
    prefix: Vec<u8>,
}

fn read_n(file: &mut std::fs::File, n: u64) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    file.take(n).read_to_end(&mut buf)?;
    Ok(buf)
}

fn parse_object(bytes: &[u8]) -> Option<Value> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(v @ Value::Object(_)) => Some(v),
        _ => None,
    }
}

impl Reader {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self::with_limits(path, 256 * 1024, 1024 * 1024)
    }

    pub fn with_limits(path: impl Into<PathBuf>, budget: usize, max_line: usize) -> Self {
        Reader {
            path: path.into(), budget, max_line, identity: None, cursor: 0, offset: 0,
            pending: vec![], dropping: false, anchor: vec![], prefix: vec![],
        }
    }

    fn reset(&mut self) {
        self.cursor = 0;
        self.offset = 0;
        self.pending.clear();
        self.anchor.clear();
        self.prefix.clear();
        self.dropping = false;
    }

    fn fetch(&mut self, batch: &mut Batch) -> Result<Vec<u8>, IdentityError> {
        let path = self.path.to_string_lossy().into_owned();
        let io = |e: std::io::Error| os_error(&e, &path);
        let mut file = OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(&self.path).map_err(io)?;
        let info = file.metadata().map_err(io)?;
        if !info.is_file() {
            return Err(IdentityError::Os("Transcript is not a regular file".into()));
        }
        let identity = (info.dev(), info.ino());
        let mut changed = self.identity != Some(identity) || info.len() < self.offset;
        if !changed && !self.anchor.is_empty() {
            file.seek(SeekFrom::Start(self.offset - self.anchor.len() as u64)).map_err(io)?;
            changed = read_n(&mut file, self.anchor.len() as u64).map_err(io)? != self.anchor;
        }
        file.seek(SeekFrom::Start(0)).map_err(io)?;
        let prefix = read_n(&mut file, info.len().min(256)).map_err(io)?;
        if !self.prefix.is_empty() && !prefix.starts_with(&self.prefix) {
            changed = true;
        }
        if changed {
            self.reset();
            batch.reset = true;
        }
        self.prefix = prefix;
        self.identity = Some(identity);
        file.seek(SeekFrom::Start(self.offset)).map_err(io)?;
        let data = read_n(&mut file, self.budget as u64).map_err(io)?;
        self.offset += data.len() as u64;
        // A ancora inclui bytes parciais, para detectar truncar e crescer de novo.
        file.seek(SeekFrom::Start(self.offset.saturating_sub(64))).map_err(io)?;
        self.anchor = read_n(&mut file, self.offset.min(64)).map_err(io)?;
        batch.catching_up = self.offset < info.len();
        Ok(data)
    }

    pub fn read(&mut self) -> Batch {
        let mut batch = Batch::default();
        let data = match self.fetch(&mut batch) {
            Ok(data) => data,
            Err(error) => {
                batch.reset = true;
                batch.unavailable = error.to_string();
                self.identity = None;
                self.reset();
                return batch;
            }
        };
        let chunks: Vec<&[u8]> = data.split(|b| *b == b'\n').collect();
        for chunk in &chunks[..chunks.len() - 1] {
            if !self.dropping && self.pending.len() + chunk.len() <= self.max_line {
                let mut line = std::mem::take(&mut self.pending);
                line.extend_from_slice(chunk);
                match parse_object(&line) {
                    Some(row) => batch.records.push(row),
                    None => {
                        batch.discarded = true;
                        batch.records.clear();
                    }
                }
            } else {
                batch.discarded = true;
                batch.records.clear();
            }
            self.pending.clear();
            self.dropping = false;
        }
        let tail = chunks[chunks.len() - 1];
        if self.dropping || self.pending.len() + tail.len() > self.max_line {
            self.pending.clear();
            self.dropping = true;
            batch.discarded = true;
            batch.records.clear();
        } else {
            self.pending.extend_from_slice(tail);
        }
        // O cursor e a ultima linha completa, distinto do offset fisico de leitura.
        if chunks.len() > 1 {
            self.cursor = self.offset - tail.len() as u64;
        }
        batch.incomplete = !self.pending.is_empty() || self.dropping;
        batch
    }
}

#[derive(Debug)]
pub struct Evidence {
    pub records: Vec<(Value, String)>,
    pub incomplete: bool,
    pub issues: Vec<String>,
    pub digest: String,
    pub start: u64,
    pub identity: (u64, u64),
    pub size: u64,
}

/// Registros completos do fim do arquivo, com referencia por byte; o que e
/// parcial ou malformado vira "issue" em vez de ser interpretado.
pub fn evidence_tail(path: &Path, limit: u64) -> Result<Evidence, IdentityError> {
    let name = path.to_string_lossy().into_owned();
    let io = |e: std::io::Error| os_error(&e, &name);
    let before = std::fs::symlink_metadata(path).map_err(io)?;
    if before.file_type().is_symlink() {
        return Err(IdentityError::Os("Transcript symlink is not allowed".into()));
    }
    let mut file = OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(path).map_err(io)?;
    let info = file.metadata().map_err(io)?;
    if (before.dev(), before.ino()) != (info.dev(), info.ino()) {
        return Err(IdentityError::Os("Transcript changed while opening".into()));
    }
    if !info.is_file() {
        return Err(runtime("Transcript must be regular"));
    }
    let mut issues = vec![];
    let start = info.len().saturating_sub(limit);
    file.seek(SeekFrom::Start(start)).map_err(io)?;
    let mut offset = start;
    if start > 0 {
        // descarta a linha parcial do corte
        let mut byte = [0u8; 1];
        while file.read(&mut byte).map_err(io)? == 1 {
            offset += 1;
            if byte[0] == b'\n' {
                break;
            }
        }
        issues.push("bounded tail; older evidence omitted".to_string());
    }
    let raw = read_n(&mut file, limit).map_err(io)?;
    let incomplete = !raw.is_empty() && !raw.ends_with(b"\n");
    let mut records = vec![];
    let mut at = 0;
    while at < raw.len() {
        let mut end = at;
        while end < raw.len() && raw[end] != b'\n' && raw[end] != b'\r' {
            end += 1;
        }
        if end < raw.len() {
            end += if raw[end] == b'\r' && raw.get(end + 1) == Some(&b'\n') { 2 } else { 1 };
        }
        let line = &raw[at..end];
        let reference = format!("byte:{offset}:sha256:{}", sha256_hex(line));
        offset += line.len() as u64;
        at = end;
        if !line.ends_with(b"\n") {
            continue;
        }
        match parse_object(line) {
            Some(row) => records.push((row, reference)),
            None => issues.push(format!("malformed record at {reference}")),
        }
    }
    Ok(Evidence { records, incomplete, issues, digest: sha256_hex(&raw), start, identity: (info.dev(), info.ino()), size: info.len() })
}
