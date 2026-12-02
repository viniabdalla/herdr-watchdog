<!-- Modelo: copie para docs/agents/todo.md num projeto preparado para o Watchdog. -->

# TODO.md neste projeto

Esta regra vale mais que a regra global do TODO (git-todo). O que ela não cobre continua valendo pela global.
O `TODO.md` na raiz é o to-do vivo: o Watchdog (Tasks, Progress, curador e despacho) lê esse arquivo.
Ele nasce na preparação do projeto e recebe os tickets no planejamento, mesmo sem o Watchdog ligado:
`/grill-with-docs` → `/setup-matt-pocock-skills` → `/watchdog-setup` (cria o TODO) → `/to-spec` → `/to-tickets` → Watchdog (Tasks → Despachar).

## Quem cria e quando

- **`/watchdog-setup`:** cria o `TODO.md` vazio, com as instruções de escrita no topo. As instruções
  ficam no arquivo; não as apague nem as transforme em item.
- **Fim do `/grill-with-docs`:** garanta os arquivos de domínio (ver "Arquivos obrigatórios").
- **`/to-spec`:** não escreve no TODO. A spec só aparece depois, em `Referência:` dos tickets.
- **`/to-tickets` publicou os tickets:** crie o `TODO.md` se faltar (modelo `docs/templates/todo.md`
  do Watchdog) e acrescente em `## Próximo` **um item por ticket**, na ordem das dependências.
  O gatilho está em `docs/agents/issue-tracker.md`, que as skills leem na hora de publicar.
- **Issue de defeito aberta:** an open defect issue (`[Bug #n]`) goes into `## Triagem`, not into `## Próximo`; one item per issue.
- Fora desses momentos, só mexa no TODO para refletir uma mudança real de estado.

## Triagem

Pedido claro do Vini que não será concluído nesta mesma resposta vai para `## Triagem` na hora.
Append undecided requests to this section immediately, before `## Em andamento`.
Use the normal `watchdog_todo: 1` fields and `[ ]`; `Aceite` may be "a definir na triagem".
The section is optional and may be empty; `Triage` is its English alias.
These items await Vini's classification: they are excluded from task/progress counts,
selection, dispatch and the group. Tasks shows them in a collapsed group at the top,
with their origin; open it to read their summaries. Executors report findings to the leader,
who records them; executors preserve TODO.md.

## Como escrever cada tipo

- **Ticket** (sub-issue de uma spec, ou ticket avulso): título `Tn (#issue) <título da issue>`,
  com `n` sequencial no projeto. `Referência: spec #m e issue #issue (docs/issues/...)`.
  Dependências em `Execução:`, como `Bloqueado por: T1 (#26).` O Watchdog só reconhece a
  dependência quando existe um item cujo título começa com `T1 (#26)`.
- **Bug** `[Bug #n] <título>`: defeito observado, com reprodução, ainda não triado. Depois de
  triado, vira ticket (`Tn (#n)`) ou entra numa spec.
- **Feature** `[Feature] <título>`: capacidade nova ainda sem spec, incluindo achados de revisão que vão virar spec.
- **Verificação** `[Verificação] <título>`: conferência ou aceite que não pede código novo.
- **Spec** não é item: é a issue-mãe, citada em `Referência:` dos tickets dela.
- **Plano** não é item: documento local (`docs/superpowers/plans/`) citado em `Referência:`.

## Formato (`watchdog_todo: 1`)

- Cabeçalho YAML com `watchdog_todo: 1`, `status`, `area`, `prioridade`, `resumo`, `atualizado`, `motivo`.
- Seções `Em andamento`, `Próximo`, `Bloqueado`, `Feito`. Só `Feito` usa `[x]`, com data `AAAA-MM-DD` no título.
- Todo item, **inclusive os de Feito**, tem `ID` (UUID novo, nunca reaproveitado), `Resumo`,
  `Origem` (`pedido-humano`, `sugestao-agente` ou `legado-nao-confirmado`), `Execução` e `Aceite`.
  `Referência` e `Motivo` são opcionais. Campos com dois espaços de recuo; conteúdo multilinha com quatro.
- Dependências só em `Execução:`, como `Bloqueado por: T1 (#2).` ou `Bloqueado por: decisão do Vini sobre X.`
  O Watchdog não entende texto solto como "depende de A" ou "aguarda o Vini".
- Não apague itens de `Feito` por conta própria: o Progress conta os itens listados. Pergunte ao Vini antes.
- Valide com `watchdog todo validate --repo <projeto>`. Gramática completa no README, seção "Formato único do TODO.md".

## Arquivos obrigatórios

Crie só o que falta, nunca sobrescreva; num arquivo que já existe, acrescente só a parte que falta.
Repositório git, GitHub e NAS: o `/watchdog-setup` cria depois do ok do Vini; fora dele, pergunte antes.

| Momento | Arquivo |
|---|---|
| Fim do `/grill-with-docs` | `GLOSSARY.md` com os termos decididos na conversa (o contrato do executor exige o arquivo) |
| `/to-spec` | `docs/issues/` com a cópia local da spec |
| `/watchdog-setup` | `TODO.md` vazio com as instruções; o `/to-tickets` acrescenta um item por ticket |
| `/watchdog-setup` | Seção da cópia local em `docs/agents/issue-tracker.md` e a pasta `docs/issues/`; sem o arquivo do tracker, avise para rodar `/setup-matt-pocock-skills` |
| `/watchdog-setup` | `AGENTS.md` com `## Watchdog`, as regras do TODO e `## Dispatch` (modelos em `docs/templates/` do Watchdog) |
| `/watchdog-setup` | `CLAUDE.md` só com `@AGENTS.md` e `.gitignore` com `/.worktrees/` e `/.watchdog/` |

## Manutenção

- Antes de todo commit, atualize o TODO no mesmo commit: mova o concluído para `Feito`, registre o
  pendente ou o descoberto em `Próximo` ou `Bloqueado`, deixe no máximo 3 itens em `Em andamento` e
  atualize `atualizado:`.
- Itens curtos e acionáveis, escritos para quem retoma amanhã sem contexto.
- Não mude `status:` por conta própria. Se o projeto parecer `pausado` ou `descontinuado`, pergunte.
- Executores de um long run não editam o TODO; quem atualiza é o líder.
