---
number: 50
title: "T26: Rust skeleton: forwarding binary, Herdr double, parity suite, architecture test"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/50
blocked_by: []
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Create the Cargo workspace with one crate per drawer (base, todo, identidade, entrega, despacho, curador, ui) plus the `watchdog` binary. The binary serves no subcommand yet: it forwards every invocation to the current Python Watchdog with the same arguments, environment, stdin/stdout/stderr and exit code. Build the single test seam from spec #49: a Herdr double on PATH (and on the socket) that records calls and simulates panes, composer, human draft, consumption and identity, and a parity suite driven by `WATCHDOG_BIN`. Add the architecture test that reads the crate graph. After this ticket, swapping the Python launcher for the Rust binary changes nothing for Vini.

## Acceptance criteria

- [ ] Running any existing subcommand through the Rust binary gives the same output and exit code as running the Python one (checked by the parity suite on at least `todo`, `kit listar`, `aviso` with a bad argument, and an unknown subcommand).
- [ ] The architecture test fails when a crate is made to depend on a same-layer or higher crate, and passes on the real workspace.
- [ ] The Herdr double can script: pane list, screen text, composer empty or with a draft, consumption after Enter, and a changed pane identity.
- [ ] Cargo build and the Rust tests run in CI-equivalent local commands documented in the README.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
