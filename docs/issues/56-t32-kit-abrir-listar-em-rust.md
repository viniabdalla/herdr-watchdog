---
number: 56
title: "T32: Serve `kit abrir`, `listar`, `checar` and `encerrar` from Rust"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/56
blocked_by: [54, 51]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port the executor side of the leader kit into the Despacho: create the worktree and branch from the integration branch, open the executor pane in the wave tab, deliver the contract (own pane and leader pane) through the Entrega, retain it under the run folder, and keep `.watchdog/executors.json` version 1 unchanged. Git, command and boot-id helpers come from the Base, not from generation 1.

## Acceptance criteria

- [ ] `kit abrir`, `listar`, `checar` and `encerrar` keep arguments, output and exit codes (story 20), checked by parity against the Herdr and git doubles.
- [ ] The executor registry written by Rust is read unchanged by the Python Progress, and the reverse (story 21).
- [ ] Without the `## Dispatch` section in AGENTS.md (branch, model, effort), nothing is opened.
- [ ] The contract text is the one from `docs/dispatch.md`, byte for byte (story 19).
- [ ] No push appears in the git double's log.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
