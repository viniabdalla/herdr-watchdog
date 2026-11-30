//! Itens "Nunca faz" das gavetas tocadas pelo T30 (DRAWERS.md, secao 2) que se provam olhando o que
//! a gaveta importa e o que seu codigo toca. Os comportamentos estao em `tests/test_parity.py`
//! (aviso) e em `rust/crates/entrega/tests/send.rs`.
use std::fs;
use std::path::{Path, PathBuf};

fn crate_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name)
}

fn sources(name: &str) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(crate_dir(name).join("src")).unwrap() {
        text.push_str(&fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    text
}

/// So o codigo, sem a ficha e os comentarios que explicam o que a gaveta nao faz.
fn code(text: &str) -> String {
    text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

fn manifest(name: &str) -> String {
    fs::read_to_string(crate_dir(name).join("Cargo.toml")).unwrap()
}

#[test]
fn entrega_does_not_know_the_kit_the_leader_the_group_or_the_todo() {
    // DRAWERS.md Entrega: "conhecer o kit, o lider, o grupo ou o TODO"; acceptance T30.
    let text = code(&sources("entrega"));
    for forbidden in ["executors", ".watchdog", "TODO.md", "watchdog_todo", "watchdog_despacho", "watchdog_identidade", "Dispatch", "AGENTS.md"] {
        assert!(!text.contains(forbidden), "entrega mentions {forbidden}");
    }
    let deps = manifest("entrega");
    assert!(!deps.contains("watchdog-todo") && !deps.contains("watchdog-despacho") && !deps.contains("watchdog-identidade"), "{deps}");
}

#[test]
fn despacho_types_into_panes_only_through_the_entrega_and_never_pushes_or_uses_the_curador() {
    // DRAWERS.md Despacho: "digitar num pane sem passar pela Entrega", "fazer push, deploy ou merge", "usar o Curador".
    let text = code(&sources("despacho"));
    for forbidden in ["send-text", "send-keys", "herdr::", "Herdr", "\"push\"", "git ", "watchdog_curador"] {
        assert!(!text.contains(forbidden), "despacho mentions {forbidden}");
    }
    assert!(!manifest("despacho").contains("watchdog-curador"));
    assert!(text.contains("watchdog_entrega"), "the notice goes through the Entrega");
}

#[test]
fn despacho_never_edits_the_todo_file() {
    // DRAWERS.md Despacho: "editar o TODO.md sem passar pela gaveta TODO".
    let text = code(&sources("despacho"));
    assert!(!text.contains("TODO.md") && !text.contains("watchdog_todo"), "the notice only writes the executor registry");
}

#[test]
fn base_panelock_stays_inside_the_pane_locks_folder() {
    // DRAWERS.md Base: "gravar fora da pasta do proprio Watchdog". A trava so cria arquivos em `pane-locks`.
    let text = code(&fs::read_to_string(crate_dir("base").join("src/panelock.rs")).unwrap());
    assert!(text.contains("herdr-watchdog/pane-locks"));
    assert!(!text.contains("fs::write") && !text.contains("remove_file"));
}

#[test]
fn paineis_ui_never_mutate_before_the_picker_ends_never_recreate_terminals_and_never_edit_the_todo() {
    // DRAWERS.md Paineis UI "Nunca faz" (T36): mudar o layout antes do Enter final do seletor; recriar terminais
    // que ja existem; editar o TODO.md ou digitar num pane. Spec #49, linhas 48 e 49 (historias 2 e 3).
    let picker = code(&fs::read_to_string(crate_dir("ui").join("src/picker.rs")).unwrap());
    assert!(!picker.contains("Herdr") && !picker.contains("herdr"), "o seletor nem recebe o Herdr");
    let layouts = code(&fs::read_to_string(crate_dir("ui").join("src/layouts.rs")).unwrap());
    for forbidden in ["\"split\"", "\"create\"", "\"run\"", "send-text", "send-keys"] {
        assert!(!layouts.contains(forbidden), "layouts nao cria terminal nem digita: {forbidden}");
    }
    let launcher = code(&fs::read_to_string(crate_dir("ui").join("src/launcher.rs")).unwrap());
    for forbidden in ["TODO.md", "watchdog_todo", "send-text", "send-keys", "watchdog_entrega", "executors.json"] {
        assert!(!launcher.contains(forbidden), "o lancador mencionou {forbidden}");
    }
}
