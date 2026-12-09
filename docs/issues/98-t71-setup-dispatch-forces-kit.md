---
number: 98
title: "T71: watchdog setup makes the Dispatch section force the kit"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/98
blocked_by: []
updated: 2026-12-08
---

## What to build

`watchdog setup` (and the `watchdog-setup` skill that drives it) installs and keeps up to date a Dispatch section that makes leaders delegate only through the kit, in new and already prepared projects.

Seen on 2026-12-08: the TropicDesk leader (w3:p2, Claude) dispatched tickets #36/#37/#33 as Claude Code background subagents instead of with `watchdog kit abrir`; Vini caught it and the leva was redone through the kit. The leader's own report:
1. The template's opening line "Ao receber uma meta ou atualização do grupo, leia o padrão do dispatch..." reads as conditional, so a leader asked directly in chat thinks it does not apply.
2. The project's `## Dispatch` has no kit command path nor a pointer to Watchdog's `docs/dispatch.md`; those only appear inside generated contracts.
3. Nothing says when harness subagents may be used (outside Herdr only) and when the kit is mandatory (inside Herdr).
4. Contracts tell executors to read `GLOSSARY.md` (`watchdog_app/leader_kit.py:281`), which TropicDesk does not have.
TropicDesk fixed it locally (commit 947bcdb): an unconditional first paragraph in `## Dispatch` with the absolute kit command, the `docs/dispatch.md` path and the `docs/issues` copy rule, plus one line in CLAUDE.md.

Behavior wanted:
- `docs/templates/dispatch-agents.md` starts `## Dispatch` with an unconditional paragraph, in English, that states the delegation rule:
  - Inside Herdr (`HERDR_PANE_ID` is set): delegated tickets always go to executors opened with `<absolute path>/watchdog kit abrir`; never use the harness's own subagents (Claude Code Agent tool, Codex sub-agents) to implement them.
  - Outside Herdr: the kit cannot open panes, so delegate with the harness's normal subagent engine.
  - A simple ticket may be implemented by the leader itself ("Implementar aqui"), in its own worktree, without delegating.
  - Read `<absolute path>/docs/dispatch.md` before dispatching and keep the `docs/issues/` copies.
  The paths are filled with the installed Watchdog when setup writes the section.
- `watchdog setup check` reports a project whose `## Dispatch` lacks that paragraph, or whose paths point to a missing Watchdog, and exits 1 with the line to add.
- `watchdog setup preview/apply` adds or refreshes only that paragraph in an existing `## Dispatch`, preserving every other line the project wrote.
- The executor contract names `GLOSSARY.md` only when the project has it; `setup check` warns when it is missing.
- The `watchdog-setup` skill says how to run it on an already prepared repo to bring it up to date.

## Acceptance criteria

- [ ] A new project prepared by `watchdog setup apply` has the unconditional paragraph, in English, with the three cases (inside Herdr: kit only; outside Herdr: harness subagents; simple ticket: the leader itself) and the installed Watchdog's absolute paths (test).
- [ ] An existing `## Dispatch` without the paragraph: `setup check` exits 1 naming it; `apply` adds it and leaves the other lines byte for byte (test).
- [ ] A project without GLOSSARY.md gets a contract that does not tell the executor to read it, and a `setup check` warning (test).
- [ ] Python and Rust return the same `setup check` result (parity suite), if Rust serves `setup`.
- [ ] Manual: running the skill on TropicDesk and tropico-homologacoes leaves `setup check` clean.
- [ ] The executor tests of the Dispatch section pass.

## Does not change

The kit itself, the contract footer, how executors report, and the rest of `## Dispatch` (branch, model, tests).

Out of this ticket: `kit abrir` rejecting dotted tickets such as `T29.1` (separate Triagem item).


## Comentários

### 2026-12-09T01:11:26Z · viniabdalla

T71 concluído: commit 71476d3 (merge ee8c9c4; main 71c7377). Testes: cargo build/test OK; 5 suítes FULL_CONTROLS OK; suíte Python completa com 1 falha anterior às levas (test_artifacts_plugin_port, já na Triagem, não tocada pelo T71); testes do executor 186 OK + paridade (.watchdog/run/2026-12-08/t71-integracao.log). O modelo do Dispatch abre com a regra de delegação em inglês (no Herdr só pelo kit; fora do Herdr, subagentes do harness; ticket simples o líder implementa), com caminhos absolutos da instalação; setup check acusa o parágrafo ausente e apply o acrescenta preservando o resto; contrato só cita GLOSSARY.md quando existe. Manual: setup apply no tropico-homologacoes -> check current (commit 7579177). TropicDesk ficou com o ajuste local 947bcdb, por escolha do Vini. Binário release instalado recompilado.
