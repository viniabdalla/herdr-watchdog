# Modelo da seção Dispatch para projetos

Copie a seção abaixo para `AGENTS.md`, substitua os campos e importe esse arquivo
no `CLAUDE.md` com `@AGENTS.md` para líderes Claude.

```markdown
## Dispatch

Delegation rule: Inside Herdr (`HERDR_PANE_ID` is set), always delegate tickets to executors opened with `<watchdog-root>/watchdog kit abrir`; never use the harness's own subagents (Claude Code Agent tool or Codex sub-agents) to implement them. Outside Herdr, the kit cannot open panes: use the harness's normal subagent engine. The leader may implement a simple ticket itself ("Implementar aqui") in its own worktree, without delegating. Read `<watchdog-root>/docs/dispatch.md` before dispatching and keep the `docs/issues/` copies.

Branch de integração: `substitua-pela-branch-local`
Checkout de integração: `<caminho absoluto>`
Harness dos executores: `codex` (ou `claude`)
Modelo dos executores: `<modelo>`
Esforço dos executores: `<esforço>`
Permissões dos executores: `<perfil autorizado>`
Testes do executor: `<testes do que o executor mexeu>`
Testes da integração: `<suíte completa, uma vez por leva>`
Limites: `<arquivos, serviços e dados que os executores devem preservar>`
Sempre porta única: `<operações que exigem decisão humana>`

Use worktrees persistentes em `.worktrees/<ticket>` e arquivos de execução em
`.watchdog/run/<data>/`; mantenha ambas as pastas ignoradas pelo git.
Integre somente no checkout de integração; implemente sempre em worktrees.
O contrato de cada tarefa registra panes próprio e do líder e o comando de aviso.
O executor roda só os testes do executor; o líder roda os da integração uma vez por leva
e, se falharem, repete por tarefa. Se a suíte completa leva poucos minutos, ela pode
estar nos dois campos.
```

Optional task ledger: ask for the machine's command that reads one JSON record on
stdin. Add this line under `## Dispatch` only when configured:

```markdown
Registro de tarefas: `<command that reads one JSON record on stdin>`
```

Use `watchdog setup preview --task-ledger COMMAND` to preview it;
`setup check` proposes the missing line without writing. Omit the line if this
project has no ledger. See the dispatch standard's Task ledger section for events,
record fields and the traceable task prefix.
