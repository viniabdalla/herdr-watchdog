---
number: 97
title: "T70: Watchdog identifies conversations without Left Undone"
state: closed
labels: ["enhancement", "ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/97
blocked_by: [96]
updated: 2026-12-07
---

## What to build

Watchdog identifies conversations with its own code only. Nothing it runs or reads comes from Left Undone (`left-undone-herdr`, the panel app installed from `~/Projects/left-undone-herdr-handoff-v2`). The Claude Code mod also called Left Undone is not involved and is not touched.

Vini, 2026-12-07: "I don't want any dependency on Left Undone. What Watchdog uses belongs to Watchdog." Vini does not use any Left Undone panel together with Watchdog.

Today, on Linux with `left-undone` in PATH:
1. Identity: `watchdog_app/bindings.py:31` (`engine`) imports `left_undone.runtime` from the install. Watchdog's own `watchdog_app/portable_runtime.py` only recognises Codex (no Claude), which is why the LU engine is still needed. Rust already ports the engine (`rust/crates/identidade/src/engine.rs`) but only uses it when it locates the LU install (`roots.rs`).
2. Project of a conversation: `bindings.discover`/`project_for` call `left_undone.repository` and read LU's `~/.local/state/left-undone-herdr/state.db` (`project_sessions`); Rust does the same in `identidade/src/repository.rs:80`.
3. Sending: `clean_sessions.py:144` and Religar (`relink.py`, `relink_delivery.py`) call the engine's `queue`/`send`/`Binding`.
4. Companion panel: `bindings.companion`, `native_companion_alive` (`left_undone.app`), `app.reconcile_companion`, the `left_undone` slot in `layouts.py:92`, `panel_transfer.py`, `rust/crates/ui/src/layouts.rs:239`, `identidade/src/store.rs`, `ui/src/launcher.rs`.
5. Messages: "Check Herdr native registration with `left-undone list`" (`bindings.py`, `identidade/src/select.rs:31`) and "Left Undone detail:".

Behavior wanted:
- One Watchdog identity engine, Python and Rust, that verifies Claude and Codex conversations (pane, terminal, harness, native session, transcript), always used, on every platform it supports today.
- The project of a conversation comes from its transcript's initial cwd, compared as in #96. No read of LU state.
- Sending to a pane uses Watchdog's own delivery (Entrega drawer), not the LU engine.
- The companion-panel code and the `left_undone` layout slot are removed; old binding files that still carry `panes.left_undone` load and ignore it.
- `WATCHDOG_LEFT_UNDONE_ROOT`, `LEFT_UNDONE_STATE_DIR` and `lu_state` are no longer read. The `LEFT_UNDONE_ANALYZER` skip may stay as a plain environment filter, renamed or documented.
- Error messages tell Vini what Watchdog checked, never a Left Undone command.

## Acceptance criteria

- [ ] With `left-undone` removed from PATH and its state folder unreadable, Tasks, Progress, Artifacts, `watchdog list`/`status`, the leader kit and Religar recognise a Claude leader and a Codex leader (tests with the fake Herdr; manual check on wA and wR).
- [ ] `grep -rniE 'left.?undone' watchdog_app tools rust/crates --include=*.py --include=*.rs` finds no import, path, env var or message (history docs excluded).
- [ ] A binding file with `panes.left_undone` still opens its panels.
- [ ] Python and Rust return the same identities (parity suite).
- [ ] The executor tests of the Dispatch section pass.

## Does not change

Left Undone itself (code, install, state, panels) and the Claude Code Left Undone mod. Watchdog never writes to either.

Drawer: Identidade (engine, project of a conversation); Entrega (send); Painéis UI and Base (layout slot removed). Blocked by #96 (same comparison code).


## Comentários

### 2026-12-07T21:48:19Z · viniabdalla

T70 concluído: commit b19ffae + a46d736 (merges 5864da0, 391270f). Testes: cargo build/test OK; suíte Python completa OK (7 skips); 5 suítes FULL_CONTROLS OK (.watchdog/run/2026-12-07/final2-integracao.log). Aceite: com left-undone fora do PATH, `watchdog list` reconhece líder Claude (wA:p1) e Codex (wA:p25) em Python e Rust; painéis reais reconhecem os líderes Claude; grep left.?undone em watchdog_app, tools e rust/crates: 0 ocorrências.
