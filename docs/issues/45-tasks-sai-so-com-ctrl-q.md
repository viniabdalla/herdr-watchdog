---
number: 45
title: "Spec: Tasks só sai com Ctrl-Q, com confirmação sim/não"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/45
blocked_by: []
updated: 2026-11-27
---

## Problema

Em 2026-11-27 o Vini fechou o painel **WATCHDOG / TASKS** sem querer ao apertar Esc na lista principal. Hoje Esc, `q` e o botão **[Quit q]** fecham o painel na hora, sem confirmação (`watchdog_app/tasks_ui.py`: `handle`, ramo `escape` com `mode == 'tasks'` retorna `False`; `elif key == 'q': return False`; `relink_wait` e tela pequena retornam `key != 'q'`). O pane volta para um shell, e o texto ditado em seguida cai no shell.

## Solução

No Tasks, só **Ctrl-Q** sai, e sempre depois de uma confirmação sim/não.

Antes / depois, na lista principal:

```
Esc          → fecha o painel         →  não faz nada
q            → fecha o painel         →  não faz nada
[Quit q]     → fecha o painel         →  vira [Quit Ctrl-Q] e abre a confirmação
Ctrl-Q       → (nada)                 →  abre a confirmação
```

Confirmação:

```
Sair do Tasks?   [Sim y]  [Não n]
y / clique em Sim  → fecha o painel
n / Esc / clique em Não → volta para onde estava, sem mudar seleção, cursor ou modo
```

## Histórias de usuário

1. Como Vini, quero que Esc e `q` nunca fechem o Tasks, para não perder o painel por acidente.
2. Como Vini, quero sair só com Ctrl-Q (tecla ou botão), sempre com uma pergunta sim/não antes.
3. Como Vini, quero que Esc continue cancelando diálogos e subtelas como hoje.

## Decisões de implementação

- **Escopo:** só o painel Tasks (`watchdog_app/tasks_ui.py`). Progress, Artifacts, Files e o monitor de agentes (Agents) continuam saindo com `q`/Esc.
- **Esc:** na lista principal (`mode == 'tasks'`), passa a ser ignorado. Nos outros modos, continua cancelando e voltando para `tasks`, como hoje (inclusive o cancelamento do `relink_wait`).
- **`q`:** deixa de sair em todos os modos, inclusive em `relink_wait` e na tela pequena (`h < 10 or w < 24`).
- **Ctrl-Q (`'\x11'`):** abre a confirmação de saída em qualquer modo, inclusive `relink_wait` e tela pequena. Na tela pequena, a pergunta cabe em uma linha.
- **Confirmação:** um modo próprio (por exemplo `quit_confirm`) que guarda o modo e o `pending` anteriores e os restaura ao responder "não". `y` sai; `n` e Esc cancelam. Outras teclas são ignoradas enquanto a pergunta está aberta.
- **Botão:** o rótulo `Quit q` vira `Quit Ctrl-Q` nas duas faixas (controles padrão e completos). O clique abre a confirmação, igual ao Ctrl-Q.
- **Terminal:** Ctrl-Q pode ser engolido pelo controle de fluxo do TTY (XON). O painel desliga o IXON (por exemplo `curses.raw()` ou `termios`) enquanto roda e restaura o estado ao sair, para a tecla chegar ao app. Ctrl-C continua com o comportamento atual.
- **Ajuda/README:** atualizar o texto que cita `q` para sair do Tasks.

## Critérios de aceite

- [ ] Esc na lista principal não fecha o Tasks; Esc em diálogos e subtelas continua cancelando.
- [ ] `q` não fecha o Tasks em nenhum modo, incluindo `relink_wait` e tela pequena.
- [ ] Ctrl-Q e o botão **[Quit Ctrl-Q]** abrem a confirmação; `y` fecha, `n`/Esc voltam ao estado anterior intacto.
- [ ] A confirmação funciona na tela pequena e durante `relink_wait`.
- [ ] Ctrl-Q chega ao painel num pane real do Herdr (IXON desligado), e o estado do terminal é restaurado ao sair.
- [ ] Os outros painéis continuam saindo com `q`/Esc.
- [ ] Testes isolados (TDD) cobrem cada item acima, citando as linhas que fixam o comportamento; as duas suítes obrigatórias passam (com e sem `WATCHDOG_FULL_CONTROLS`).
