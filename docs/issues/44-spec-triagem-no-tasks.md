---
number: 44
title: "Spec: Triagem no Tasks, uma caixa de entrada para todo pedido"
state: open
labels: [ready-for-agent]
url: https://github.com/viniabdalla/herdr-watchdog/issues/44
blocked_by: []
updated: 2026-12-01
---

## Problema

Um pedido do Vini só vira tarefa quando alguém lembra de anotar no `TODO.md`, e isso costuma acontecer só no commit. Pedido sem código não tem commit, então se perde. Em 25/11 se perderam "instalar nas outras máquinas", "Archify no instalador no futuro" e "validar o Religar no Windows e no Mac". As sugestões do curador ficam numa tela separada (Review Curator). Os achados da retro e do teste não têm lugar certo para voltar. Hoje a entrada está espalhada por conversas, issues `needs-triage`, a tela do curador e o Próximo do TODO.

## Solução

Uma única caixa de entrada, a **Triagem**: um grupo no topo da lista do Tasks, e não um pane novo. Tudo o que ainda não foi decidido entra ali na hora, venha de onde vier. O Vini decide cada linha com um clique. Ninguém além dele classifica.

O ciclo completo fica assim. O diagrama está em `workflow/archify/ciclo-triagem.html`.

```
Pedido, curador, retro ou teste → Triagem → Vini classifica
  pequeno → Próximo → executores
  grande  → grill → spec → tickets → executores
executores → code review → correção → retro → teste do Vini → merge-danger → instalar
achados da retro e do teste → Triagem
```

Exemplo:

```
TRIAGEM
  ● Instalar nas outras máquinas            (Vini)        [pequeno] [grande] [descartar]
  ● [Bug #31] Seleção guarda tarefas sumidas (issue)       [pequeno] [grande] [descartar]
  ◆ Nova: oferecer Archify no instalador     (curador)     [aceitar] [descartar]
  ◆ Concluir: T21 (#26)                      (curador · evidência)  [aceitar] [descartar]
```

## Histórias de usuário

1. Como Vini, quero que todo pedido meu que não for concluído na mesma resposta entre na Triagem na hora, sem esperar commit, spec ou o fim da rodada.
2. Como Vini, quero ver a Triagem no topo do Tasks, sem abrir outro painel.
3. Como Vini, quero ver de onde veio cada linha (Vini, issue, curador, retro ou teste) para decidir rápido.
4. Como Vini, quero classificar um pedido como **pequeno**, que vai para Próximo e pode ser despachado ou feito com Implementar aqui, ou **grande**, que digita o grill no líder com o item já escrito.
5. Como Vini, quero descartar uma linha com confirmação.
6. Como Vini, quero que as sugestões do curador (nova, concluir, bloquear) apareçam na Triagem com a evidência, e que só virem mudança no TODO quando eu aceitar.
7. Como Vini, quero que os achados da retro e do meu teste voltem para a Triagem, para o ciclo fechar.
8. Como Vini, quero que a Triagem funcione num projeto preparado com `docs/agents/todo.md`, mesmo que o grill tenha sido feito antes de o Watchdog ser ligado.

## Decisões de implementação

- **Lugar:** é um grupo no topo da lista do Tasks, e não um pane novo. O Tasks já lê o `TODO.md`. Um pane a mais seria mais um vínculo para religar e menos espaço num pane baixo.
- **Onde fica no arquivo:** uma seção `## Triagem` no `TODO.md`, antes de `## Em andamento`.
  - Os itens dela usam o formato `watchdog_todo: 1` normal (ID, Resumo, Origem, Execução e Aceite). Quando ainda não há aceite, ele fica "a definir na triagem".
  - Um TODO sem essa seção continua válido.
  - Itens da Triagem não contam no progresso do projeto nem entram no grupo do long run.
- **Quem escreve em `## Triagem`:**
  - O líder e qualquer sessão fora de uma rodada, como a supervisão, só acrescentando um item no fim da seção.
  - Executores não editam o TODO. Eles mandam o achado no aviso ao líder, e o líder anota.
  - Issue de defeito aberta (`[Bug #n]`) passa a entrar na Triagem, não em Próximo.
- **Curador:**
  - Continua sem escrever no TODO. As sugestões dele (nova, concluir, bloquear) aparecem no grupo Triagem a partir do armazenamento do próprio curador, marcadas com ◆ e com a evidência.
  - Aceitar "concluir" move para Feito. Aceitar "bloquear" move para Bloqueado com o motivo. Aceitar "nova" cria o item em `## Triagem`, e ele espera a classificação como qualquer pedido.
  - A tela Review Curator deixa de ser necessária. A tecla `r` passa a levar ao grupo.
- **Ações:**
  - **pequeno:** move o item para `## Próximo`.
  - **grande:** digita no líder o grill (`/grill-with-docs` no Claude, `$grill-with-docs` no Codex), com o título e o resumo do item. A prévia é editável, como nos botões de skill, e o item fica em Triagem marcado "no grill" até a spec sair.
  - **descartar:** pede confirmação com Y e remove o item.
  - As três ações gravam no `TODO.md` com a mesma proteção de conflito que o Tasks já usa.
- **Regra escrita:** `docs/agents/todo.md` e o modelo `docs/templates/todo.md` ganham a seção Triagem e uma frase: "Pedido claro do Vini que não será concluído nesta mesma resposta vai para `## Triagem` na hora." A regra global não muda.
- **Retro e teste:** o padrão do Dispatch (`docs/dispatch.md`) manda o líder anotar em `## Triagem` cada achado da retro e do teste do Vini, com `Referência:` para o relatório.

## Testes e critérios de aceite

Use TDD com recursos isolados, pelos pontos A e B da spec #1. Os testes que fixam comportamento citam a linha do aceite.

1. Um TODO com `## Triagem` valida no `watchdog todo validate`, e um TODO sem a seção continua válido.
2. O Tasks mostra a Triagem no topo, com a origem de cada linha. Itens da Triagem não contam no Progress.
3. "pequeno" move o item para Próximo e "descartar" com Y remove o item. Os dois preservam o resto do arquivo byte a byte.
4. "grande" abre a prévia com o grill e o prefixo certo do harness do líder. Nada é digitado sem confirmação.
5. Uma sugestão do curador aparece na Triagem com a evidência. O `TODO.md` só muda depois de "aceitar", e "descartar" não muda nada.
6. Num pane de ~60×14, a Triagem recolhe (▶/▼) como os grupos do Progress, e o clique e a rodinha do mouse funcionam.
7. A regra nova está em `docs/agents/todo.md` e no modelo, e a preparação de projeto (#42) copia a regra para um projeto novo.

## Fora do escopo

- Um pane de triagem separado.
- Mudar as skills do Matt ou a regra global do TODO.
- Sincronizar rótulos do GitHub ao classificar. Trocar `needs-triage` por outro rótulo continua com o líder.
- Triagem de pull requests.

## Referências

- Diagrama do ciclo: `workflow/archify/ciclo-triagem.html` (e `.json`).
- Regra do TODO do projeto: `docs/agents/todo.md`. Preparação de projeto: #42.
- Curador atual: `watchdog_app/curate.py`, que só sugere e nunca grava sozinho.
- Spec #1 (pontos A e B dos testes). A spec #25 foi fechada sem implementação em 2026-12-01 e deixou de ser premissa.
