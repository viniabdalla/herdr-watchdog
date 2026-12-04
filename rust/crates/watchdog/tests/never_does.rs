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

/// As operacoes do Herdr (da Base) que um crate chama: `api.<operacao>(` e `herdr.<operacao>(`.
fn herdr_operations(text: &str, all: &[&str]) -> Vec<String> {
    let mut found = vec![];
    for operation in all {
        if text.contains(&format!(".{operation}(")) {
            found.push(operation.to_string());
        }
    }
    found
}

/// Toda operacao com nome que a Base oferece sobre o Herdr (`crates/base/src/herdr.rs`).
const ALL_HERDR_OPERATIONS: [&str; 22] = [
    "agent_focus", "pane_close", "agent_get", "agent_list", "screen_ansi", "screen_text", "pane_get", "pane_list", "process_info", "paste", "press", "pane_split_down",
    "tab_create", "tab_focus", "pane_rename", "pane_run", "pane_move", "pane_swap", "agent_start", "report_agent_session", "open_picker", "checked",
];

#[test]
fn despacho_types_into_panes_only_through_the_entrega_and_never_pushes_or_uses_the_curador() {
    // DRAWERS.md Despacho: "digitar num pane sem passar pela Entrega", "fazer push, deploy ou merge", "usar o Curador".
    // T32: o kit abre o pane do executor pelo Herdr da Base, entrega o contrato pela porta de envio da Entrega e nunca digita texto ou teclas (`send-text`, `send-keys`); o aviso segue pela Entrega.
    // T34: o Religar e digitado so pela Entrega (`paste`/`press`); leituras do pane para validar o alvo sao permitidas.
    let text = code(&sources("despacho"));
    for forbidden in ["send-text", "send-keys", "\"push\"", "\"merge\"", "watchdog_curador"] {
        assert!(!text.contains(forbidden), "despacho mentions {forbidden}");
    }
    assert!(!manifest("despacho").contains("watchdog-curador"));
    assert!(text.contains("watchdog_entrega"), "the notice goes through the Entrega");
    let kit = code(&fs::read_to_string(crate_dir("despacho").join("src/kit.rs")).unwrap());
    // Spec #66, historia 36: o contrato entra pela porta de envio da Entrega (que segura a trava do pane),
    // nunca por `agent prompt` nem por passos soltos.
    assert!(!kit.contains("\"prompt\"") && !kit.contains("context.locks.hold(&pane_id"), "o kit nao digita nem segura a trava do pane");
    // #93 L23: the confirming send persists the receipt even when a held contract finishes later.
    let sends = kit.matches("send(&entrega, &pane_id").count()
        + kit.matches("send_confirming(&entrega, &pane_id").count();
    assert_eq!(sends, 1, "o contrato sai pela porta de envio da Entrega");
    assert!(text.contains("paste(api") && text.contains("press(api"), "the Religar is typed by the Entrega");
    // Spec #66, "Herdr com operacoes com nome" (ticket #73): o Despacho so pede ao Herdr o que lhe cabe, por operacoes
    // da Base (ler agente, panes e processo; dividir, criar aba e iniciar o agente do kit).
    let operations = herdr_operations(&text, &ALL_HERDR_OPERATIONS);
    assert!(!operations.is_empty());
    for operation in operations {
        assert!(
            ["agent_get", "process_info", "pane_get", "pane_list", "pane_split_down", "tab_create", "agent_start", "checked", "pane_close"].contains(&operation.as_str()),
            "despacho calls the Herdr operation `{operation}` itself"
        );
    }
}

#[test]
fn identidade_never_types_into_a_pane_and_depends_on_no_delivery_crate() {
    // DRAWERS.md Identidade: "digitar em pane: quem envia o comando do Religar e o Despacho, pela Entrega";
    // issue #58: "The Identity crate makes no pane-send call". Its only Herdr mutation announces the proven session.
    let text = code(&sources("identidade"));
    for forbidden in ["send-text", "send-keys", "agent prompt", "plugin pane", "pane run", "watchdog_entrega", "watchdog_despacho", "paste(", "press("] {
        assert!(!text.contains(forbidden), "identidade mentions {forbidden}");
    }
    let deps = manifest("identidade");
    assert!(!deps.contains("watchdog-entrega") && !deps.contains("watchdog-despacho"), "{deps}");
    assert!(text.contains(".report_agent_session("), "the proven session is announced, which is not typing");
}

#[test]
fn despacho_never_edits_the_todo_file() {
    // DRAWERS.md Despacho: "editar o TODO.md sem passar pela gaveta TODO". O kit so le a foto do TODO (encerrar).
    let text = code(&sources("despacho"));
    assert!(!text.contains("edit::") && !text.contains("migrate::"), "o Despacho nao edita o TODO");
    let progress = code(&fs::read_to_string(crate_dir("despacho").join("src/progress.rs")).unwrap());
    for mutation in ["write_atomic", "replace_via_exchange", "fs::write", "remove_file"] {
        assert!(!progress.contains(mutation), "Progress only names TODO.md in the Unblock prompt: {mutation}");
    }
    assert!(!text.contains("long_run::save") && !text.contains("long_run::reset"), "group identities and persistence belong to TODO");
    let selection = code(&fs::read_to_string(crate_dir("despacho").join("src/selection.rs")).unwrap());
    assert!(!selection.contains("join(\"TODO.md\")"), "selection delegates TODO paths to its drawer");
}

#[test]
fn base_panelock_stays_inside_the_pane_locks_folder() {
    // DRAWERS.md Base: "gravar fora da pasta do proprio Watchdog". A trava so cria arquivos em `pane-locks`.
    let text = code(&fs::read_to_string(crate_dir("base").join("src/panelock.rs")).unwrap());
    assert!(text.contains("herdr-watchdog/pane-locks"));
    assert!(!text.contains("fs::write") && !text.contains("remove_file"));
}

#[test]
fn entrega_recovery_decisions_never_type_into_a_pane_or_ack_on_their_own() {
    // DRAWERS.md Entrega: "reenviar uma entrega incerta", "apagar ou sobrescrever rascunho de pessoa".
    // reconcile, queue-snapshot, resolve-queue e recover-notice so arquivam, reabrem ou fecham registros;
    // so `resume` (advance) fala com o pane, e a colagem so existe em `delivery.rs`.
    let text = code(&fs::read_to_string(crate_dir("entrega").join("src/recovery.rs")).unwrap());
    for forbidden in ["send-text", "send-keys", "\"send\""] {
        assert!(!text.contains(forbidden), "recovery.rs mentions {forbidden}");
    }
    let ui = code(&sources("ui"));
    assert!(!ui.contains("send-text") && !ui.contains("send-keys"), "the ui drawer only routes");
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

#[test]
fn progress_uses_drawer_fronts_without_generation_one_or_frozen_controls() {
    // Spec #49 L54-56, L96; DRAWERS.md L240-246: UI only renders, never types or reads generation 1.
    let progress = code(&fs::read_to_string(crate_dir("ui").join("src/progress.rs")).unwrap());
    for forbidden in ["executors.json", "RunStore", "mission", "clean_sessions", "audit_ui", "write_atomic", "replace_via_exchange", "parse_binding", "verify_panel_binding", ".paste(", ".press("] {
        assert!(!progress.contains(forbidden), "Progress crossed a drawer boundary: {forbidden}");
    }
    assert!(progress.contains("watchdog_entrega::send("));
    assert!(progress.contains("watchdog_identidade::progress::current("));
    assert!(progress.contains("WATCHDOG_FULL_CONTROLS"));
}

#[test]
fn tasks_only_presents_the_lower_drawers_decisions() {
    // #49 lines 78, 88, 90, 94–95; DRAWERS.md UI "Never does":
    // no TODO edits, pane typing, generation-1 reads or saved identity proof.
    let tasks = code(&fs::read_to_string(crate_dir("ui").join("src/tasks.rs")).unwrap());
    for forbidden in ["std::fs", "serde_json", "long_run::", "Binding", "mission", "RunStore", "parse_binding", "write_atomic", "edit::", "migrate::", "paste(", "press(", "composer("] {
        assert!(!tasks.contains(forbidden), "Tasks owns a lower-drawer decision: {forbidden}");
    }
    assert!(tasks.contains("context.preview(") && tasks.contains("context.deliver("));
    assert!(tasks.contains("WATCHDOG_FULL_CONTROLS") && tasks.contains("Answer::NotMine"));
}

#[test]
fn artifacts_and_plugin_entry_route_to_lower_drawers_without_typing_or_saved_identity_proof() {
    // Spec #49 L57/L63/L78/L88 and #66 pane link; DRAWERS.md UI "Never does".
    for file in ["artifacts.rs", "plugin_panel.rs"] {
        let text = code(&fs::read_to_string(crate_dir("ui").join("src").join(file)).unwrap());
        for forbidden in ["send-text", "send-keys", ".paste(", ".press(", "composer(", "RunStore", "mission", "TODO.md", "edit::", "verify_panel_binding", "session_of", "source_digest", "evidence_tail"] {
            assert!(!text.contains(forbidden), "{file} crossed a drawer boundary: {forbidden}");
        }
        assert!(text.contains("WATCHDOG_FULL_CONTROLS") && text.contains("Answer::NotMine"));
    }
    let panel = code(&fs::read_to_string(crate_dir("ui").join("src/artifacts.rs")).unwrap());
    assert!(panel.contains("watchdog_curador::panel::evidence(") && panel.contains("watchdog_curador::panel::reveal("));
    let plugin = code(&fs::read_to_string(crate_dir("ui").join("src/plugin_panel.rs")).unwrap());
    assert!(plugin.contains("link::leader_binding(") && plugin.contains("link::canonical_stem("));
}
