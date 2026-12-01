//! Teste de arquitetura (spec #49, Testing Decisions: "Arquitetura"; DRAWERS.md secao 1).
//! Regra: um crate so pode depender de crates de camada ESTRITAMENTE menor.
//! Mesma camada ou camada acima falha. O binario `watchdog` fica acima de tudo.
use serde_json::Value;
use std::collections::BTreeMap;
use std::process::Command;

fn layer(name: &str) -> Option<u8> {
    Some(match name {
        "watchdog-base" => 0,
        "watchdog-todo" | "watchdog-identidade" => 1,
        "watchdog-entrega" => 2,
        "watchdog-despacho" | "watchdog-curador" => 3,
        "watchdog-ui" => 4,
        "watchdog" => 5,
        _ => return None,
    })
}

/// Devolve uma violacao por dependencia proibida.
fn violations(graph: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for (krate, deps) in graph {
        let Some(from) = layer(krate) else {
            out.push(format!("{krate}: crate fora do rack (DRAWERS.md secao 1)"));
            continue;
        };
        for dep in deps {
            let Some(to) = layer(dep) else { continue }; // dependencias externas nao entram
            if to >= from {
                out.push(format!("{krate} (L{from}) -> {dep} (L{to}): so pode depender de camada menor"));
            }
        }
    }
    out
}

fn g(items: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    items.iter().map(|(k, d)| (k.to_string(), d.iter().map(|s| s.to_string()).collect())).collect()
}

#[test]
fn same_layer_dependency_fails() {
    let graph = g(&[("watchdog-todo", &["watchdog-identidade"]), ("watchdog-identidade", &[])]);
    assert_eq!(violations(&graph).len(), 1);
    let graph = g(&[("watchdog-despacho", &["watchdog-curador"])]);
    assert_eq!(violations(&graph).len(), 1);
}

#[test]
fn upward_dependency_fails() {
    let graph = g(&[("watchdog-base", &["watchdog-todo"])]);
    assert_eq!(violations(&graph).len(), 1);
    let graph = g(&[("watchdog-entrega", &["watchdog-ui"])]);
    assert_eq!(violations(&graph).len(), 1);
}

#[test]
fn downward_dependency_passes() {
    let graph = g(&[("watchdog-ui", &["watchdog-despacho", "watchdog-base", "serde"]), ("watchdog-curador", &["watchdog-todo"])]);
    assert!(violations(&graph).is_empty());
}

#[test]
fn unknown_crate_in_workspace_fails() {
    assert_eq!(violations(&g(&[("watchdog-extra", &[])])).len(), 1);
}

#[test]
fn real_workspace_respects_the_rack() {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let meta: Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut graph = BTreeMap::new();
    for p in meta["packages"].as_array().unwrap() {
        let deps = p["dependencies"].as_array().unwrap().iter()
            .filter(|d| d["kind"].is_null()) // so dependencias normais (dev-deps nao contam)
            .map(|d| d["name"].as_str().unwrap().to_string()).collect();
        graph.insert(p["name"].as_str().unwrap().to_string(), deps);
    }
    assert_eq!(graph.len(), 8, "esperados 7 gavetas + binario: {graph:?}");
    assert_eq!(violations(&graph), Vec::<String>::new());
}

// -- Quem digita num pane (spec #66, "Entrega fecha a frente"; ticket #72) ---------------------------------------
// Colar, teclar e ler o compositor pertencem a Entrega. A unica excecao e o envio do Religar, nomeada aqui ate o
// Vini decidir sobre o Religar; qualquer outro crate que digite faz este teste falhar.
const TYPING: [&str; 7] = ["send-text", "send-keys", "\"prompt\"", "paste(", "press(", "religar_steps", "composer_rows"];
const RELIGAR_EXCEPTION: &str = "crates/despacho/src/relink.rs";

/// Remove comentarios de linha, para que a prosa de um modulo nao conte como codigo.
fn code_of(text: &str) -> String {
    text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// Cada arquivo de `src/` que digita num pane sem ser da Entrega nem a excecao do Religar.
fn typists(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .filter(|(path, _)| !path.starts_with("crates/entrega/") && path != RELIGAR_EXCEPTION)
        .filter_map(|(path, text)| {
            let code = code_of(text);
            TYPING.iter().find(|t| code.contains(*t)).map(|t| format!("{path}: digita num pane (`{t}`) fora da Entrega"))
        })
        .collect()
}

fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, root, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, std::fs::read_to_string(&path).unwrap()));
        }
    }
}

fn sources_of_the_workspace() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for krate in std::fs::read_dir(root.join("crates")).unwrap() {
        let src = krate.unwrap().path().join("src");
        if src.is_dir() {
            walk(&src, &root, &mut files);
        }
    }
    files
}

#[test]
fn a_crate_other_than_the_entrega_that_pastes_or_presses_keys_fails() {
    let intruder = vec![("crates/ui/src/x.rs".to_string(), "api.call([\"pane\", \"send-text\", p, t]);".to_string())];
    assert_eq!(typists(&intruder).len(), 1);
    let loose = vec![("crates/curador/src/y.rs".to_string(), "use watchdog_entrega::religar_steps::paste;".to_string())];
    assert_eq!(typists(&loose).len(), 1);
    // a Entrega e a excecao nomeada do Religar passam; um comentario que cita o comando nao conta
    let allowed = vec![
        ("crates/entrega/src/delivery.rs".to_string(), "api.call([\"pane\", \"send-text\"]);".to_string()),
        (RELIGAR_EXCEPTION.to_string(), "paste(api, pane, &text)?;".to_string()),
        ("crates/ui/src/z.rs".to_string(), "// o kit nao usa send-text".to_string()),
    ];
    assert!(typists(&allowed).is_empty());
}

#[test]
fn only_the_entrega_and_the_named_religar_exception_type_into_a_pane() {
    let files = sources_of_the_workspace();
    assert!(files.iter().any(|(p, _)| p == RELIGAR_EXCEPTION), "a excecao nomeada precisa existir; se o Religar saiu, apague-a daqui");
    assert_eq!(typists(&files), Vec::<String>::new());
}

// -- Roteamento por gaveta (spec #66, linhas 44, 119 e 132; ticket #74) -----------------------------------------
// Linha 132: "nenhuma gaveta alem do binario menciona o encaminhamento ao Python". Linha 119: "a lista central de
// subcomandos servidos ... da lugar a uma tabela montada no binario, que e o unico lugar que conhece o Python".
const FORWARDING: [&str; 3] = ["forward", "watchdog_py_entry", "watchdog_python"];
const BINARY: &str = "crates/watchdog/";

/// Cada arquivo de `src/` fora do binario cujo codigo (sem comentarios) menciona o repasse ao Python.
fn forwarders(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .filter(|(path, _)| !path.starts_with(BINARY))
        .filter_map(|(path, text)| {
            let code = code_of(text).to_lowercase();
            FORWARDING.iter().find(|t| code.contains(*t)).map(|t| format!("{path}: menciona o repasse ao Python (`{t}`)"))
        })
        .collect()
}

#[test]
fn a_crate_other_than_the_binary_that_mentions_forwarding_to_python_fails() {
    let intruder = vec![("crates/ui/src/x.rs".to_string(), "enum Outcome { Forward }".to_string())];
    assert_eq!(forwarders(&intruder).len(), 1);
    let env = vec![("crates/despacho/src/y.rs".to_string(), "let e = var(\"WATCHDOG_PY_ENTRY\");".to_string())];
    assert_eq!(forwarders(&env).len(), 1);
    // o binario e a prosa de um comentario passam
    let allowed = vec![
        ("crates/watchdog/src/main.rs".to_string(), "fn forward() {}".to_string()),
        ("crates/ui/src/z.rs".to_string(), "// o binario repassa ao Python".to_string()),
    ];
    assert!(forwarders(&allowed).is_empty());
}

#[test]
fn only_the_binary_knows_there_is_a_python_to_forward_to() {
    assert_eq!(forwarders(&sources_of_the_workspace()), Vec::<String>::new());
}

#[test]
fn the_binary_holds_no_central_list_of_served_subcommands() {
    // Linha 119: as palavras servidas moram nas gavetas (`SERVES`); o binario nao as repete.
    let words: Vec<&str> = [
        watchdog_todo::serve::SERVES,
        watchdog_identidade::serve::SERVES,
        watchdog_entrega::serve::SERVES,
        watchdog_despacho::serve::SERVES,
        watchdog_curador::serve::SERVES,
        watchdog_ui::serve::SERVES,
    ]
    .iter()
    .flat_map(|s| s.words.iter().copied())
    .collect();
    assert!(words.len() >= 12, "as gavetas declaram as palavras servidas: {words:?}");
    let mut seen = std::collections::BTreeSet::new();
    for word in &words {
        assert!(seen.insert(*word), "duas gavetas servem `{word}`");
    }
    for (path, text) in sources_of_the_workspace().iter().filter(|(p, _)| p.starts_with(BINARY)) {
        let code = code_of(text);
        for word in &words {
            assert!(!code.contains(&format!("\"{word}\"")), "{path} repete a palavra servida `{word}`: ela pertence a gaveta dona");
        }
    }
}
