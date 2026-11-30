//! Texto com a semantica do Python que os formatos em disco exigem: o Python
//! parte linhas, apara espacos e descreve erros de decodificacao do seu jeito,
//! e a saida de `watchdog` precisa ser identica (paridade, spec #49).

/// Espaco no sentido de `str.isspace()` (inclui U+001C a U+001F e U+0085).
pub fn is_space(c: char) -> bool {
    matches!(c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | '\u{1c}'..='\u{1f}' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}'
        | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// Separadores de linha de `str.splitlines()`.
fn line_break_len(s: &str) -> Option<usize> {
    let mut it = s.chars();
    let c = it.next()?;
    match c {
        '\r' => Some(if s[1..].starts_with('\n') { 2 } else { 1 }),
        '\n' | '\u{0b}' | '\u{0c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}' => Some(c.len_utf8()),
        _ => None,
    }
}

/// `str.splitlines(keepends=True)`.
pub fn splitlines_keepends(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < s.len() {
        if let Some(n) = line_break_len(&s[i..]) {
            out.push(&s[start..i + n]);
            i += n;
            start = i;
        } else {
            i += s[i..].chars().next().map_or(1, |c| c.len_utf8());
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// `str.splitlines()`.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < s.len() {
        if let Some(n) = line_break_len(&s[i..]) {
            out.push(&s[start..i]);
            i += n;
            start = i;
        } else {
            i += s[i..].chars().next().map_or(1, |c| c.len_utf8());
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// `repr(str)` do Python para nomes de arquivo em mensagens de erro.
pub fn repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// `str.isprintable()` por categorias comuns (controle, formato, separadores).
pub fn is_printable(c: char) -> bool {
    if c == ' ' {
        return true;
    }
    if c.is_control() || is_space(c) {
        return false;
    }
    !matches!(c as u32,
        0xad | 0x600..=0x605 | 0x61c | 0x6dd | 0x70f | 0x180e | 0x200b..=0x200f | 0x202a..=0x202e
        | 0x2060..=0x206f | 0xfeff | 0xfff9..=0xfffb | 0xe000..=0xf8ff | 0xfff0..=0xfff8
        | 0xf0000..=0x10ffff)
}

/// `str.decode('utf-8')` com a mesma mensagem de erro do Python.
pub fn decode_utf8(raw: &[u8]) -> Result<&str, String> {
    match std::str::from_utf8(raw) {
        Ok(s) => Ok(s),
        Err(e) => {
            let pos = e.valid_up_to();
            let lead = raw[pos];
            match e.error_len() {
                Some(n) => {
                    let reason = if matches!(lead, 0x80..=0xc1 | 0xf5..=0xff) {
                        "invalid start byte"
                    } else {
                        "invalid continuation byte"
                    };
                    if n == 1 {
                        Err(format!("'utf-8' codec can't decode byte 0x{lead:02x} in position {pos}: {reason}"))
                    } else {
                        Err(format!("'utf-8' codec can't decode bytes in position {pos}-{}: {reason}", pos + n - 1))
                    }
                }
                None => {
                    let end = raw.len() - 1;
                    if end == pos {
                        Err(format!("'utf-8' codec can't decode byte 0x{lead:02x} in position {pos}: unexpected end of data"))
                    } else {
                        Err(format!("'utf-8' codec can't decode bytes in position {pos}-{end}: unexpected end of data"))
                    }
                }
            }
        }
    }
}

/// `plain()` do Python: NFKD sem marcas de combinacao, minusculo. Cobre o
/// Latin-1, Latin Extendido-A, letras largas e marcas combinantes.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let u = c as u32;
        if (0x300..=0x36f).contains(&u) {
            continue;
        }
        let folded = if (0xff01..=0xff5e).contains(&u) {
            char::from_u32(u - 0xff01 + 0x21).unwrap_or(c)
        } else if u == 0x3000 {
            ' '
        } else {
            fold_latin(c)
        };
        for l in folded.to_lowercase() {
            out.push(l);
        }
    }
    out
}

fn fold_latin(c: char) -> char {
    const TABLE: &[(&str, char)] = &[
        ("ÀÁÂÃÄÅĀĂĄǍ", 'A'), ("àáâãäåāăąǎ", 'a'), ("ÇĆĈĊČ", 'C'), ("çćĉċč", 'c'), ("ĎĐ", 'D'), ("ďđ", 'd'),
        ("ÈÉÊËĒĔĖĘĚ", 'E'), ("èéêëēĕėęě", 'e'), ("ĜĞĠĢ", 'G'), ("ĝğġģ", 'g'), ("ĤĦ", 'H'), ("ĥħ", 'h'),
        ("ÌÍÎÏĨĪĬĮİǏ", 'I'), ("ìíîïĩīĭįǐ", 'i'), ("Ĵ", 'J'), ("ĵ", 'j'), ("Ķ", 'K'), ("ķ", 'k'),
        ("ĹĻĽĿŁ", 'L'), ("ĺļľŀł", 'l'), ("ÑŃŅŇ", 'N'), ("ñńņň", 'n'), ("ÒÓÔÕÖØŌŎŐǑ", 'O'), ("òóôõöøōŏőǒ", 'o'),
        ("ŔŖŘ", 'R'), ("ŕŗř", 'r'), ("ŚŜŞŠ", 'S'), ("śŝşš", 's'), ("ŢŤŦ", 'T'), ("ţťŧ", 't'),
        ("ÙÚÛÜŨŪŬŮŰŲǓ", 'U'), ("ùúûüũūŭůűųǔ", 'u'), ("Ŵ", 'W'), ("ŵ", 'w'), ("ÝŶŸ", 'Y'), ("ýÿŷ", 'y'),
        ("ŹŻŽ", 'Z'), ("źżž", 'z'),
    ];
    for (set, base) in TABLE {
        if set.contains(c) {
            return *base;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitlines_matches_python() {
        assert_eq!(splitlines_keepends("a\r\nb\rc\nd\u{2028}e"), vec!["a\r\n", "b\r", "c\n", "d\u{2028}", "e"]);
        assert_eq!(splitlines("a\n\nb\n"), vec!["a", "", "b"]);
        assert!(splitlines_keepends("").is_empty());
    }

    #[test]
    fn strip_uses_python_whitespace() {
        assert_eq!(strip("\u{1c} x \u{a0}"), "x");
        assert_eq!(rstrip("x \r\n"), "x");
    }

    #[test]
    fn decode_errors_read_like_python() {
        assert_eq!(decode_utf8(b"\xff").unwrap_err(), "'utf-8' codec can't decode byte 0xff in position 0: invalid start byte");
        assert_eq!(
            decode_utf8(b"ab\xe2\x82x").unwrap_err(),
            "'utf-8' codec can't decode bytes in position 2-3: invalid continuation byte"
        );
        assert_eq!(decode_utf8(b"a\xe2").unwrap_err(), "'utf-8' codec can't decode byte 0xe2 in position 1: unexpected end of data");
    }

    #[test]
    fn repr_quotes_like_python() {
        assert_eq!(repr("/a/b"), "'/a/b'");
        assert_eq!(repr("it's"), "\"it's\"");
    }

    #[test]
    fn plain_folds_accents_and_case() {
        assert_eq!(plain("Próximo"), "proximo");
        assert_eq!(plain("Pro\u{301}ximo"), "proximo");
        assert_eq!(plain("ＮＥＸＴ"), "next");
        assert_eq!(plain("In Progress"), "in progress");
    }
}
