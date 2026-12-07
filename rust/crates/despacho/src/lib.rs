//! Gaveta `despacho` (DRAWERS.md, secao 2, L3): o protocolo com o lider e os executores.
//! Serve o aviso do executor (`watchdog aviso ... pronto|BLOQUEIO`, T30): porta de
//! `watchdog_app/notice.py` mais a marca no registro `.watchdog/executors.json` (versao 1), que
//! o Python faz por `leader_kit.mark_notice`. O aviso mora aqui porque conhece o registro; a
//! Entrega so recebe o texto e o pane. E serve o kit do executor (T32): `kit abrir|listar|checar|encerrar`
//! (`kit`, argumentos em `kit_args`), que cria worktree, branch, aba e pane, entrega o contrato de
//! `docs/dispatch.md` e guarda o mesmo registro.
//!
//! O envio do Religar (T34) mora em `relink`: a Identidade abre o pedido e devolve o texto, o Despacho o
//! envia pela Entrega.
//!
//! Nunca faz: digitar num pane sem passar pela Entrega (o unico texto que o kit entrega direto e o
//! contrato ao pane que acabou de criar, com a trava do pane presa, como o Python); editar o TODO.md sem
//! passar pela gaveta TODO (so le a foto); fazer push, deploy ou merge na branch principal; usar o Curador.
pub mod aviso;
pub mod kit;
pub mod kit_args;
pub mod registry;
pub mod progress;
pub mod relink;
pub mod religar_command;
pub mod serve;

pub mod selection;

pub mod skills;
pub mod checkpoint;

pub mod project_deliveries;
