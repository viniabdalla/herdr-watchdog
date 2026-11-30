//! `json.dumps` do Python (ordem de insercao, `indent`, `ensure_ascii`,
//! `sort_keys`) para os estados em disco serem iguais byte a byte aos do
//! Python. A leitura usa `serde_json` direto.
use serde_json::Value;

#[derive(Clone, Copy)]
pub struct Options {
    pub indent: Option<usize>,
    pub ensure_ascii: bool,
    pub sort_keys: bool,
}

/// `json.dumps(value, indent=2)` (padrao `ensure_ascii=True`), usado por `store.atomic`.
pub const STATE: Options = Options { indent: Some(2), ensure_ascii: true, sort_keys: false };
/// `json.dumps(value)`: separadores `, ` e `: `, em uma linha.
pub const COMPACT: Options = Options { indent: None, ensure_ascii: true, sort_keys: false };
/// `json.dumps(value, ensure_ascii=False, indent=2)`.
pub const PRETTY_UTF8: Options = Options { indent: Some(2), ensure_ascii: false, sort_keys: false };
/// `json.dumps(value, ensure_ascii=False, sort_keys=True)`.
pub const COMPACT_SORTED_UTF8: Options = Options { indent: None, ensure_ascii: false, sort_keys: true };

pub fn dumps(value: &Value, options: Options) -> String {
    let mut out = String::new();
    write(value, options, 0, &mut out);
    out
}

pub fn quote(s: &str, ensure_ascii: bool) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ensure_ascii && (c as u32) > 0x7e => {
                if (c as u32) < 0x10000 {
                    out.push_str(&format!("\\u{:04x}", c as u32));
                } else {
                    let v = c as u32 - 0x10000;
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", 0xd800 + (v >> 10), 0xdc00 + (v & 0x3ff)));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn write(value: &Value, o: Options, depth: usize, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => out.push_str(&quote(s, o.ensure_ascii)),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                separator(o, depth + 1, i == 0, out);
                write(item, o, depth + 1, out);
            }
            close(o, depth, ']', out);
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            if o.sort_keys {
                entries.sort_by(|a, b| a.0.cmp(b.0));
            }
            for (i, (k, v)) in entries.into_iter().enumerate() {
                separator(o, depth + 1, i == 0, out);
                out.push_str(&quote(k, o.ensure_ascii));
                out.push_str(": ");
                write(v, o, depth + 1, out);
            }
            close(o, depth, '}', out);
        }
    }
}

fn separator(o: Options, depth: usize, first: bool, out: &mut String) {
    match o.indent {
        Some(n) => {
            if !first {
                out.push(',');
            }
            out.push('\n');
            out.push_str(&" ".repeat(n * depth));
        }
        None => {
            if !first {
                out.push_str(", ");
            }
        }
    }
}

fn close(o: Options, depth: usize, ch: char, out: &mut String) {
    if let Some(n) = o.indent {
        out.push('\n');
        out.push_str(&" ".repeat(n * depth));
    }
    out.push(ch);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pretty_ascii_matches_python() {
        let v = json!({"b": [1, {"x": "é😀"}], "a": {}, "c": []});
        assert_eq!(
            dumps(&v, STATE),
            "{\n  \"b\": [\n    1,\n    {\n      \"x\": \"\\u00e9\\ud83d\\ude00\"\n    }\n  ],\n  \"a\": {},\n  \"c\": []\n}"
        );
    }

    #[test]
    fn compact_sorted_uses_python_separators() {
        let v = json!({"z": 1, "a": {"y": "é", "b": null}});
        assert_eq!(dumps(&v, COMPACT_SORTED_UTF8), "{\"a\": {\"b\": null, \"y\": \"é\"}, \"z\": 1}");
    }
}
