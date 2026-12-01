---
number: 28
title: "T23: Carry the marked tasks to the six skill buttons of Tasks"
state: open
labels: [ready-for-agent]
url: https://github.com/viniabdalla/herdr-watchdog/issues/28
parent: 24
blocked_by: []
updated: 2026-12-01
---

## Parent

#24 (local copy `docs/issues/24-spec-selecao-nos-botoes-de-skill.md`), behaviours 1 to 4. Rewritten on 2026-12-01 after an audit against the code of branch `drawers`: the defect is still there, and nothing integrated since 2026-11-25 covers it.

## The problem today

Vini marks a task in Tasks and presses a skill button. The leader receives only the command, for example `/grill-with-docs`, and Vini has to type which task he meant. The marks are never passed on: Tasks opens the preview without the selection (`watchdog_app/tasks_ui.py:920-925`) and the function that builds the command takes no tasks (`watchdog_app/matt_skills.py:28`).

## What to build

When tasks are marked, the preview of the six skill buttons (`grill-with-docs`, `to-spec`, `to-tickets`, `retro`, `code-review`, `merge-danger`) already carries them, and what the preview shows is what the leader receives. With nothing marked, every button behaves as it does today.

The command stays a single line, which is already a rule of the delivery (`matt_skills.py:67-68`). After the command and its own arguments comes one reference to the marked tasks, in this shape:

```
/grill-with-docs Tarefas marcadas em <absolute path of the TODO.md that Tasks reads>: "<title of A>" (ID <id of A>); "<title of B>" (ID <id of B>)
```

With own arguments, they come first: `/code-review <base>..<integration branch> Tarefas marcadas em …`. For Codex the prefix is `$`, as today. This shape was proposed in the rewrite, not dictated by Vini; he confirms it at acceptance, and the preview stays editable.

This ticket is done in Python, in the current Tasks. T39 (#63) ports the skills strip to Rust and is blocked by this ticket, so the port carries the same behaviour.

## Acceptance criteria

Check the preview and the message delivered to a simulated leader in an isolated terminal, with the Claude prefix and the Codex prefix, for the six skills.

- [ ] Nothing marked, cursor on a task: the usual command with its own arguments is shown and sent, with no task reference. This is today's behaviour and stays as a regression test.
- [ ] A marked, cursor on B: the preview and the delivery carry the path of the TODO.md, the title and the ID of A, and nothing of B.
- [ ] Several marked: only those tasks, in the order of the panel. Two tasks with the same title stay distinguishable by their IDs.
- [ ] The command with the task reference is one printable line in the shape above, for every skill and both prefixes.
- [ ] `code-review` keeps the commit range of the group and `to-tickets` keeps the spec path when they are available, with zero, one or several tasks marked. The existing warnings still appear when the data is missing.
- [ ] Items of the Triage group are never part of the reference: they cannot be marked (T52, #77), and a test shows that a Triage item under the cursor adds nothing.
- [ ] Enter delivers once the text shown, including after an edit. Esc closes the preview and sends nothing. Opening, cancelling and sending leave the marks and the group as they were.
- [ ] Leader's composer busy: when the delivery is saved to continue in the background, the skill preview closes and the notice says the delivery is saved and must not be sent again, as Despachar does (`watchdog_app/dispatch.py:173-174`). A second Enter cannot save a second copy of the same command.
- [ ] Both mandatory Python suites pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.

## Read from the code, not reproduced

The busy-composer criterion comes from reading the code. The send returns "delivery saved" at the deadline (`watchdog_app/pane_delivery.py:194-195`, `:404-409`), the skill delivery does not handle that case (`matt_skills.py:54-69`), and the panel only leaves the confirmation and audit screens by itself after an error (`tasks_ui.py:1264-1267`), so the skill preview would stay open with the command in it. Start with a test that reproduces the second copy. If it cannot be reproduced, report that to the leader instead of changing the code.

## Out of scope

- Despachar, Implementar aqui and Verify Leader keep their own selection rules.
- The "grande" action of spec #44, which will send the grill for a Triage item, is a later ticket of that spec.
- Folder switching: spec #25 and its tickets #26 and #27 were closed as won't do on 2026-12-01.

## Dependencies

None. Blocks T39 (#63).

## Comentários

### 2026-12-01T21:57:25Z · viniabdalla

2026-12-01: rewritten after the audit of T21, T22 and T23 against branch `drawers`. The five original criteria stand. Added: the one-line shape of the task reference, Triage items never enter, the busy-composer case (a second Enter must not save a second copy; read from the code, not reproduced), and the order with T39 (#63), which is now blocked by this ticket. The mention of folder switching left with spec #25, closed as won't do. The body is now in English, as the other open tickets.
