---
number: 51
title: "T27: Serve `watchdog todo` from Rust (Base disk, TODO drawer)"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/51
blocked_by: [50]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port the TODO drawer and the disk part of the Base so `watchdog todo` (read, validate, migration preview, render and apply) is served by Rust. Edits start from a snapshot and are refused when the file changed. Migrations stay explicit. The Rust side never reads the generation-1 run store; a migration that needs it keeps being served by Python through forwarding. Writes are atomic and stay inside Watchdog's own state folder or the project file being edited.

## Acceptance criteria

- [ ] `watchdog todo` subcommands match Python on the TODO fixtures already used by the Python tests, including the old positional format and the stable-ID format.
- [ ] An edit from a stale snapshot is refused and the file is byte-identical afterwards.
- [ ] A "Bloqueado por" reference without a single match becomes a pending human decision, never an invented blocker.
- [ ] With no generation-1 state on disk, `watchdog todo` works; the Rust TODO crate has no code path that opens the run store.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
