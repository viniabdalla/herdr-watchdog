---
number: 37
title: "Unificar validação de Dispatch e grupo entre prévia e kit"
state: open
labels: ["needs-triage"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/37
blocked_by: []
updated: 2026-11-26
---

## Evidência

Em 26/11/2026, a prévia deixou de mostrar avisos após adicionar `## Dispatch` e `@AGENTS.md`, mas a configuração continha “Modelo e esforço dos executores: herdar da sessão” e permissões em prosa. `dispatch_preview.warnings()` só verifica o título/import; `leader_kit.configuration()` exige campos separados e valores válidos.

Também foi passado em `kit abrir --grupo` o hash do nome do arquivo long-runs, em vez da base salva no grupo. Abertura aceitou e registrou executores; `kit perguntar` recusou depois com “Grupo ausente ou alterado”. `progress_notices.update()` compara grupo a `state.base`, enquanto `open_executor()` registra a string recebida. Foi necessário corrigir os registros sob trava.

## Proposta

Compartilhar a validação sem efeitos colaterais entre prévia e comandos do kit. Resolver o identificador canônico a partir do projeto/grupo, ou rejeitar a divergência antes de criar worktree/pane. Expor uma checagem reutilizável de configuração e TODO para scripts de projetos consumidores, aproveitando o parser existente.

## Aceite

- [ ] Mesma configuração inválida recebe diagnóstico consistente na prévia e no kit, com campo/valor esperado.
- [ ] Modelo, esforço e permissões válidos continuam aceitos, sem formatos ambíguos de herança.
- [ ] Grupo incorreto é rejeitado antes de criar recursos ou modificar registro; válido funciona com abrir/perguntar/checar/desbloquear/encerrar.
- [ ] Uma interface de checagem somente leitura valida Dispatch e TODO com os parsers reais, sem iniciar agente nem serviço.
- [ ] Testes cobrem campos ausentes, valores inválidos, campos TODO duplicados, grupo incorreto e ausência de efeitos colaterais em erro.

Reutilizar o parser do TODO; não criar uma segunda gramática. #29 e #30 tratam classificação e resiliência do painel, não substituem essa validação.

Origem: retrospectiva da sessão git-todo-rumo, 26/11/2026.
