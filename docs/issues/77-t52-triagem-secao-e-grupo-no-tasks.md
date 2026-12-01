---
number: 77
title: "T52: Triage section in TODO.md, shown as a collapsible group at the top of Tasks"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/77
blocked_by: []
updated: 2026-12-01
---

## Parent

#44 (local copy `docs/issues/44-spec-triagem-no-tasks.md`). Architecture: `DRAWERS.md`. This is the first slice of the spec: the Triage section exists, is shown and is kept out of the counts. Classifying from the panel and the curator come in later tickets.

## Why now

On 2026-12-01 the NEXT list of this project's Tasks had 26 items and its whole first screen was 7 untriaged `[Bug #n]` items. The tickets that can be dispatched were below the fold.

## What to build

A `## Triagem` section in `TODO.md` for everything that is not decided yet, and a collapsible TRIAGE group at the top of the Tasks list that shows it. Items in Triage are not project tasks yet: they do not count in Progress and cannot be dispatched.

Both TODO readers change together and stay in parity: the Python one (`watchdog_app/todo.py`, which the Tasks and Progress panels use) and the Rust one (`rust/crates/todo`, which serves `watchdog todo`). The simplest shape is to keep the Triage items apart from the list of tasks that every current reader walks, so Progress, the group, the dispatch preview, the curator and the mission code keep seeing only the four state sections. The shape is your call; the criteria below are the contract.

Decisions already made by Vini (spec #44, and the mock-up he chose on 2026-12-01):

- The section heading is `## Triagem` (English alias `Triage`) and it comes before `## Em andamento`. Its items use the normal `watchdog_todo: 1` item format, with `[ ]`. `Aceite` may read "a definir na triagem".
- The group is the first group of the Tasks list and starts collapsed, as one line: `▶ TRIAGEM (9)`. Opened, it reads `▼ TRIAGEM (9)` followed by one line per item, in file order.
- Each item line ends with where it came from: `(issue)` when the title starts with `[Bug #`, otherwise `(Vini)` for `Origem: pedido-humano`, `(agente)` for `sugestao-agente` and `(legado)` for `legado-nao-confirmado`.

## Acceptance criteria

- [ ] A `watchdog_todo: 1` file with a `## Triagem` section before `## Em andamento` passes `watchdog todo validate`. A file without the section stays valid, and so does a file whose section is empty.
- [ ] A Triage item with `[x]`, a Triage item missing a required field, and an ID repeated between Triage and a state section are each refused by `watchdog todo validate`, with the line number.
- [ ] The Python and Rust readers agree on files with a Triage section: the parity suite covers at least one valid and one invalid file with the section.
- [ ] `watchdog todo status` keeps `tasks`, `open` and `done` counting only the four state sections, and reports the Triage count in a separate `triage` field.
- [ ] Tasks shows the TRIAGE group above IN PROGRESS, collapsed when the panel opens. Enter, the right and left arrows and a mouse click on the header line open and close it, and the choice holds while the panel stays open, including across a `TODO.md` reload.
- [ ] Tasks shows no TRIAGE line when the section is absent or empty.
- [ ] An open group lists each item with its origin label, and Enter on an item shows its summary as on any other task.
- [ ] Space on a Triage item selects nothing and shows a one-line notice. A Triage item never appears in a dispatch preview and never enters the group, including when its ID is passed directly.
- [ ] The NEXT, IN PROGRESS, BLOCKED and DONE counts in Tasks and the total and done counts in Progress ignore Triage items.
- [ ] Marking a task done and moving a task between state sections, on a file that has a Triage section, leaves every other byte of the file unchanged, the Triage section included.
- [ ] In a pane of about 60×14 the collapsed group takes one line and the mouse wheel still scrolls the list.
- [ ] `docs/agents/todo.md`, `docs/templates/agents-todo.md`, `docs/templates/todo.md` and the README section "Formato único do TODO.md" describe the section, with these two rules: "Pedido claro do Vini que não será concluído nesta mesma resposta vai para `## Triagem` na hora." and "an open defect issue (`[Bug #n]`) goes into `## Triagem`, not into `## Próximo`". The project preparation (#42) copies the new rule into a new project.
- [ ] `GLOSSARY.md` defines Triagem.
- [ ] Tests that pin behavior cite the line of spec #44 or of this ticket that requires it.
- [ ] Both mandatory Python suites pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script (`rust/check.sh`) passes.

## Out of scope

- The buttons `pequeno`, `grande` and `descartar`, and any edit of the Triage section from the panel (spec #44, "Ações"). Until then a Triage item moves by editing `TODO.md`.
- Curator suggestions inside the group and the end of the Review Curator screen (spec #44, "Curador").
- The retro and test rule in `docs/dispatch.md` (spec #44, "Retro e teste").
- Moving this project's own `[Bug #n]` and `[Feature]` items into `## Triagem`: `TODO.md` belongs to the leader, who does it after integration.
- The Rust port of the Tasks list (T38, #62). The group is built in the Python panel that serves Tasks today.

## Notes for the executor

- T24 (#46) is in progress and changes the quit keys in `watchdog_app/tasks_ui.py`. Keep your change to the key handling small and merge the integration branch before the last commit.
- The collapsible groups of Progress (`watchdog_app/progress_agents.py`, `▶`/`▼`) are the visual reference.
- Today both readers refuse a task under an unknown heading with "tarefa fora de seção de estado conhecida". That refusal stays for every heading other than the Triage one.
