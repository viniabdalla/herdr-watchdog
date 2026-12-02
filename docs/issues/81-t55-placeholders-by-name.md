---
number: 81
title: "T55: Setup and kit name unfilled placeholder fields"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/81
blocked_by: []
updated: 2026-12-02
---

## Parent

#78

## What to build

A template placeholder left in a prepared project is reported by name. `watchdog setup check` lists each Dispatch field and each TODO.md header field that still holds a `<...>` placeholder and exits non-zero. `watchdog kit abrir` says the Dispatch field still holds a placeholder instead of a misleading validation error (Python and Rust). The setup gains `--limits` and `--always-ask` to fill `Limites` and `Sempre porta única`. See spec #78 (audit F5).

## Acceptance criteria

- [ ] Setup with no answers: `setup check` names every placeholder field and exits 1.
- [ ] Setup with every answer, including `--limits` and `--always-ask`: `setup check` is current and exits 0.
- [ ] `kit abrir` with `Esforço dos executores: <esforço>` fails naming that field as a placeholder; same output from Python and Rust (kit parity test).
- [ ] The `/watchdog-setup` skill asks for the two new fields with the others.
- [ ] Both mandatory suites and `rust/check.sh` pass.

## Blocked by

None (can start immediately).


## Comentários

### 2026-12-02T22:51:38Z · viniabdalla

T55 concluído: commit f4db3af, integrated in drawers 556f935. Executor (sanitized, serialized): default and full-controls suites 1070 tests each OK, rust/check.sh OK; after merging 038b795, 39 focused cases PASS. Leader on 556f935 under the suite lock: kit placeholder parity and project setup tests OK with Python and Rust. setup check names each <...> field in Dispatch and the TODO header and exits 1; kit abrir names the Dispatch field holding a placeholder (Python and Rust); new --limits and --always-ask.
