//! Le bloqueios escritos explicitamente ("Bloqueado por: T1 (#2)") contra as
//! identidades atuais. Nunca infere dependencia pelo texto de aceite, e uma
//! referencia sem exatamente uma tarefa correspondente vira decisao humana
//! pendente, nunca um bloqueio inventado.
use crate::edit::strip_date;
use crate::snapshot::{Snapshot, Task};
use crate::Result;
use std::path::Path;
use watchdog_base::disk;
use watchdog_base::pytext::{is_space, plain, strip};

pub fn title(task: &Task) -> String {
    strip_date(&task.title).split(" — Blocked: ").next().unwrap_or("").to_string()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `^(T\d+)\b(?:\s+\(#(\d+)\))?` sem diferenciar maiusculas -> (T12, opcional (#34), texto todo).
fn ticket(title: &str) -> Option<(String, Option<String>, String)> {
    let mut chars = title.char_indices();
    let (_, t) = chars.next()?;
    if !matches!(t, 'T' | 't') {
        return None;
    }
    let digits: usize = title[1..].chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let end = 1 + digits;
    if title[end..].chars().next().is_some_and(is_word) {
        return None;
    }
    let head = &title[..end];
    // (?:\s+\(#(\d+)\))?
    let rest = &title[end..];
    let after_ws = rest.trim_start_matches(is_space);
    if after_ws.len() < rest.len() {
        if let Some(inner) = after_ws.strip_prefix("(#") {
            let n = inner.chars().take_while(|c| c.is_ascii_digit()).count();
            if n > 0 && inner[n..].starts_with(')') {
                let consumed = end + (rest.len() - after_ws.len()) + 2 + n + 1;
                return Some((head.to_string(), Some(inner[..n].to_string()), title[..consumed].to_string()));
            }
        }
    }
    Some((head.to_string(), None, head.to_string()))
}

pub fn aliases(task: &Task) -> Vec<String> {
    let t = title(task);
    let mut names = vec![plain(&t), task.id.clone(), format!("id:{}", task.id)];
    if let Some((head, issue, whole)) = ticket(&t) {
        names.push(plain(&head));
        if let Some(issue) = issue {
            names.push(format!("#{issue}"));
            names.push(plain(&whole));
        }
    }
    names
}

const PHRASES: [&str; 5] = ["bloqueado por", "bloqueada por", "blocked:", "depende de", "depende do"];

/// Casa a frase (ASCII, sem diferenciar maiusculas) no inicio de `text`.
fn phrase_len(text: &str) -> Option<usize> {
    PHRASES
        .iter()
        .find(|p| text.len() >= p.len() && text.as_bytes()[..p.len()].eq_ignore_ascii_case(p.as_bytes()))
        .map(|p| p.len())
}

/// `(?:...)\s*:?\s*([^\n]+)` a partir de `rest`, com o mesmo retrocesso do `re`.
fn capture(rest: &str) -> Option<(usize, &str)> {
    let ws1: Vec<usize> = std::iter::once(0).chain(rest.char_indices().take_while(|(_, c)| is_space(*c)).map(|(i, c)| i + c.len_utf8())).collect();
    for &a in ws1.iter().rev() {
        let after = &rest[a..];
        let mut options = vec![(a, after)];
        if let Some(r) = after.strip_prefix(':') {
            options.insert(0, (a + 1, r));
        }
        for (pos, tail) in options {
            let ws2: Vec<usize> = std::iter::once(0).chain(tail.char_indices().take_while(|(_, c)| is_space(*c)).map(|(i, c)| i + c.len_utf8())).collect();
            for &b in ws2.iter().rev() {
                let cap_src = &tail[b..];
                let len = cap_src.find('\n').unwrap_or(cap_src.len());
                if len > 0 {
                    return Some((pos + b + len, &cap_src[..len]));
                }
            }
        }
    }
    None
}

/// `re.findall(r'(?:bloquead[oa] por|blocked:|depende de|depende do)\s*:?\s*([^\n]+)', source, re.I)`.
pub fn blockers_in(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < source.len() {
        let here = &source[i..];
        if let Some(n) = phrase_len(here) {
            if let Some((used, captured)) = capture(&here[n..]) {
                out.push(captured.to_string());
                i += n + used;
                continue;
            }
        }
        i += here.chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// `re.split(r'\s*[,;]\s*|\s+e\s+', text)`.
pub fn split_references(text: &str) -> Vec<String> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |k: usize| chars.get(k).map(|(_, c)| *c);
    let byte = |k: usize| chars.get(k).map_or(text.len(), |(b, _)| *b);
    let mut pieces = Vec::new();
    let mut start = 0usize; // indice de caractere
    let mut k = 0usize;
    while k < chars.len() {
        let mut j = k;
        while at(j).is_some_and(is_space) {
            j += 1;
        }
        let mut matched = None;
        if at(j).is_some_and(|c| c == ',' || c == ';') {
            let mut e = j + 1;
            while at(e).is_some_and(is_space) {
                e += 1;
            }
            matched = Some(e);
        } else if j > k && at(j) == Some('e') {
            let mut e = j + 1;
            let s = e;
            while at(e).is_some_and(is_space) {
                e += 1;
            }
            if e > s {
                matched = Some(e);
            }
        }
        match matched {
            Some(e) => {
                pieces.push(text[byte(start)..byte(k)].to_string());
                start = e;
                k = e;
            }
            None => k += 1,
        }
    }
    pieces.push(text[byte(start)..].to_string());
    pieces
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Classified {
    pub id: String,
    pub title: String,
    pub label: &'static str,
    pub outside: Vec<String>,
    pub details: Vec<String>,
}

pub fn classify(snapshot: &Snapshot, ids: &[String]) -> Result<Vec<Classified>> {
    let selected = snapshot.selected(ids)?;
    let mut result = Vec::new();
    for task in selected {
        let source = if snapshot.format_version == 1 { format!("{}\n{}", task.execution, task.reason) } else { task.text.clone() };
        let mut blockers = blockers_in(&source);
        if !task.reason.is_empty() && blockers.is_empty() {
            blockers = vec![task.reason.clone()];
        }
        let mut dependencies: Vec<&Task> = Vec::new();
        let mut unresolved: Vec<String> = Vec::new();
        for blocker in &blockers {
            // Convencao do projeto: "Bloqueado por: T1 (#2), T2 (#3)."
            for reference in split_references(blocker.trim_end_matches([' ', '.'])) {
                let reference = reference.trim_matches([' ', '`']).to_string();
                let wanted = plain(&reference);
                let matches: Vec<&Task> = snapshot.tasks.iter().filter(|c| aliases(c).contains(&wanted)).collect();
                if matches.len() != 1 {
                    unresolved.push(reference);
                } else if !matches[0].done && !dependencies.iter().any(|d| d.id == matches[0].id) {
                    dependencies.push(matches[0]);
                }
            }
        }
        let outside: Vec<&Task> = dependencies.iter().copied().filter(|d| !ids.contains(&d.id)).collect();
        let human = !unresolved.is_empty() || (task.section == "Blocked" && blockers.is_empty());
        let label = if human {
            "depende do Vini"
        } else if !outside.is_empty() {
            "espera fora da seleção"
        } else if !dependencies.is_empty() {
            "espera outra da seleção"
        } else {
            "livre"
        };
        let mut details: Vec<String> = dependencies.iter().map(|d| title(d)).collect();
        details.extend(unresolved);
        result.push(Classified { id: task.id.clone(), title: title(task), label, outside: outside.iter().map(|d| d.id.clone()).collect(), details });
    }
    Ok(result)
}

pub struct Offer {
    pub classification: Vec<Classified>,
    pub warnings: Vec<String>,
}

pub fn warnings(repo: &Path) -> Vec<String> {
    let read = |name: &str| -> String {
        disk::read_regular(&repo.join(name), disk::MAX_READ)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    let (agents, claude) = (read("AGENTS.md"), read("CLAUDE.md"));
    let mut result = Vec::new();
    if !agents.split('\n').any(|l| l.strip_prefix("## Dispatch").is_some_and(|r| strip(r).is_empty())) {
        result.push("Aviso: projeto sem seção Dispatch no AGENTS.md".to_string());
    }
    let imports = claude.split('\n').any(|l| {
        let t = l.trim_start_matches(is_space);
        t.strip_prefix('@')
            .map(|r| r.strip_prefix("./").unwrap_or(r))
            .and_then(|r| r.strip_prefix("AGENTS.md"))
            .is_some_and(|r| strip(r).is_empty())
    });
    if !imports {
        result.push("Aviso: CLAUDE.md sem import do AGENTS.md".to_string());
    }
    result
}

pub fn blocked(offer: &Offer) -> bool {
    !offer.classification.iter().any(|t| t.label == "livre")
}

/// Linhas da previa: (texto, secao).
pub fn rows(offer: &Offer) -> Vec<(String, Option<&'static str>)> {
    let mut result: Vec<(String, Option<&'static str>)> = offer.warnings.iter().map(|w| (w.clone(), Some("Blocked"))).collect();
    for task in &offer.classification {
        result.push((format!("{}: {}", task.title, task.label), Some(if task.label == "livre" { "Next" } else { "Blocked" })));
        if !task.details.is_empty() {
            result.push((format!("  {}", task.details.join("; ")), None));
        }
    }
    if blocked(offer) {
        result.push(("Nenhuma tarefa livre. Escolha antes de enviar.".to_string(), Some("Blocked")));
    }
    result
}
