//! Apoio dos testes de interoperabilidade (T34): abre um Religar pelo lado Rust (Despacho `start`, que pede
//! o pedido a Identidade e prepara o envio), para o Python confirmar. Nao faz parte do produto.
//! Uso: `relink_begin <projeto> <pane>`; o ambiente e o do `watchdog` (HERDR_BIN_PATH, WATCHDOG_STATE_DIR...).
use std::path::PathBuf;
use watchdog_base::disk::StateRoot;
use watchdog_base::herdr::Herdr;
use watchdog_base::panelock::PaneLocks;
use watchdog_despacho::relink::Delivery;
use watchdog_entrega::Entrega;
use watchdog_identidade::engine::Engine;
use watchdog_identidade::relink::{Origin, Relink};
use watchdog_identidade::store::Store;
use watchdog_identidade::{discover, pathx, Context};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = |name: &str| std::env::var_os(name);
    let home = PathBuf::from(env("HOME").unwrap());
    let repo = pathx::resolve(std::path::Path::new(&args[0]));
    let context = Context { home: home.clone(), left_undone_state: PathBuf::from(env("LEFT_UNDONE_STATE_DIR").unwrap()) };
    let bin = env("HERDR_BIN_PATH").unwrap();
    let herdr = Herdr::new(bin.clone(), None);
    let engine = Engine::new(&herdr, &context);
    let (candidates, _) = discover(&engine, &repo).unwrap();
    let old = candidates.into_iter().find(|b| b.pane == args[1]).expect("no such conversation");
    let state = StateRoot::from_env_values(env("WATCHDOG_STATE_DIR").as_deref(), env("XDG_STATE_HOME").as_deref(), Some(home.as_os_str()));
    let store = Store::new(state.path());
    // O mesmo estado inicial que o Python grava ao abrir o vinculo (`Store.load` + `save`).
    let initial = serde_json::json!({"version": 1, "repo": repo.to_string_lossy(), "binding": old.to_json(), "panes": {},
                                     "yazi_client_id": "1", "layout": 2});
    store.save(&old, &initial).unwrap();
    let sources = ["HERDR_BIN_PATH", "HERDR_SOCKET_PATH", "HERDR_SESSION"]
        .iter().filter_map(|k| env(k).map(|v| (k.to_string(), v.to_string_lossy().into_owned()))).collect();
    let relink = Relink { state_root: state.path().to_path_buf(), engine: &engine, codex_thread_id: None, sources };
    let entrega = Entrega {
        locks: PaneLocks::from_env_values(env("XDG_STATE_HOME").as_deref(), Some(home.as_os_str()), env("HERDR_SOCKET_PATH").as_deref()),
        herdr_bin: bin,
        watcher: None,
    };
    let delivery = Delivery { entrega: &entrega, engine: &engine, state_root: state.path().to_path_buf(), home };
    let origin = Origin { file: store.file(&old), binding: old.clone(), repo };
    match delivery.start(&relink, &origin, &old, None) {
        Ok(reference) => println!("{reference}"),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
}
