---
number: 93
title: "T66: Executors that started are not listed as Bloqueado after a held or failed opening"
state: closed
labels: ["bug", "ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/93
blocked_by: []
updated: 2026-12-04
---

## What to build

An executor that received its contract and is working (or already finished) is never listed under BLOQUEADOS because of how its opening went. Covers #85, #35 and the recovery half of the Triagem item "Delivery confirmation trusts an empty composer" (a813445a).

Seen again on 2026-12-04, group `triagem-t61-t65`: `kit abrir` left both contracts held in fresh Codex composers and wrote `state: "failed"`, `operation: "contract"`, `error: "Entrega parada: …"`. One Enter each started the executors; the held deliveries closed as consumed; the records stayed `failed`, so Progress listed T61 and T65 (working) and T39, T40, T41, T59 (finished the day before, with `ready.commit`) as "Bloqueado · Entr…" with `[unblock]`. The leader fixed `.watchdog/executors.json` by hand.

Cause, Python and Rust alike:
- `watchdog_app/leader_kit.py:331` turns a held contract delivery into `state='failed'`; nothing changes it when the delivery later closes.
- `leader_kit.mark_notice` (`pronto`/`BLOQUEIO`) sets `ready`/`blocked` but leaves `state == 'failed'` and `error`.
- `rust/crates/despacho/src/progress.rs:60-75` (and the Python twin) shows every `failed` record as blocked, also with the pane gone.

Behavior wanted:
- A held contract delivery is not a failed opening. When that delivery closes as consumed, the record becomes `ready` by itself (session id filled when Herdr gives it), and `kit listar` says so.
- Any notice from the executor (`pronto` or `BLOQUEIO`) proves the contract arrived: the record leaves `failed`; the old error moves to `error_history`. A `BLOQUEIO` still shows the executor as blocked, with the BLOQUEIO reason.
- A record with `ready` whose pane is gone is history, whatever its state.
- A failed record whose pane is gone and never reached `ready` is still shown, without an `[unblock]` or `[ir]` aimed at the dead pane.
- A real failure (pane missing at opening, harness not confirmed, delivery refused) still ends `failed` and shows as blocked with its reason in plain text, not raw JSON (#35).
- `kit abrir` on a held contract says the contract is held and what releases it, instead of "Abertura não confirmada"; it still never pastes twice.

Drawer: Despacho (kit, registry, progress agents); Painéis UI only draws. Python and Rust behave the same (parity suite).

## Acceptance criteria

- [ ] `kit abrir` with a held contract, then the composer empties: the record is `ready` with no hand edit, and Progress shows the executor as working, not under BLOQUEADOS.
- [ ] A record with `state: failed`, then `mark_notice(event='pronto')`, is no longer failed; its error is in `error_history`.
- [ ] A record with `state: failed`, `ready` set and its pane gone does not appear in BLOQUEADOS.
- [ ] A failed record with its pane gone and no `ready` shows no `[unblock]` or `[ir]` that targets that pane.
- [ ] A refused delivery or unconfirmed harness still ends `failed` and appears under BLOQUEADOS with a plain-text reason.
- [ ] Same outputs from Python and Rust for `kit abrir`, `kit listar` and the Progress rows above.
- [ ] The executor tests of the Dispatch section pass.

## Blocked by

None - can start immediately


## Comentários

### 2026-12-04T16:47:04Z · viniabdalla

T66 integrated in drawers (b0b95ac, branch commit 1b97a2b). Consumed receipt recovers the record to ready; pronto archives the opening error in error_history; ready + gone pane is history; failed + gone pane has no [unblock]/[ir]; real failures keep a plain-text reason; Python/Rust parity for kit abrir, kit listar and Progress rows. Tests cite #93 L23–39. Integration tests on drawers @ b0b95ac: cargo build + cargo test workspace OK; python suite 1150 tests OK (7 skipped) with the Rust binary; WATCHDOG_FULL_CONTROLS=1 suites (task_disclosure, triage, held_delivery_panels, leader_link, tasks_quit) OK. Logs: .watchdog/run/2026-12-04-leva-T61-T65-T66/.
