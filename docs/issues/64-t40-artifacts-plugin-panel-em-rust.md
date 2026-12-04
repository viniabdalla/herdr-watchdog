---
number: 64
title: "T40: Serve the Artifacts panel and the native plugin panel from Rust"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/64
blocked_by: [59, 61, 62, 75]
updated: 2026-12-04
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2). The send and the link follow spec #66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`), which replaces stories 22, 24, 26, 27 and 28 of spec #49.

## What to build

Port the Artifacts panel and the native plugin pane entry (store the leader's pane as the link before opening the screen), and point `herdr-plugin.toml` actions and panels at the binary.

## Acceptance criteria

- [ ] The Artifacts panel lists the same files as `watchdog artifacts` (story 11).
- [ ] The plugin opens the same actions and panels as today (story 17).
- [ ] The plugin panel stores the leader's pane as the link before opening the screen; no session is stored as proof (spec #66; replaces story 28 of spec #49).
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.


## Comentários

### 2026-11-30T18:56:32Z · viniabdalla

2026-11-30: rewired to spec #66. This ticket is now also blocked by T50 (#75) and ports the send and the link as spec #66 defines them (delivery by empty composer, link by pane, "Trocar líder" in place of Religar). The criteria that cited the old identity proof were rewritten.

### 2026-12-04T03:39:01Z · viniabdalla

T40 concluído: commit 9d62b44, integrated in a5994ed. Executor tests: cargo build OK, 179 Rust tests, 309 executor tests (4 skips) including ArtifactsParityTests and PluginPanelParityTests. The plugin panel stores the leader pane as the link before opening; T41 later routes the manifest through plugin-boot.py, which starts the native binary. Gate on drawers ff0ff95 (leva T39 T40 T41 T59): cargo build and cargo test --workspace OK; 5 full-controls files OK (60 tests); Python suite on the Office PC 1123 tests, 1 failure (test_leader_link harness-change PTY render race, passes alone twice; collision item fc9a6a01). Earlier gate at ea1597d: 4 failures from a stale fixture in test_setup_global_warning, fixed in 792434a.

**2026-12-04 — viniabdalla**

Clean gate at a7b2aba (2026-12-04): full Python suite on this PC, env -u WATCHDOG_FULL_CONTROLS WATCHDOG_BIN=rust debug binary, Ran 1123 tests, OK (skipped=7), plus cargo build/test and the 5 full-controls files OK at ff0ff95. The Office PC failure in test_leader_link harness-change also fails there at 9f3c9fd (before this leva), so it is an Office environment difference, not a regression.
