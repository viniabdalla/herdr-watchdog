---
number: 47
title: "Spec: Progress mostra os executores do checkout de integração"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/47
blocked_by: []
updated: 2026-11-27
---

## Problema

Em 2026-11-27 o executor T24 (Claude Haiku, pane `w0:pC`) foi aberto pelo kit e não apareceu em **AGENTES** no Progress do líder.

- O Progress lê os executores de `.watchdog/executors.json` dentro do projeto ligado ao painel (`watchdog_app/progress_agents.py:94`, `leader_kit.executors(self.repo)`). Aqui o painel está ligado ao checkout principal (`/home/tropico/Projects/herdr-watchdog`), onde esse arquivo não existe.
- O `docs/dispatch.md` manda rodar o kit com `--repo` no **checkout de integração**. O registro foi para `.worktrees/tasks-somente-leitura/.watchdog/executors.json`, junto com os 30 executores anteriores.
- Pelo Despachar do Tasks o resultado seria o mesmo, porque o líder abre os executores com o mesmo kit.

## Solução

O Progress passa a ler também o registro do checkout de integração declarado no `AGENTS.md` do projeto (`Checkout de integração:` na seção `## Dispatch`). Os executores registrados lá aparecem em AGENTES como os de hoje, com estado, aba, uso e ações. É só leitura: o kit, o lugar do registro e a orquestração não mudam.

Antes / depois, painel ligado ao checkout principal:

```
AGENTES
  Líder · w0:p1 · Ocioso            →  Líder · w0:p1 · Ocioso
  (nada)                            →  w0:t8 · Kit · T24
                                         T24 · w0:pC · Trabalhando · claude-haiku-5-5
```

## Histórias de usuário

1. Como Vini, quero ver no Progress do líder os executores abertos pelo kit no checkout de integração, sem reabrir o Watchdog em outro checkout.
2. Como Vini, quero que as ações do Progress (ir, fechar, unblock) funcionem nesses executores como nos de hoje.
3. Como Vini, quero que um projeto sem checkout de integração declarado continue funcionando como hoje.

## Decisões de implementação

- **Fontes do registro:** o registro do projeto do painel e o do `Checkout de integração:` da seção Dispatch do `AGENTS.md` do projeto. Se os dois caminhos resolvem para o mesmo lugar, lê uma vez só.
- **Sem duplicata:** um executor que aparece nas duas fontes (mesmo `id`) é mostrado uma vez.
- **Ausências:** `AGENTS.md` sem Dispatch, sem a linha, caminho inexistente ou sem `.watchdog/executors.json` não é erro: a fonte é ignorada em silêncio. Registro ilegível continua mostrando a linha "Registro de agentes · erro", como hoje, indicando a fonte.
- **Ações:** o prompt de unblock usa o projeto do próprio registro (`record['project']`) em `kit desbloquear --repo`, e não o projeto do painel (`progress_agents.py:305`).
- **Grupo do long run** (`long_run.record`) e o resto do Progress continuam lendo o projeto do painel; ficam fora deste escopo.
- **Sem escrita:** o Progress não cria, move nem altera `executors.json` em nenhuma das fontes.

## Critérios de aceite

- [ ] Com o painel ligado ao checkout principal e um executor registrado só no checkout de integração, o executor aparece em AGENTES com aba, leva, estado e uso.
- [ ] Executor presente nas duas fontes aparece uma vez.
- [ ] Sem linha `Checkout de integração:`, ou com caminho igual ao do painel, o comportamento é o de hoje.
- [ ] Caminho inexistente ou registro ausente na integração não gera erro.
- [ ] O prompt de unblock de um executor da integração traz `--repo` com o checkout de integração.
- [ ] Nenhum `executors.json` é criado ou alterado pelo Progress.
- [ ] Testes isolados (TDD) cobrem cada item, citando as linhas da spec; as duas suítes obrigatórias passam (com e sem `WATCHDOG_FULL_CONTROLS`).
