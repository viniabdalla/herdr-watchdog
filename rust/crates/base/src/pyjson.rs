//! JSON como o `json.dumps` do Python escreve (ensure_ascii, separadores e
//! `indent`), para que a saida do binario seja identica byte a byte.
use serde_json::Value;

fn string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if !(' '..='~').contains(&c) => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write(out: &mut String, value: &Value, indent: Option<usize>, level: usize) {
    let newline = |out: &mut String, level: usize| {
        if let Some(width) = indent {
            out.push('\n');
            out.push_str(&" ".repeat(width * level));
        }
    };
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => string(out, s),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(if indent.is_some() { "," } else { ", " });
                }
                newline(out, level + 1);
                write(out, item, indent, level + 1);
            }
            newline(out, level);
            out.push(']');
        }
        Value::Object(map) if map.is_empty() => out.push_str("{}"),
        Value::Object(map) => {
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(if indent.is_some() { "," } else { ", " });
                }
                newline(out, level + 1);
                string(out, key);
                out.push_str(": ");
                write(out, item, indent, level + 1);
            }
            newline(out, level);
            out.push('}');
        }
    }
}

/// `json.dumps(value)` (`indent: None`) ou `json.dumps(value, indent=n)`.
pub fn dumps(value: &Value, indent: Option<usize>) -> String {
    let mut out = String::new();
    write(&mut out, value, indent, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_python_json_dumps() {
        let v = json!({"b": [], "a": {"x": 1, "y": [1, "é😀\u{1}\"\\/"]}, "e": {}});
        assert_eq!(
            dumps(&v, Some(2)),
            "{\n  \"b\": [],\n  \"a\": {\n    \"x\": 1,\n    \"y\": [\n      1,\n      \"\\u00e9\\ud83d\\ude00\\u0001\\\"\\\\/\"\n    ]\n  },\n  \"e\": {}\n}"
        );
        assert_eq!(dumps(&v, None), "{\"b\": [], \"a\": {\"x\": 1, \"y\": [1, \"\\u00e9\\ud83d\\ude00\\u0001\\\"\\\\/\"]}, \"e\": {}}");
    }
}
