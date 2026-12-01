//! Leitura de argumentos com o comportamento do `argparse` do Python 3.14 para
//! `watchdog todo` (mesmas mensagens, mesmo `usage`, mesmo codigo 2), de modo
//! que erros de uso saiam iguais nos dois binarios (paridade, spec #49).
//!
//! Limites conhecidos: sem cores (o Python 3.14 pinta o erro quando stderr e um
//! terminal) e a ajuda e desenhada para a largura de terminal, mas nao quebra
//! os textos de ajuda em larguras menores que ~68 colunas.

pub const CHOICES: [&str; 5] = ["validate", "status", "preview", "render", "apply"];
const DESCRIPTION: &str = "Read/validate TODOs and explicitly preview, render or apply one migration.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Help,
    Flag,
    Value,
}

struct Opt {
    names: &'static [&'static str],
    kind: Kind,
    dest: &'static str,
    metavar: &'static str,
    help: &'static str,
}

const OPTS: [Opt; 7] = [
    Opt { names: &["-h", "--help"], kind: Kind::Help, dest: "help", metavar: "", help: "show this help message and exit" },
    Opt { names: &["--repo"], kind: Kind::Value, dest: "repo", metavar: "REPO", help: "" },
    Opt { names: &["--state-dir"], kind: Kind::Value, dest: "state_dir", metavar: "STATE_DIR", help: "Run ledger directory, as in watchdog mission" },
    Opt { names: &["--proposal"], kind: Kind::Value, dest: "proposal", metavar: "PROPOSAL", help: "JSON preview saved for review" },
    Opt { names: &["--task"], kind: Kind::Value, dest: "task", metavar: "TASK", help: "Existing UUID for an explicit identity change" },
    Opt { names: &["--new-id"], kind: Kind::Value, dest: "new_id", metavar: "NEW_ID", help: "Replacement UUID; preview otherwise allocates one" },
    Opt { names: &["--confirm"], kind: Kind::Flag, dest: "confirm", metavar: "", help: "" },
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub action: String,
    pub repo: Option<String>,
    pub state_dir: Option<String>,
    pub proposal: Option<String>,
    pub task: Option<String>,
    pub new_id: Option<String>,
    pub confirm: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseOutcome {
    Parsed(Parsed),
    /// Texto em stdout e codigo 0 (`-h`).
    Help(String),
    /// Texto em stderr e codigo 2.
    Error(String),
}

pub fn usage(prog: &str, columns: usize) -> String {
    let text_width = (columns.saturating_sub(2)).max(11);
    let prefix = "usage: ";
    let mut opt_parts: Vec<String> = Vec::new();
    for o in OPTS.iter() {
        let name = o.names[0];
        opt_parts.push(match o.kind {
            Kind::Value => format!("[{name} {}]", o.metavar),
            _ => format!("[{name}]"),
        });
    }
    let pos_parts = vec![format!("{{{}}}", CHOICES.join(","))];
    let get_lines = |parts: &[String], indent: &str, prefix: Option<&str>| -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut line: Vec<&str> = Vec::new();
        let indent_length = indent.len();
        let mut line_len: isize = match prefix {
            Some(p) => p.len() as isize - 1,
            None => indent_length as isize - 1,
        };
        for part in parts {
            if line_len + 1 + part.len() as isize > text_width as isize && !line.is_empty() {
                lines.push(format!("{indent}{}", line.join(" ")));
                line.clear();
                line_len = indent_length as isize - 1;
            }
            line.push(part);
            line_len += part.len() as isize + 1;
        }
        if !line.is_empty() {
            lines.push(format!("{indent}{}", line.join(" ")));
        }
        if prefix.is_some() && !lines.is_empty() {
            lines[0] = lines[0][indent_length..].to_string();
        }
        lines
    };
    let one_line = format!("{prog} {} {}", opt_parts.join(" "), pos_parts.join(" "));
    let body = if prefix.len() + one_line.len() <= text_width {
        one_line
    } else {
        let mut lines;
        if (prefix.len() + prog.len()) as f64 <= 0.75 * text_width as f64 {
            let indent = " ".repeat(prefix.len() + prog.len() + 1);
            let mut first = vec![prog.to_string()];
            first.extend(opt_parts.clone());
            lines = get_lines(&first, &indent, Some(prefix));
            lines.extend(get_lines(&pos_parts, &indent, None));
        } else {
            let indent = " ".repeat(prefix.len());
            let mut all = opt_parts.clone();
            all.extend(pos_parts.clone());
            lines = get_lines(&all, &indent, None);
            if lines.len() > 1 {
                lines = get_lines(&opt_parts, &indent, None);
                lines.extend(get_lines(&pos_parts, &indent, None));
            }
            lines.insert(0, prog.to_string());
        }
        lines.join("\n")
    };
    format!("{prefix}{body}\n")
}

fn help(prog: &str, columns: usize) -> String {
    let mut out = usage(prog, columns);
    out.push('\n');
    out.push_str(DESCRIPTION);
    out.push_str("\n\npositional arguments:\n");
    out.push_str(&format!("  {{{}}}\n\noptions:\n", CHOICES.join(",")));
    for o in OPTS.iter() {
        let mut label = String::new();
        for (i, n) in o.names.iter().enumerate() {
            if i > 0 {
                label.push_str(", ");
            }
            label.push_str(n);
            if o.kind == Kind::Value {
                label.push(' ');
                label.push_str(o.metavar);
            }
        }
        if o.help.is_empty() {
            out.push_str(&format!("  {label}\n"));
        } else if label.len() + 2 <= 22 {
            out.push_str(&format!("  {label:<22}{}\n", o.help));
        } else {
            out.push_str(&format!("  {label}\n{}{}\n", " ".repeat(24), o.help));
        }
    }
    out
}

fn negative_number(arg: &str) -> bool {
    // '^-\d+$|^-\d*\.\d+$'
    let Some(rest) = arg.strip_prefix('-') else { return false };
    if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    match rest.split_once('.') {
        Some((a, b)) => a.chars().all(|c| c.is_ascii_digit()) && !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

/// (indice da opcao ou None se desconhecida, texto da opcao, argumento explicito)
type OptionHit = (Option<usize>, String, Option<String>);

fn find_exact(name: &str) -> Option<usize> {
    OPTS.iter().position(|o| o.names.contains(&name))
}

fn parse_optional(arg: &str) -> Result<Option<OptionHit>, String> {
    if arg.is_empty() || !arg.starts_with('-') {
        return Ok(None);
    }
    if let Some(i) = find_exact(arg) {
        return Ok(Some((Some(i), arg.to_string(), None)));
    }
    if arg.len() == 1 {
        return Ok(None);
    }
    if let Some((opt, explicit)) = arg.split_once('=') {
        if let Some(i) = find_exact(opt) {
            return Ok(Some((Some(i), opt.to_string(), Some(explicit.to_string()))));
        }
    }
    let mut hits: Vec<OptionHit> = Vec::new();
    if arg.starts_with("--") {
        let (prefix, explicit) = match arg.split_once('=') {
            Some((p, e)) => (p, Some(e.to_string())),
            None => (arg, None),
        };
        for (i, o) in OPTS.iter().enumerate() {
            for n in o.names {
                if n.starts_with(prefix) {
                    hits.push((Some(i), n.to_string(), explicit.clone()));
                }
            }
        }
    } else if !arg[1..].starts_with('-') {
        let short_prefix: String = arg.chars().take(2).collect();
        let short_explicit: String = arg.chars().skip(2).collect();
        for (i, o) in OPTS.iter().enumerate() {
            for n in o.names {
                if *n == short_prefix {
                    hits.push((Some(i), n.to_string(), Some(short_explicit.clone())));
                } else if n.starts_with(arg) {
                    hits.push((Some(i), n.to_string(), None));
                }
            }
        }
    }
    if hits.len() > 1 {
        let options: Vec<String> = hits.iter().map(|h| h.1.clone()).collect();
        return Err(format!("ambiguous option: {arg} could match {}", options.join(", ")));
    }
    if let Some(hit) = hits.pop() {
        return Ok(Some(hit));
    }
    if negative_number(arg) || arg.contains(' ') {
        return Ok(None);
    }
    Ok(Some((None, arg.to_string(), None)))
}

fn repr(s: &str) -> String {
    watchdog_base::pytext::repr(s)
}

/// Equivalente a `parser.parse_args(argv)`; `prog` e o nome do executavel.
pub fn parse(argv: &[String], prog: &str, columns_env: Option<&str>) -> ParseOutcome {
    let columns = watchdog_base::term::columns(columns_env);
    let fail = |message: String| ParseOutcome::Error(format!("{}{prog}: error: {message}\n", usage(prog, columns)));

    // Padrao 'A' (argumento), 'O' (opcao) ou '-' (separador).
    let mut pattern: Vec<char> = Vec::new();
    let mut hits: Vec<Option<OptionHit>> = Vec::new();
    let mut after_dashes = false;
    for arg in argv {
        if after_dashes {
            pattern.push('A');
            hits.push(None);
        } else if arg == "--" {
            pattern.push('-');
            hits.push(None);
            after_dashes = true;
        } else {
            match parse_optional(arg) {
                Err(message) => return fail(message),
                Ok(None) => {
                    pattern.push('A');
                    hits.push(None);
                }
                Ok(Some(hit)) => {
                    pattern.push('O');
                    hits.push(Some(hit));
                }
            }
        }
    }

    let mut parsed = Parsed::default();
    let mut have_action = false;
    let mut extras: Vec<String> = Vec::new();

    // `-*A-*` a partir de `start`: devolve o fim e o indice do 'A'.
    let match_one = |start: usize| -> Option<(usize, usize)> {
        let mut i = start;
        while i < pattern.len() && pattern[i] == '-' {
            i += 1;
        }
        if i < pattern.len() && pattern[i] == 'A' {
            let a = i;
            i += 1;
            while i < pattern.len() && pattern[i] == '-' {
                i += 1;
            }
            Some((i, a))
        } else {
            None
        }
    };

    let consume_positionals = |start: usize, parsed: &mut Parsed, have: &mut bool| -> Result<usize, String> {
        if *have {
            return Ok(start);
        }
        match match_one(start) {
            Some((end, a)) => {
                let value = &argv[a];
                if !CHOICES.contains(&value.as_str()) {
                    let list: Vec<String> = CHOICES.iter().map(|c| repr(c)).collect();
                    return Err(format!("argument action: invalid choice: {} (choose from {})", repr(value), list.join(", ")));
                }
                parsed.action = value.clone();
                *have = true;
                Ok(end)
            }
            None => Ok(start),
        }
    };

    let option_indices: Vec<usize> = (0..pattern.len()).filter(|i| pattern[*i] == 'O').collect();
    let max_option = option_indices.last().map(|i| *i as isize).unwrap_or(-1);
    let mut start = 0usize;
    while (start as isize) <= max_option {
        let next_option = *option_indices.iter().find(|i| **i >= start).unwrap();
        if start != next_option {
            match consume_positionals(start, &mut parsed, &mut have_action) {
                Err(m) => return fail(m),
                Ok(end) if end > start => {
                    start = end;
                    continue;
                }
                Ok(end) => start = end,
            }
        }
        if !option_indices.contains(&start) {
            extras.extend(argv[start..next_option].iter().cloned());
            start = next_option;
        }
        // consume_optional
        let (index, option_string, explicit) = hits[start].clone().unwrap();
        let Some(mut index) = index else {
            extras.push(argv[start].clone());
            start += 1;
            continue;
        };
        let mut option_string = option_string;
        let mut explicit = explicit;
        let mut actions: Vec<(usize, Option<String>)> = Vec::new();
        let stop;
        loop {
            let opt = &OPTS[index];
            if let Some(value) = explicit.clone() {
                match opt.kind {
                    Kind::Value => {
                        actions.push((index, Some(value)));
                        stop = start + 1;
                        break;
                    }
                    _ => {
                        // Bandeira com argumento explicito: so e valida combinada (`-hx`).
                        let single_dash = !option_string.starts_with("--");
                        if single_dash && !value.is_empty() {
                            actions.push((index, None));
                            let first = value.chars().next().unwrap();
                            let rest: String = value.chars().skip(1).collect();
                            let candidate = format!("-{first}");
                            match find_exact(&candidate) {
                                Some(next) => {
                                    index = next;
                                    option_string = candidate;
                                    explicit = if rest.is_empty() { None } else { Some(rest) };
                                    if explicit.is_none() {
                                        actions.push((index, None));
                                        stop = start + 1;
                                        break;
                                    }
                                    continue;
                                }
                                None => {
                                    return fail(format!("argument {}: ignored explicit argument {}", names(opt), repr(&value)))
                                }
                            }
                        }
                        return fail(format!("argument {}: ignored explicit argument {}", names(opt), repr(&value)));
                    }
                }
            } else {
                match opt.kind {
                    Kind::Value => {
                        match match_one(start + 1) {
                            Some((end, a)) => {
                                actions.push((index, Some(argv[a].clone())));
                                stop = end;
                            }
                            None => return fail(format!("argument {}: expected one argument", names(opt))),
                        }
                        break;
                    }
                    _ => {
                        // nargs=0 consome separadores '-' vizinhos.
                        let mut end = start + 1;
                        while end < pattern.len() && pattern[end] == '-' {
                            end += 1;
                        }
                        actions.push((index, None));
                        stop = end;
                        break;
                    }
                }
            }
        }
        for (i, value) in actions {
            let opt = &OPTS[i];
            match opt.kind {
                Kind::Help => return ParseOutcome::Help(help(prog, columns)),
                Kind::Flag => parsed.confirm = true,
                Kind::Value => {
                    let v = value.unwrap_or_default();
                    match opt.dest {
                        "repo" => parsed.repo = Some(v),
                        "state_dir" => parsed.state_dir = Some(v),
                        "proposal" => parsed.proposal = Some(v),
                        "task" => parsed.task = Some(v),
                        _ => parsed.new_id = Some(v),
                    }
                }
            }
        }
        start = stop;
    }
    match consume_positionals(start, &mut parsed, &mut have_action) {
        Err(m) => return fail(m),
        Ok(end) => extras.extend(argv[end.min(argv.len())..].iter().cloned()),
    }
    if !have_action {
        return fail("the following arguments are required: action".into());
    }
    if !extras.is_empty() {
        return fail(format!("unrecognized arguments: {}", extras.join(" ")));
    }
    ParseOutcome::Parsed(parsed)
}

fn names(opt: &Opt) -> String {
    opt.names.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> ParseOutcome {
        let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse(&v, "watchdog", Some("80"))
    }

    fn error_line(args: &[&str]) -> String {
        match run(args) {
            ParseOutcome::Error(t) => t.lines().last().unwrap().to_string(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn usage_wraps_like_argparse() {
        assert_eq!(
            usage("watchdog", 80),
            "usage: watchdog [-h] [--repo REPO] [--state-dir STATE_DIR]\n                [--proposal PROPOSAL] [--task TASK] [--new-id NEW_ID]\n                [--confirm]\n                {validate,status,preview,render,apply}\n"
        );
    }

    #[test]
    fn reads_options_in_any_order_with_prefixes_and_equals() {
        let ParseOutcome::Parsed(p) = run(&["--rep=/x", "validate", "--conf", "--st", "s"]) else { panic!() };
        assert_eq!((p.action.as_str(), p.repo.as_deref(), p.state_dir.as_deref(), p.confirm), ("validate", Some("/x"), Some("s"), true));
    }

    #[test]
    fn error_messages_match_python() {
        assert_eq!(error_line(&[]), "watchdog: error: the following arguments are required: action");
        assert_eq!(
            error_line(&["bogus"]),
            "watchdog: error: argument action: invalid choice: 'bogus' (choose from 'validate', 'status', 'preview', 'render', 'apply')"
        );
        assert_eq!(error_line(&["validate", "--x"]), "watchdog: error: unrecognized arguments: --x");
        assert_eq!(error_line(&["validate", "--repo"]), "watchdog: error: argument --repo: expected one argument");
        assert_eq!(error_line(&["validate", "x", "y"]), "watchdog: error: unrecognized arguments: x y");
        assert_eq!(error_line(&["validate", "--confirm=1"]), "watchdog: error: argument --confirm: ignored explicit argument '1'");
        assert_eq!(error_line(&["validate", "--repo", "--task"]), "watchdog: error: argument --repo: expected one argument");
    }

    #[test]
    fn help_is_not_an_error() {
        assert!(matches!(run(&["-h"]), ParseOutcome::Help(_)));
        assert!(matches!(run(&["validate", "--help"]), ParseOutcome::Help(_)));
    }

    #[test]
    fn double_dash_ends_options() {
        let ParseOutcome::Parsed(p) = run(&["--", "validate"]) else { panic!() };
        assert_eq!(p.action, "validate");
    }
}
