---
number: 86
title: "T59: Executors and the leader record every task in the task ledger"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/86
blocked_by: []
updated: 2026-12-04
---

## What to build

Every finished task lands in the machine's task ledger: each executor records its own task, and the leader records each dispatch it made plus each task it integrated or implemented itself.

Today the ledger works only through each agent's global rule (`~/.codex/AGENTS.md`, `~/.claude/CLAUDE.md`). The executor contract and `docs/dispatch.md` do not mention it. Result, 2026-12-03: group spec78 (T53–T58) left about 3 ledger records for 6 tickets, several without the ticket in the title, and the leader recorded nothing for its own dispatch until Vini asked.

The ledger command is machine-specific, so the Watchdog does not hardcode it. The project names it in the `## Dispatch` section of `AGENTS.md`, in a new optional line:

```
Registro de tarefas: `<command that reads one JSON record on stdin>`
```

On this machine the value is the `activity_client.py record` command from `~/.ai-shared/regras-memoria.md` (record JSON: `task_id`, `agent`, `task`, `model`, `status`).

The ledger has no field for project, branch or worktree (`activity_client.py` accepts exactly those five fields), so the `task` text carries them in a fixed prefix, which makes every record traceable to where the work ran:

```
<project> · <ticket> (#<issue>) · <worktree>: <one-line summary>
```

For example `herdr-watchdog · T39 (#63) · .worktrees/T39: Tasks actions served from Rust`. The leader uses the integration checkout as worktree and the leva or group in place of a single ticket when the event covers several, for example `herdr-watchdog · leva Spec49 · T39 T40 · drawers: dispatched`. `<project>` is the integration checkout's folder name; `<worktree>` is the path relative to it, or the integration branch name for the checkout itself. Real ledger fields for these may come later from the Hermes side; until then the prefix is the contract.

## Acceptance criteria

- [ ] With the `Registro de tarefas` line present, `kit abrir` writes into the executor contract one mandatory step before the `pronto` notice: record the task in the ledger with that command, the `task` text in the prefix format above (project, ticket and issue, worktree), its own model, status `concluido`, `parcial` or `falhou`, and a single UUID kept across retries; check the output has `"ok": true` and `"verified": true`. A `BLOQUEIO` that ends the task without delivery also records, as `parcial` or `falhou`.
- [ ] The `pronto` summary says the ledger record was made (or why it failed), so the leader can check it.
- [ ] Without the line, the contract is unchanged from today (byte parity with the current contract).
- [ ] The contract fills project, ticket, issue and worktree of the prefix with the real values of that executor (no placeholder left; the kit's placeholder guard covers it).
- [ ] Review contracts (Standards and Spec) also get the step when the line is present, with the round ticket (`R1-Standards`, `R1-Spec`) and the reviewer's worktree in the prefix.
- [ ] `docs/dispatch.md` tells the leader to record, with the same command: (a) each leva it opens (dispatch: group, tickets, leva); (b) each task it integrates (`Tn integrado: commit, testes`); (c) each task it implements itself in Implementar aqui; (d) each code-review round and each fix round it opens. One record per event, its own UUID, `task` text in the prefix format above.
- [ ] `docs/templates/dispatch-agents.md` and `/watchdog-setup` offer the `Registro de tarefas` line; `watchdog setup check` proposes it for projects that lack it, without writing on its own.
- [ ] The kit in Python and in Rust read the line the same way; `tests/test_kit_placeholders_parity.py` (or a sibling) covers present and absent, and the parity suite stays green.
- [ ] The executor tests of the Dispatch section pass.

## Never does

- Runs the ledger command itself from the kit; recording is the agent's step, never a side effect of opening an executor.
- Hardcodes a path, user or machine in the Watchdog code or templates.


## Comentários

### 2026-12-04T03:39:06Z · viniabdalla

T59 concluído: commit 8e771e9, integrated in ff0ff95. Executor tests: cargo build/test OK, 146 Python tests including KitParityTests against Rust. Optional Registro de tarefas line; ledger step in executor and reviewer contracts with the real prefix; leader events in docs/dispatch.md. Executor ledger record 0cf97b80 verified. Follow-up in Triagem: the prefix names the integration checkout instead of the project. Gate on drawers ff0ff95 (leva T39 T40 T41 T59): cargo build and cargo test --workspace OK; 5 full-controls files OK (60 tests); Python suite on the Office PC 1123 tests, 1 failure (test_leader_link harness-change PTY render race, passes alone twice; collision item fc9a6a01). Earlier gate at ea1597d: 4 failures from a stale fixture in test_setup_global_warning, fixed in 792434a.

**2026-12-04 — viniabdalla**

Clean gate at a7b2aba (2026-12-04): full Python suite on this PC, env -u WATCHDOG_FULL_CONTROLS WATCHDOG_BIN=rust debug binary, Ran 1123 tests, OK (skipped=7), plus cargo build/test and the 5 full-controls files OK at ff0ff95. The Office PC failure in test_leader_link harness-change also fails there at 9f3c9fd (before this leva), so it is an Office environment difference, not a regression.
