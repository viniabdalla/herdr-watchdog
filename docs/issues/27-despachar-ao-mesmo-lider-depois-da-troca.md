---
number: 27
title: "Despachar ao mesmo líder depois de trocar a pasta"
state: closed
labels: [wontfix]
url: https://github.com/viniabdalla/herdr-watchdog/issues/27
parent: 25
blocked_by: [26]
updated: 2026-12-01
---

## Spec

#25 · itens 3 e 4, aceites (a) e (c).

## Entrega

O líder já ligado em A continua recebendo os despachos depois que o Tasks passa para B. A mensagem identifica a pasta atual do Tasks, inclusive quando o líder já recebeu a meta do grupo.

## Aceite

- [ ] Em recursos isolados, ligar o líder em A, trocar a aba para B, marcar uma tarefa de B e confirmar o primeiro despacho. Conferir na mensagem recebida a tarefa e o caminho de B, na mesma conversa.
- [ ] Repetir com um grupo que já tem meta nessa conversa. A atualização incremental também leva o caminho de B. Ao voltar para A, o próximo despacho leva o caminho de A.
- [ ] Religar mantém a conferência de identidade. Se o líder começou em A e o Tasks está em B, uma religação recusada identifica as duas pastas e orienta voltar a A ou abrir um líder em B.
- [ ] Toda recusa de despacho ou religação explica o motivo e o próximo passo na tela. Conferir que as ações preservam os painéis da outra aba e o state.db compartilhado.

## Comentários

### 2026-12-01T21:42:15Z · viniabdalla

Decision (Vini, 2026-12-01): one `/goal` per conversation. The acceptance of this ticket will be rewritten around it; this comment records the decision so it is not lost.

**Rule**

- The leader's conversation has no open Watchdog goal: the first dispatch sends `/goal …`, as today.
- The conversation already received the goal of another folder's group, and that group is still open: send plain text, without `/goal`. Draft wording: `Grupo adicional: conclua também as tarefas do grupo do Watchdog em <group file>, acompanhadas no TODO.md de <folder>.`
- Later dispatches name the folder. Draft wording: `Grupo atualizado (<folder>): +<titles>`.

Watchdog already records, per group, which conversation received the goal (`watchdog_app/dispatch.py:33-39`) and drops the record when the group ends (`dispatch.py:66-68`). The rule needs it to look at the groups of the other folders too.

**Why: test of 2026-12-01** (Codex 0.167.0 and Claude Code 2.1.319, throwaway folders, one run per case, toy tasks, second goal sent while the agent was working)

| Case | Codex | Claude |
|---|---|---|
| Second `/goal` while the first is open | Opens "Replace goal?" (1. Replace current goal, 2. Cancel) and waits for an answer | Replaces at once, without asking; the first goal is abandoned |
| Plain text while a goal is open | Did the extra work together with the goal | Did the extra work; the goal stayed open |
| New `/goal` after the previous one completed | Starts directly, no question | Not tested |

- Measured: with the Codex "Replace goal?" question on screen, `pane_delivery.composer_of` returns `empty`.
- Inferred from the code, not run: Watchdog would therefore count that delivery as consumed while the question waits for a human.

**Accepted limits**

- Watchdog knows what it sent, not what the harness holds. A goal cleared by hand in the leader is invisible to it. After `/clear` the conversation is another one and the full goal is sent again.
- The harness goal names only the first group. Codex kept the first objective's text after the plain-text addition and marked it complete. The harness may consider the goal met while the second folder's group is still open.

Not tested: the second `/goal` with the goal open and the agent idle; choosing "Replace current goal" in Codex.

### 2026-12-01T21:54:37Z · viniabdalla

Closed as won't do (Vini, 2026-12-01), with spec #25. With one live `TODO.md` per project, a leader never serves two folders, so a dispatch does not need to name its folder. Reasons in #25.

The `/goal` test in the previous comment stays valid as a finding. With this ticket closed, its remaining use is the "Reenviar meta" button, which sends `/goal` again to a conversation whose goal may still be open: in Codex that should open "Replace goal?", which the composer reader sees as `empty`. This is inferred, not tested through the button, and is to be recorded as a Triage item by the leader.
