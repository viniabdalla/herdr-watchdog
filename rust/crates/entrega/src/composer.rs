//! Le o compositor do pane a partir da tela ANSI (`composer` e `matches` do Python).
use watchdog_base::pytext::{is_space, rstrip};

type Cell = (char, bool, Option<Vec<i64>>);

/// Divide `line` nos trechos `\x1b[...m` (como `re.split(r'(\x1b\[[0-9;]*m)', line)`).
fn split_sgr(line: &str) -> Vec<(bool, &str)> {
    let bytes = line.as_bytes();
    let mut parts = vec![];
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        if bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b'[') {
            let mut j = i + 2;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b';') {
                j += 1;
            }
            if bytes.get(j) == Some(&b'm') {
                parts.push((false, &line[start..i]));
                parts.push((true, &line[i..=j]));
                start = j + 1;
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    parts.push((false, &line[start..]));
    parts
}

/// `Err` repete o `ValueError` do Python para um codigo que nao e numero.
fn rows_of(screen: &str) -> Result<Vec<Vec<Cell>>, String> {
    let mut rows = vec![];
    let (mut dim, mut background): (bool, Option<Vec<i64>>) = (false, None);
    for line in watchdog_base::pytext::splitlines(screen) {
        let mut cells: Vec<Cell> = vec![];
        for (is_code, part) in split_sgr(line) {
            if part.starts_with("\x1b[") && is_code {
                let inner = &part[2..part.len() - 1];
                let codes = inner
                    .split(';')
                    .map(|x| if x.is_empty() { Ok(0) } else { x.parse::<i64>().map_err(|_| format!("invalid literal for int() with base 10: '{x}'")) })
                    .collect::<Result<Vec<i64>, String>>()?;
                let mut i = 0;
                while i < codes.len() {
                    let code = codes[i];
                    if code == 0 {
                        dim = false;
                        background = None;
                    } else if code == 2 {
                        dim = true;
                    } else if code == 22 {
                        dim = false;
                    } else if code == 49 {
                        background = None;
                    } else if code == 48 && i + 1 < codes.len() {
                        let end = if codes[i + 1] == 2 { i + 5 } else { i + 3 };
                        background = Some(codes[i..end.min(codes.len())].to_vec());
                        i = end - 1;
                    } else if (40..=47).contains(&code) || (100..=107).contains(&code) {
                        background = Some(vec![code]);
                    } else if code == 38 && i + 1 < codes.len() {
                        i += if codes[i + 1] == 2 { 4 } else { 2 };
                    }
                    i += 1;
                }
            } else {
                cells.extend(part.chars().map(|c| (c, dim, background.clone())));
            }
        }
        rows.push(cells);
    }
    Ok(rows)
}

/// Exige um compositor vazio e visivel; texto esmaecido e placeholder, nao rascunho.
/// `Ok(None)`: layout desconhecido (falha fechada). `Ok(Some(vec![]))`: vazio.
pub fn composer(screen: &str) -> Result<Option<Vec<String>>, String> {
    Ok(read(screen)?.0)
}

/// What the composer shows to the delivery, and the only answer it asks for (spec #66): `Empty`, `Busy`
/// or `Unknown`; `Unknown` counts as busy. Same rule as `watchdog_app/composer.py::state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Empty,
    Busy,
    Unknown,
}

pub fn state(screen: &str) -> Result<State, String> {
    let (rows, closed) = read(screen)?;
    Ok(match rows {
        None => State::Unknown,
        _ if !closed => State::Unknown,
        Some(rows) if rows.is_empty() => State::Empty,
        Some(_) => State::Busy,
    })
}

/// The rows of the composer and whether the layout is one the reader knows how to close: a coloured
/// composer, or Claude's, which a rule closes (a permission dialog, a trust screen or a pane too short
/// to show the rule are not closed).
pub fn read(screen: &str) -> Result<(Option<Vec<String>>, bool), String> {
    let rows = rows_of(screen)?;
    let mut candidates: Vec<(usize, usize)> = vec![];
    for (n, row) in rows.iter().enumerate() {
        for (i, cell) in row.iter().enumerate() {
            if (cell.0 == '›' || cell.0 == '❯') && row[..i].iter().all(|c| is_space(c.0)) {
                candidates.push((n, i));
            }
        }
    }
    let Some(&(last_row, last_col)) = candidates.last() else { return Ok((None, false)) };
    let (mut n, mut i) = (last_row, last_col);
    let bg = rows[n][i].2.clone();
    if bg.is_some() {
        let mut start = n;
        while start > 0 && rows[start - 1].iter().any(|c| c.2 == bg) {
            start -= 1;
        }
        let found = candidates.iter().find(|(row, _)| start <= *row && *row <= last_row).copied();
        (n, i) = found.unwrap_or((n, i));
    }
    let mut content: Vec<Vec<Cell>> = vec![rows[n][i + 1..].to_vec()];
    let mut closed = bg.is_some();
    let mut rest: &[Vec<Cell>] = &rows[n + 1..];
    if bg.is_none() {
        // O Claude nao pinta o fundo do compositor: as linhas seguintes repetem a margem e uma
        // regua fecha a caixa. Sem a regua (pane curto demais, layout desconhecido) so a linha do
        // marcador e lida: falha fechada.
        let margin = i + 2;
        if let Some(rule) = (n + 1..rows.len()).find(|&k| is_rule(&rows[k])) {
            if rows[n + 1..rule].iter().all(|row| row.iter().take(margin).all(|c| is_space(c.0))) {
                closed = true;
                content.extend(rows[n + 1..rule].iter().map(|row| row.get(margin..).unwrap_or(&[]).to_vec()));
                while content.len() > 1 && !content.last().unwrap().iter().any(|c| !is_blank(c.0)) {
                    content.pop();
                }
            }
        }
        rest = &[];
    }
    for row in rest {
        if !row.iter().any(|c| !is_blank(c.0)) {
            if bg.is_none() {
                break;
            }
            continue;
        }
        if bg.is_none() || row.iter().any(|c| !is_blank(c.0) && c.2 != bg) {
            break;
        }
        let margin = i + 2;
        let mut row = row.clone();
        if row.len() >= margin && row[..margin].iter().all(|c| is_space(c.0)) {
            row = row[margin..].to_vec();
        }
        content.push(row);
    }
    if content.iter().all(|row| row.iter().all(|(c, dim, _)| is_blank(*c) || *dim)) {
        return Ok((Some(vec![]), closed));
    }
    let mut text: Vec<String> = content.iter().map(|row| rstrip(&row.iter().map(|c| c.0).collect::<String>()).to_string()).collect();
    if let Some(first) = text.first_mut() {
        if let Some(rest) = first.strip_prefix(' ').or_else(|| first.strip_prefix('\u{a0}')) {
            *first = rest.to_string();
        }
    }
    Ok((Some(text), closed))
}

/// Uma regua horizontal de caixa (a linha que o Claude desenha sob o compositor).
fn is_rule(row: &[Cell]) -> bool {
    let chars: Vec<char> = row.iter().map(|c| c.0).filter(|c| !is_space(*c)).collect();
    chars.len() >= 3 && chars.iter().all(|c| *c == '─' || *c == '━')
}

fn is_blank(c: char) -> bool {
    is_space(c)
}

/// O texto inteiro e as linhas visiveis unidas por quebra dura, espaco (quebra suave) ou nada
/// (palavra partida): `re.fullmatch('(?:\n| |)'.join(map(re.escape, rows)), text)`.
pub fn matches(rows: &Option<Vec<String>>, text: &str) -> bool {
    match rows {
        Some(rows) if !rows.is_empty() => {
            let mut dead = std::collections::HashSet::new();
            fits(rows, 0, text, &mut dead)
        }
        _ => false,
    }
}

fn fits(rows: &[String], index: usize, rest: &str, dead: &mut std::collections::HashSet<(usize, usize)>) -> bool {
    let key = (index, rest.len());
    if dead.contains(&key) {
        return false;
    }
    let Some(after) = rest.strip_prefix(rows[index].as_str()) else {
        dead.insert(key);
        return false;
    };
    if index + 1 == rows.len() {
        return after.is_empty();
    }
    for separator in ["\n", " ", ""] {
        if let Some(next) = after.strip_prefix(separator) {
            if fits(rows, index + 1, next, dead) {
                return true;
            }
        }
    }
    dead.insert(key);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(items: &[&str]) -> String {
        items.iter().map(|l| format!("\x1b[0m\x1b[48;2;51;30;30m{l}\x1b[0m")).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn dim_placeholder_is_an_empty_composer() {
        assert_eq!(composer("\x1b[0m\x1b[48;2;1;2;3m› \x1b[2mAsk Codex to do anything\x1b[0m\n").unwrap(), Some(vec![]));
    }

    #[test]
    fn placeholder_words_without_dim_are_a_draft() {
        assert_eq!(composer("\x1b[0m› Ask Codex to do anything\n").unwrap(), Some(vec!["Ask Codex to do anything".to_string()]));
    }

    #[test]
    fn no_prompt_marker_is_unknown_layout() {
        assert_eq!(composer("nothing here\n").unwrap(), None);
    }

    #[test]
    fn wrapped_rows_lose_only_the_gutter_and_join_with_a_logical_space() {
        let screen = lines(&["› Prova do envio", "  para verificar que chega"]) + "\n\n  Context 24%";
        let rows = composer(&screen).unwrap();
        assert_eq!(rows, Some(vec!["Prova do envio".into(), "para verificar que chega".into()]));
        assert!(matches(&rows, "Prova do envio para verificar que chega"));
        assert!(!matches(&rows, "Prova do envio  para verificar que chega"));
        assert!(matches(&rows, "Prova do envio\npara verificar que chega"));
    }

    #[test]
    fn empty_rows_never_match() {
        assert!(!matches(&Some(vec![]), ""));
        assert!(!matches(&None, "x"));
    }
}

#[cfg(test)]
mod claude_capture_tests {
    //! Capturas reais do Claude (2026-11-30), as mesmas fixtures dos testes Python.
    //! Spec #1 L58-60,137: o Enter so sai depois de ver o texto proprio inteiro.
    use super::{composer, matches};
    fn fixture(name: &str) -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/").to_string() + name).unwrap()
    }

    #[test]
    fn wrapped_claude_composer_is_read_whole() {
        let rows = composer(&fixture("claude-composer-wrapped.ansi")).unwrap();
        assert_eq!(rows.as_ref().map(Vec::len), Some(3));
        assert!(!rows.as_ref().unwrap()[0].starts_with('\u{a0}'));
        assert!(matches(&rows, &fixture("claude-composer-wrapped.txt")));
    }

    #[test]
    fn empty_claude_composer_is_empty() {
        assert_eq!(composer(&fixture("claude-composer-empty.ansi")).unwrap(), Some(vec![]));
    }

    #[test]
    fn composer_cut_by_a_short_pane_never_confirms() {
        let rows = composer(&fixture("claude-composer-cut-by-short-pane.ansi")).unwrap();
        assert!(!matches(&rows, &fixture("claude-composer-wrapped.txt")));
    }
}

#[cfg(test)]
mod state_tests {
    //! `state` over the real captures of T42 (spec #66: `vazio`, `ocupado` or `nao sei`; unknown counts as busy).
    use super::{state, State};
    fn capture(name: &str) -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/composer/").to_string() + name).unwrap()
    }

    #[test]
    fn the_dim_hint_is_empty_in_ansi_and_a_draft_in_plain_text() {
        assert_eq!(state(&capture("claude-ghost.ansi")), Ok(State::Empty));
        assert_eq!(state(&capture("claude-ghost.txt")), Ok(State::Busy));
    }

    #[test]
    fn a_slash_command_with_its_menu_open_is_busy() {
        assert_eq!(state(&capture("claude-slash-copy.ansi")), Ok(State::Busy));
    }

    #[test]
    fn dialogs_and_short_panes_are_unknown_and_drafts_are_never_empty() {
        for name in ["claude-permission.txt", "claude-trust.txt", "claude-short.txt"] {
            assert_eq!(state(&capture(name)), Ok(State::Unknown), "{name}");
        }
        for name in ["claude-draft.txt", "claude-wrapped.txt", "claude-pasted.txt", "codex-draft.txt", "codex-wrapped.txt"] {
            assert_ne!(state(&capture(name)), Ok(State::Empty), "{name}");
        }
    }

    #[test]
    fn a_claude_composer_needs_its_closing_rule() {
        let rule = format!("\x1b[0m\x1b[38;2;136;136;136m{}\x1b[0m", "─".repeat(30));
        let closed = format!("{rule}\n❯\u{a0}\x1b[0m\x1b[2mTry \"x\"\x1b[0m\n{rule}\n  auto mode\n");
        assert_eq!(state(&closed), Ok(State::Empty));
        assert_eq!(state(&format!("{rule}\n❯\u{a0}texto\n{rule}\n")), Ok(State::Busy));
        assert_eq!(state(&format!("{rule}\n❯\u{a0}texto\n")), Ok(State::Unknown));
    }
}
