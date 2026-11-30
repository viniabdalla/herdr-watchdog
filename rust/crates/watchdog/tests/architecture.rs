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
