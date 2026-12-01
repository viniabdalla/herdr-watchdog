---
number: 25
title: "Spec: Trocar pasta no Tasks"
state: closed
labels: [wontfix]
url: https://github.com/viniabdalla/herdr-watchdog/issues/25
blocked_by: []
updated: 2026-12-01
---

# Trocar pasta no Tasks

1. O Tasks define a pasta da aba. **Trocar pasta** lista as worktrees do repositório do Tasks com `git worktree list` e marca a pasta atual. Para voltar, escolha a pasta original na mesma lista.
2. Progress, Artifacts e Yazi seguem o Tasks da mesma aba. Ao trocar de pasta, os quatro painéis passam a usar a pasta escolhida, cada um no mesmo pane.
3. O líder já ligado continua ligado. **Despachar** entrega à mesma conversa e inclui o caminho atual do Tasks. **Religar** mantém a conferência de identidade que já faz hoje. Toda recusa de religação, troca de pasta ou despacho mostra na tela o motivo em uma frase e indica o próximo passo. Exemplo de recusa ao religar: “Não religuei: este líder começou em git-todo e o Tasks está em git-todo-rumo. Volte o Tasks para git-todo ou abra um líder em git-todo-rumo.”
4. A pasta escolhida persiste ao reabrir o Watchdog. Nenhuma dessas ações grava no `state.db` ou altera painéis de outras abas.

## Aceite

- **(a)** Trocar a pasta no Tasks muda os quatro painéis da aba nos mesmos panes. Despachar entrega à mesma conversa com o caminho novo.
- **(b)** Reabrir o Watchdog mantém a pasta escolhida. Escolher a original na mesma lista faz os painéis voltarem.
- **(c)** Toda recusa mostra o motivo e o próximo passo. Os painéis de outra aba e o `state.db` ficam intactos.

## Comentários

### 2026-12-01T21:54:24Z · viniabdalla

Closed as won't do (Vini, 2026-12-01), together with its tickets #26 (T21) and #27 (T22).

- The project has one live `TODO.md`: the one in the integration checkout. The leader is its only editor, executor worktrees keep frozen copies, and `main` receives it on merge. Vini never needs to read the `TODO.md` of another worktree, so switching the tab's folder has no use.
- The other problem this spec addressed is solved since spec #66: the folder of the leader's pane no longer gates a send (`watchdog_app/actions.py:124-126`, test `tests/test_pane_link.py:130-137`), and "Trocar líder" replaced Religar.
- Nothing of this spec was implemented.

Left open, outside this spec: spec #44 still names #25 as a premise in two sentences.
