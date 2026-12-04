---
number: 36
title: "Explicitar despacho confirmado, modo e próximo comando para o líder"
state: open
labels: ["needs-triage"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/36
blocked_by: []
updated: 2026-11-26
---

## Problema observado

Na sessão git-todo-rumo de 26/11/2026, o usuário abriu a prévia com tarefas selecionadas e pediu implementação na conversa. O agente implementou diretamente e só abriu um revisor interno; não havia executores no Herdr/Progress. O usuário precisou perguntar “cadê os workers?”. Isso foi erro de condução do agente; não há evidência de que o Watchdog tenha perdido um despacho confirmado nessa ocorrência.

## Proposta

Tornar inequívoca a passagem de seleção/prévia para grupo confirmado e entregar ao líder, por identidade de tarefa, o modo dispatch/here, o identificador canônico do grupo e o próximo comando correto. Incluir um ponteiro curto no modelo de instruções do projeto para consultar esse contrato antes da implementação.

## Aceite

- [ ] Prévia ou cancelamento não são apresentados como execução confirmada, nem abrem workers.
- [ ] Após confirmação, a mensagem ao líder traz tarefas, modos, grupo canônico e ponteiros de aceite.
- [ ] dispatch orienta abrir um executor por tarefa no kit; here orienta worktree do próprio líder.
- [ ] Se uma tarefa já pertence ao grupo, preserva o modo existente, conforme contrato atual.
- [ ] Testes cobrem prévia, cancelamento, confirmação e modos mistos; instruções não alegam impedir tecnicamente edições feitas fora do Watchdog.

## Relação com trabalho existente

#32 trata materialização/Enter e confirmação de entrega ao Claude. Esta proposta trata clareza do contrato e do estado para humano e líder; reutilizar esse mecanismo sem duplicar sua correção.

Origem: retrospectiva da sessão git-todo-rumo, 26/11/2026.
