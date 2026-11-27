---
number: 46
title: "Tasks só sai com Ctrl-Q, com confirmação sim/não"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/46
blocked_by: []
updated: 2026-11-27
---

Part of #45

## What to build

Implementar a spec #45 inteira (cópia local `docs/issues/45-tasks-sai-so-com-ctrl-q.md`) no painel Tasks (`watchdog_app/tasks_ui.py`): Esc e `q` deixam de fechar o painel; só Ctrl-Q (tecla ou botão **[Quit Ctrl-Q]**) sai, sempre depois da confirmação "Sair do Tasks? [Sim y] [Não n]". Esc continua cancelando diálogos e subtelas. Os outros painéis não mudam.

## Acceptance criteria

- [ ] Esc na lista principal não fecha o Tasks; Esc em diálogos e subtelas continua cancelando.
- [ ] `q` não fecha o Tasks em nenhum modo, incluindo `relink_wait` e tela pequena.
- [ ] Ctrl-Q e o botão **[Quit Ctrl-Q]** abrem a confirmação; `y` fecha, `n`/Esc voltam ao estado anterior intacto.
- [ ] A confirmação funciona na tela pequena e durante `relink_wait`.
- [ ] Ctrl-Q chega ao painel num pane real do Herdr (IXON desligado), e o estado do terminal é restaurado ao sair.
- [ ] Os outros painéis continuam saindo com `q`/Esc.
- [ ] README/ajuda atualizados onde citam `q` para sair do Tasks.
- [ ] Testes isolados (TDD) cobrem cada item, citando as linhas que fixam o comportamento; as duas suítes obrigatórias passam.
