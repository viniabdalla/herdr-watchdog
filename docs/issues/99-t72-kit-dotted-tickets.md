---
number: 99
title: "T72: kit abrir accepts sub-issue tickets with a dot (T29.1)"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/99
blocked_by: []
updated: 2026-12-09
---

## What to build

`watchdog kit abrir` accepts sub-issue tickets with a dot, such as `T29.1`, in Python and Rust.

Seen on 2026-12-08, reported by the TropicDesk leader at Vini's request: `watchdog kit abrir --ticket T29.1` fails with "Ticket deve ser um identificador simples", although sub-issues are named that way. The check is `watchdog_app/leader_kit.py:296` (`[A-Za-z0-9][A-Za-z0-9_-]{0,39}`) and `rust/crates/despacho/src/kit.rs:417-423`.

Behavior wanted:
- A ticket may contain `.` between other allowed characters: `T29.1`, `T29.1.2`.
- Still refused: a leading or trailing dot, `..`, a `.lock` suffix, `/`, spaces, more than 40 characters. The branch `watchdog/<id>/<ticket>` and the worktree `.worktrees/<ticket>` stay valid git names.
- The refusal names the allowed characters (letters, digits, `_`, `-`, `.` inside).
- Every other kit command that takes the ticket (`fechar`, `encerrar --concluida 'T29.1|...'`, notices) handles the dotted name.

## Acceptance criteria

- [ ] `kit abrir --ticket T29.1` opens the executor with branch `watchdog/<id>/T29.1` and worktree `.worktrees/T29.1` (test, Python and Rust).
- [ ] `.T1`, `T1.`, `T1..2`, `T1.lock` and `T1/2` are refused with the new message (test, Python and Rust).
- [ ] `kit fechar` and `kit encerrar` work with a dotted ticket (test).
- [ ] Python and Rust give the same result for these cases (parity suite, `-k` for the kit classes).
- [ ] The executor tests of the Dispatch section pass.

## Does not change

Ticket length limit, branch and worktree layout, the contract text, and how the TODO titles tickets.
