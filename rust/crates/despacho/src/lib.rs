//! Gaveta `despacho` (DRAWERS.md, secao 2, L3): o protocolo com o lider e os executores.
//! Hoje serve o aviso do executor (`watchdog aviso ... pronto|BLOQUEIO`, T30): porta de
//! `watchdog_app/notice.py` mais a marca no registro `.watchdog/executors.json` (versao 1), que
//! o Python faz por `leader_kit.mark_notice`. O aviso mora aqui porque conhece o registro; a
//! Entrega so recebe o texto e o pane.
//!
//! O envio do Religar (T34) mora em `relink`: a Identidade abre o pedido e devolve o texto, o Despacho o
//! envia pela Entrega.
//!
//! Nunca faz: digitar num pane sem passar pela Entrega; editar o TODO.md sem passar pela gaveta
//! TODO; fazer push, deploy ou merge na branch principal; usar o Curador.
pub mod aviso;
pub mod registry;
pub mod relink;
