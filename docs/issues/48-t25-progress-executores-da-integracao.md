---
number: 48
title: "Progress mostra os executores do checkout de integração"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/48
blocked_by: []
updated: 2026-11-27
---

Part of #47

## What to build

Implementar a spec #47 inteira (cópia local `docs/issues/47-progress-executores-da-integracao.md`): o Progress lê, além do registro do projeto do painel, o `.watchdog/executors.json` do `Checkout de integração:` declarado na seção Dispatch do `AGENTS.md`, sem duplicar executores e sem escrever em nenhum registro. O prompt de unblock usa o projeto do próprio registro.

## Acceptance criteria

- [ ] Com o painel ligado ao checkout principal e um executor registrado só no checkout de integração, o executor aparece em AGENTES com aba, leva, estado e uso.
- [ ] Executor presente nas duas fontes aparece uma vez.
- [ ] Sem linha `Checkout de integração:`, ou com caminho igual ao do painel, o comportamento é o de hoje.
- [ ] Caminho inexistente ou registro ausente na integração não gera erro.
- [ ] O prompt de unblock de um executor da integração traz `--repo` com o checkout de integração.
- [ ] Nenhum `executors.json` é criado ou alterado pelo Progress.
- [ ] Testes isolados (TDD) cobrem cada item, citando as linhas da spec; as duas suítes obrigatórias passam.
