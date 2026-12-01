---
watchdog_todo: 1
status: ativo
area: <área>
prioridade: <alta|média|baixa>
resumo: <uma linha sobre o projeto>
atualizado: <AAAA-MM-DD>
motivo:
---

# TODO — <projeto>

Como escrever neste arquivo (regra completa em `docs/agents/todo.md`):

1. Escreva um item por ticket do `/to-tickets`, com o título `Tn (#issue) <título da issue>`.
   Use também `[Bug #n] <título>` (um por issue), `[Feature] <título>` e `[Verificação] <título>`.
   Specs e planos não viram item; aparecem em `Referência:`.
2. Coloque em todo item, inclusive os de Feito, os campos `ID` (UUID novo), `Resumo`,
   `Origem` (`pedido-humano`, `sugestao-agente` ou `legado-nao-confirmado`), `Execução` e `Aceite`.
   `Referência` e `Motivo` são opcionais. Recue os campos com dois espaços e o texto deles com quatro.
3. Marque dependências só em `Execução:`, como `Bloqueado por: T1 (#26).`
4. Use `[ ]` em Em andamento, Próximo e Bloqueado (no máximo 3 em Em andamento).
   Ao concluir, mova o item para Feito como `[x] AAAA-MM-DD <título>` e mantenha o mesmo ID.
5. Atualize este arquivo no mesmo commit do trabalho, inclusive `atualizado:`.
   Itens de Feito ficam até o Vini decidir apagá-los. Quem edita é o líder; executores não editam.
6. Confira com `watchdog todo validate --repo .`

Modelo de item:

```markdown
- [ ] T1 (#2) Título curto da issue
  ID: 00000000-0000-4000-8000-000000000000
  Resumo:
    o que muda para quem usa, em uma ou duas linhas.
  Origem: pedido-humano
  Referência: spec #1 e issue #2 (docs/issues/2-...)
  Execução:
    arquivos e passos técnicos.
  Aceite:
    como provar que ficou pronto.
```

<!-- Pedido claro do Vini que não será concluído nesta mesma resposta vai para `## Triagem` na hora.
An open defect issue (`[Bug #n]`) goes into `## Triagem`, not into `## Próximo`.
Triage items use [ ] and all normal fields; Aceite may be "a definir na triagem".
They await classification and do not count as tasks or enter dispatch/progress. -->

## Triagem

## Em andamento

## Próximo

## Bloqueado

## Feito
