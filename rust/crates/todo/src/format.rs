//! Gramatica pequena e versionada do TODO.md: sem YAML, sem inferencia de modelo.
use crate::{Error, Result};
use serde_json::Value;
use watchdog_base::pytext::strip;

/// Rotulo no arquivo e nome interno, na ordem em que sao gravados.
pub const FIELDS: [(&str, &str); 7] = [
    ("ID", "id"),
    ("Resumo", "summary"),
    ("Origem", "origin"),
    ("Referência", "reference"),
    ("Execução", "execution"),
    ("Aceite", "acceptance"),
    ("Motivo", "reason"),
];
pub const REQUIRED: [&str; 5] = ["id", "summary", "origin", "execution", "acceptance"];
pub const ORIGINS: [&str; 3] = ["pedido-humano", "sugestao-agente", "legado-nao-confirmado"];
pub const HISTORY_BEGIN: &str = "<!-- watchdog-history:begin -->";
pub const HISTORY_END: &str = "<!-- watchdog-history:end -->";
pub const MIGRATION_PREFIX: &str = "<!-- watchdog-migration: ";

pub fn error<T>(line: usize, message: &str) -> Result<T> {
    Err(Error(format!("TODO linha {line}: {message}")))
}

/// Campos de uma tarefa pelo nome interno (`summary`, `execution`...).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Values(pub Vec<(String, String)>);

impl Values {
    pub fn get(&self, name: &str) -> &str {
        self.0.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v.as_str())
    }

    pub fn set(&mut self, name: &str, value: String) {
        match self.0.iter_mut().find(|(k, _)| k == name) {
            Some(slot) => slot.1 = value,
            None => self.0.push((name.to_string(), value)),
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|(k, _)| k == name)
    }
}

/// UUID canonico: minusculo, com hifens, 8-4-4-4-12.
pub fn canonical_id(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_digit() || (b'a'..=b'f').contains(c),
        })
}

pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// `^watchdog_todo\s*:`
fn is_version_line(line: &str) -> bool {
    match line.strip_prefix("watchdog_todo") {
        Some(rest) => rest.trim_start_matches(watchdog_base::pytext::is_space).starts_with(':'),
        None => false,
    }
}

pub fn version(lines: &[&str]) -> Result<u8> {
    if lines.is_empty() || strip(lines[0]) != "---" {
        return Ok(0);
    }
    let end = (1..lines.len()).find(|&i| strip(lines[i]) == "---");
    let stop = end.unwrap_or(lines.len());
    let entries: Vec<(usize, &str)> = (1..stop)
        .filter(|&i| is_version_line(lines[i]))
        .map(|i| (i + 1, strip(lines[i].split_once(':').map_or("", |(_, v)| v))))
        .collect();
    if entries.is_empty() {
        return Ok(0);
    }
    if end.is_none() || entries.len() != 1 || entries[0].1 != "1" {
        return error(entries[0].0, "versão de formato watchdog_todo inválida ou não suportada");
    }
    Ok(1)
}

fn field_name(label: &str) -> Option<&'static str> {
    FIELDS.iter().find(|(l, _)| *l == label).map(|(_, n)| *n)
}

/// `^  ([^ :][^:]*):(?: (.*))?$` -> (rotulo, valor).
fn field_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("  ")?;
    let first = rest.chars().next()?;
    if first == ' ' || first == ':' {
        return None;
    }
    let colon = rest.find(':')?;
    let (label, after) = (&rest[..colon], &rest[colon + 1..]);
    if after.is_empty() {
        Some((label, ""))
    } else {
        after.strip_prefix(' ').map(|value| (label, value))
    }
}

pub fn fields(lines: &[&str], start: usize, end: usize) -> Result<Values> {
    let mut values = Values::default();
    let mut current: Option<&'static str> = None;
    for i in start + 1..end {
        let line = lines[i].trim_end_matches(['\r', '\n']);
        if strip(line).is_empty() {
            if let Some(name) = current {
                let mut v = values.get(name).to_string();
                v.push('\n');
                values.set(name, v);
            }
            continue;
        }
        if let Some((label, value)) = field_line(line) {
            let Some(name) = field_name(label) else {
                return error(i + 1, &format!("campo desconhecido: {label}"));
            };
            if values.has(name) {
                return error(i + 1, &format!("campo repetido: {label}"));
            }
            values.set(name, value.to_string());
            current = Some(name);
        } else if line.starts_with("    ") && matches!(current, Some("summary" | "execution" | "acceptance")) {
            let name = current.unwrap();
            let mut v = values.get(name).to_string();
            if !v.is_empty() {
                v.push('\n');
            }
            v.push_str(&line[4..]);
            values.set(name, v);
        } else {
            return error(i + 1, "recuo ou campo inválido");
        }
    }
    let values = Values(values.0.into_iter().map(|(k, v)| (k, strip(&v).to_string())).collect());
    for key in REQUIRED {
        if values.get(key).is_empty() {
            let label = FIELDS.iter().find(|(_, n)| *n == key).unwrap().0;
            return error(start + 1, &format!("campo obrigatório ausente: {label}"));
        }
    }
    if !canonical_id(values.get("id")) {
        return error(start + 1, "ID deve ser UUID canônico");
    }
    if !ORIGINS.contains(&values.get("origin")) {
        return error(start + 1, "Origem inválida");
    }
    Ok(values)
}

pub fn render(title: &str, values: &Values, done: bool, newline: &str) -> Result<String> {
    let mut lines = vec![format!("{}{}", if done { "- [x] " } else { "- [ ] " }, title)];
    for (label, name) in FIELDS {
        let value = values.get(name);
        if value.is_empty() {
            continue;
        }
        if matches!(name, "summary" | "execution" | "acceptance") {
            lines.push(format!("  {label}:"));
            for part in watchdog_base::pytext::splitlines(value) {
                lines.push(if part.is_empty() { String::new() } else { format!("    {part}") });
            }
        } else {
            if value.contains('\n') || value.contains('\r') {
                return Err(Error(format!("TODO: campo deve ter uma linha: {label}")));
            }
            lines.push(format!("  {label}: {value}"));
        }
    }
    Ok(lines.join(newline) + newline)
}

/// Registro de migracao ja validado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationRecord {
    pub kind: String,
    /// antigo -> novo, na ordem do registro.
    pub ids: Vec<(String, String)>,
}

pub fn migration_record(line: &str, number: usize) -> Result<MigrationRecord> {
    let body = &line[MIGRATION_PREFIX.len()..line.len().saturating_sub(4).max(MIGRATION_PREFIX.len())];
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return error(number, "metadados de migração inválidos");
    };
    let bad = || error(number, "esquema dos metadados de migração inválido");
    let Some(map) = value.as_object() else { return bad() };
    let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
    keys.sort_unstable();
    if keys != ["ids", "kind", "source_digest", "version"] {
        return bad();
    }
    if map["version"].as_u64() != Some(1) {
        return bad();
    }
    let Some(kind) = map["kind"].as_str().filter(|k| matches!(*k, "legacy" | "identity")) else { return bad() };
    if !map["source_digest"].as_str().is_some_and(is_sha256_hex) {
        return bad();
    }
    let Some(ids) = map["ids"].as_object() else { return bad() };
    let mut seen = std::collections::HashSet::new();
    let mut pairs = Vec::new();
    for (old, new) in ids {
        let Some(new) = new.as_str().filter(|n| canonical_id(n)) else { return bad() };
        if !seen.insert(new) {
            return bad();
        }
        pairs.push((old.clone(), new.to_string()));
    }
    for (old, _) in &pairs {
        let ok = if kind == "identity" { canonical_id(old) } else { is_sha256_hex(old) };
        if !ok {
            return bad();
        }
    }
    if kind == "identity" && pairs.iter().any(|(o, n)| o == n) {
        return error(number, "mudança de identidade deve ter ID diferente");
    }
    Ok(MigrationRecord { kind: kind.to_string(), ids: pairs })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11111111-1111-4111-8111-111111111111";

    #[test]
    fn canonical_ids_are_lowercase_hyphenated() {
        assert!(canonical_id(ID));
        assert!(!canonical_id("613821EB-e1d7-4ae6-9f71-88534c73c843"));
        assert!(!canonical_id(&ID.replace('-', "")));
    }

    #[test]
    fn version_reads_frontmatter_only() {
        assert_eq!(version(&["# x\n"]).unwrap(), 0);
        assert_eq!(version(&["---\n", "watchdog_todo: 1\n", "---\n"]).unwrap(), 1);
        assert!(version(&["---\n", "watchdog_todo: 2\n", "---\n"]).is_err());
        assert!(version(&["---\n", "watchdog_todo: 1\n"]).is_err());
        assert_eq!(version(&["---\n", "status: ativo\n", "---\n"]).unwrap(), 0);
    }

    #[test]
    fn field_line_follows_the_grammar() {
        assert_eq!(field_line("  ID: abc"), Some(("ID", "abc")));
        assert_eq!(field_line("  Resumo:"), Some(("Resumo", "")));
        assert_eq!(field_line("  Resumo: "), Some(("Resumo", "")));
        assert_eq!(field_line("  Resumo:x"), None);
        assert_eq!(field_line("   x: y"), None);
        assert_eq!(field_line("  :x"), None);
    }

    #[test]
    fn render_round_trips_through_fields() {
        let mut v = Values::default();
        for (k, val) in [("id", ID), ("summary", "a\n\nb"), ("origin", "pedido-humano"), ("execution", "run"), ("acceptance", "ok")] {
            v.set(k, val.to_string());
        }
        let text = render("T1 x", &v, false, "\n").unwrap();
        let lines = watchdog_base::pytext::splitlines_keepends(&text);
        assert_eq!(fields(&lines, 0, lines.len()).unwrap().get("summary"), "a\n\nb");
        v.set("reference", "a\nb".into());
        assert!(render("T", &v, false, "\n").is_err());
    }

    #[test]
    fn migration_record_validates_schema() {
        let digest = "a".repeat(64);
        let line = format!("<!-- watchdog-migration: {{\"ids\": {{\"{digest}\": \"{ID}\"}}, \"kind\": \"legacy\", \"source_digest\": \"{digest}\", \"version\": 1}} -->\n");
        let rec = migration_record(line.trim_end(), 3).unwrap();
        assert_eq!(rec.kind, "legacy");
        let bad = line.replace("\"version\": 1", "\"version\": true");
        assert!(migration_record(bad.trim_end(), 3).is_err());
    }
}
