# Padrão do dispatch do Watchdog

Ao receber uma meta ou atualização do grupo do Watchdog, leia este padrão,
o `AGENTS.md` do projeto (seção `## Dispatch`) e o `GLOSSARY.md`.
O grupo é o limite do trabalho: siga apenas as tarefas despachadas, cada uma
com seu ponteiro de aceite (issue e spec, ou seção de plano).
O painel entrega a seleção; o líder coordena a execução.

## Implementar aqui

O Tasks oferece Despachar (p) e Implementar aqui (h), com o modo escolhido,
o texto exato e o pane do líder na prévia. Cancelar não envia nem soma ao grupo.
Ambos usam o mesmo grupo e os mesmos ponteiros de aceite; a escolha vale para
as tarefas novas do envio atual. O JSON do grupo contém `members` (identidades)
e `modes` (modo por identidade): `dispatch` pede executor, `here` pede Implementar
aqui. Antes de trabalhar e a cada "Grupo atualizado", leia esse mapa, mesmo que
a meta original tenha pedido executores. Uma tarefa já no grupo mantém seu modo;
a seleção repetida não troca a escolha anterior. Grupos antigos sem modo para
uma identidade usam Despachar. Recomeçar o grupo ou zerá-lo descarta os modos
anteriores. Em Implementar aqui, o próprio líder implementa nesta sessão,
abrindo sua worktree e branch próprias a partir da branch de integração.
Confere o aceite e os testes, incorpora a integração antes do último commit
e integra exclusivamente no checkout de integração, como faria com a entrega
de um executor. Ao concluir, fecha a issue com evidências e atualiza a cópia
local e o acompanhamento, escrevendo "Tn concluído: commit, testes" na conversa.

## Preparar e abrir uma leva

1. Leia os aceites e suas dependências. Abra somente tarefas liberadas.
   A base da revisão é a ponta da branch de integração anotada pelo Watchdog
   no primeiro despacho confirmado; preserve-a ao somar tarefas ao grupo.
2. Use `watchdog kit abrir` (CLI abaixo) para abrir um executor novo (Codex ou Claude) por tarefa
   no Herdr, em branch e worktree persistentes
   próprias, criadas a partir da branch de integração. Use `.worktrees/<ticket>`
   dentro do checkout de integração. Modelo e esforço vêm do projeto.
3. Agrupe os executores abertos juntos numa aba nomeada pelo tema e tarefas.
   Tarefas liberadas depois entram na aba da leva de que dependiam enquanto
   houver espaço. Descubra o pane próprio antes de entregar o contrato.
4. Guarde contratos e relatórios em `.watchdog/run/<data>/`, ignorada pelo git.
   O contrato usa ponteiros, sem copiar a conversa do líder: ticket, spec ou plano,
   glossário, worktree, branch, pane próprio e pane do líder. Inclua o rodapé abaixo.

## Rodapé comum do contrato

- Leia `AGENTS.md`, sua seção Dispatch e `GLOSSARY.md` antes de trabalhar.
- Trabalhe apenas na sua worktree e branch, com commit local por marco verificado.
  Push, deploy e merge para a branch principal dependem da decisão do Vini.
- A aprovação da tarefa já cobre repasse de entendimento, brainstorm e plano:
  siga direto; pare apenas se o aceite não decidir algo ou se contradisser.
- Faça TDD pelo comportamento observável nos pontos A e B aplicáveis da spec.
  Testes que fixam comportamento citam a linha da spec que o exige.
  Use dublês e recursos isolados; preserve os serviços e painéis em execução.
- Antes do último commit, incorpore a branch de integração na própria branch e
  rode só os `Testes do executor` do Dispatch do projeto. Confira o `git status`.
- Preserve `TODO.md`, `HANDOFF*`, issues, Left Undone e painéis Watchdog em execução;
  o líder revisa, integra e atualiza o acompanhamento.
- Avise o líder pelo pane indicado no contrato, uma mensagem por evento:
  `[Tn · painel <pane próprio>] Tn pronto: commit <sha>, testes <resultado>. <resumo>`.
  Para dúvida não decidida pela spec, envie `BLOQUEIO: <dúvida>` e espere resposta.
  Use `watchdog aviso` conforme a CLI abaixo; ela mantém a trava por pane desde
  o texto até a confirmação de consumo do rascunho. Inclua o caminho absoluto do Watchdog no contrato para
  funcionar também na worktree do executor.

### CLI de aviso (kit T6, usada por T7/T8)

```bash
/caminho/do/watchdog aviso --lider PANE_DO_LIDER --pane "$HERDR_PANE_ID" --ticket T6 pronto --commit abc1234 --testes '12 testes OK' --resumo 'Trava por pane pronta'
/caminho/do/watchdog aviso --lider PANE_DO_LIDER --pane "$HERDR_PANE_ID" --ticket T6 BLOQUEIO --duvida 'Qual critério decide este caso?'
```

Substitua pane do líder, pane próprio e ticket pelos valores do contrato. O
comando escreve uma mensagem inteira, espera sua materialização no compositor,
dá Enter e confirma que ela foi consumida. `pronto` exige commit, testes e resumo;
`BLOQUEIO` exige dúvida. O aviso também marca o executor no registro do kit:
`BLOQUEIO` o põe em BLOQUEADOS no Progress e `pronto` limpa a marca (spec #21).
Depois de responder a um bloqueio, o líder limpa a marca com
`/caminho/do/watchdog kit desbloquear --repo <projeto> --grupo <grupo> --ticket <ticket>`.
O botão [unblock] do Progress manda ao líder esse comando junto do pedido. Para uma sessão Herdr explícita, acrescente
`--session <nome>` antes do evento. Saída zero confirma o consumo, e não apenas
o sucesso dos comandos do Herdr.

Um rascunho existente é preservado: a entrega aguarda o compositor ficar vazio.
Após 30 segundos, saída 2 significa aviso guardado e espera em segundo plano;
o executante não precisa reenviar. O caminho do registro e o PID da espera
aparecem na resposta. Uma segunda entrega fica guardada atrás da primeira.
O destino do envio é o pane: nenhuma sessão, terminal, conta ou processo é
conferido. O envio só é recusado, com uma frase, quando o pane não existe mais
ou não tem Claude nem Codex rodando; o registro termina como falho.

A sequência é sempre a mesma, sem comparar o texto da tela com o texto enviado:
espera o compositor do líder ficar vazio (um rascunho do Vini, um menu, um
diálogo ou uma tela desconhecida contam como ocupado) → cola → pausa de 300 ms →
Enter → a entrega está consumida quando o compositor volta a ficar vazio →
senão Enter de novo, até duas vezes → senão a entrega fica **parada** (veja
"Entrega parada" no fim deste documento). A tecla é sempre Enter, para Claude e
Codex, ocupados ou não; Tab não é usado. Claude e Codex continuam recebendo texto
pelo pane, inclusive ocupados; a CLI não substitui essa rota pela fila nativa do
Codex. O módulo `watchdog pane resume <registro>` (ou
`python -m watchdog_app.pane_delivery resume <registro>`) continua o registro
salvo, sem repetir o paste.

Despacho, Verify Leader e avisos usam a mesma trava por pane e socket Herdr em
`$XDG_STATE_HOME/herdr-watchdog/pane-locks` (padrão `~/.local/state`). A trava
independe da worktree e de `WATCHDOG_STATE_DIR`; executores e painéis devem usar
o mesmo usuário, socket e `XDG_STATE_HOME`. Escritores novos usam
`watchdog_app.pane_delivery.send(pane, texto, api=Herdr(...))` em vez de separar
texto e Enter. Os registros privados `*.pending.json` e `*.queued.*.json`
guardam a mensagem intacta e a etapa do envio até sua confirmação; o log da
espera fica ao lado, e uma entrega recusada vira `*.failed.*.json`. A trava
continua mantida durante a espera pelo compositor vazio, o paste, o Enter e o
consumo. Duas entregas ao mesmo pane saem na ordem em que foram pedidas.

## Acompanhar e integrar

1. Confira cada executor novo aos 2, 3 e 4 minutos e redirecione cedo se necessário.
   Depois aguarde o aviso, com uma espera em segundo plano como rede de segurança,
   sem polling. O executor deve avisar; ler seu pane não substitui o aviso.
2. A cada aviso, confira todos os critérios de aceite, a costura com o que entrou
   na integração e a referência de spec dos testes novos. Rode os testes da integração
   do Dispatch, uma vez, no checkout de integração. Só aceite com commit e evidência verificáveis.
   Economia de testes, em todo projeto: o executor roda só os `Testes do executor`
   (o que mexeu); o líder integra juntas as tarefas prontas de uma leva e roda os
   `Testes da integração` uma vez para a leva; se falharem, repete por tarefa. Projeto
   com o campo antigo `Testes obrigatórios`: o executor roda os testes do que mexeu e o
   líder roda o campo antigo na integração; `watchdog setup check` propõe a divisão.
3. Integre exclusivamente no checkout de integração. O líder implementa em
   worktrees, inclusive no modo Implementar aqui. Após integrar, feche a issue com
   comentário de evidências usando `watchdog kit fechar` (CLI abaixo), que atualiza
   a cópia local; atualize o TODO, faça commit local e
   escreva na conversa `Tn concluído: commit, testes`. Reavalie as tarefas liberadas.
4. Responda sozinho a bloqueios decididos pela spec. Se ela não decidir, pergunte
   imediatamente ao Vini sem parar as outras tarefas; registre o próximo passo.
   Registre a pergunta no painel com `watchdog kit perguntar`; após a resposta,
   use `watchdog kit responder` (comandos em [Agentes no Progress](agents/progress-agentes.md)).
5. Ao encerrar, avise o Vini na conversa: concluídos com commit e testes;
   bloqueados com motivo e próximo passo. Não espere que ele volte e pergunte.
   Registre esse mesmo resumo com `watchdog kit encerrar` para manter a faixa
   no Progress e notificar no desktop; veja [os comandos](agents/progress-agentes.md).

## Task ledger

When `AGENTS.md`'s `## Dispatch` contains `Registro de tarefas`, use that project's
command to record each event below. The command reads one JSON record on stdin
with exactly `task_id`, `agent`, `task`, `model` and `status`. Use your own harness
and model, status `concluido`, `parcial` or `falhou`, and one UUID per event,
kept across retries. Check the response contains `"ok": true` and `"verified": true`;
report a failed record with its reason rather than silently skipping it.

The leader records every leva it opens (group, tickets and leva in the summary),
every task it integrates (`Tn integrado: commit, testes`), every task it implements
in Implementar aqui, every code-review round it opens and every fix round it opens.
Record each event once, including partial or failed work, before reporting it done.
Executors and reviewers record their own tasks before their `pronto` notice;
a `BLOQUEIO` ending the task without delivery also requires a partial or failed record.
The notice summary must say the record was made, or explain why it failed.

Use this fixed prefix in `task`:
`PROJECT · TICKET (#ISSUE) · WORKTREE: one-line summary`.
PROJECT is the integration checkout's folder name; WORKTREE is relative to it,
or the integration branch name when working in that checkout. Use the round ticket
for reviews. For an event covering multiple tickets, replace TICKET with the leva
or group and its tickets, for example
`project · leva Spec49 · T39 T40 · drawers: dispatched group spec49`.
The ledger command is local configuration: the kit only puts the recording step
in contracts and never executes it itself. Without the optional line, no ledger
step is added to contracts.

## Revisão e saída da máquina

Quando o Vini pedir code review, o botão preenche `/code-review BASE..INTEGRACAO`
no Claude ou `$code-review BASE..INTEGRACAO` no Codex, usando a base e a branch
salvas no primeiro despacho do grupo. A prévia permite editar ambos. Grupo
antigo ou ausente sem esses dados mostra um aviso: preencha o intervalo; não
invente a base a partir do HEAD atual.

O líder resolve as duas pontas para hashes uma vez antes de abrir a revisão.
Abra pelo kit dois revisores novos e visíveis, Standards e Spec, numa mesma aba
`Code Review`, cada um na sua worktree, sobre esses mesmos hashes. Use tickets
únicos por rodada e a mesma leva nos dois comandos. Por exemplo, substituindo
os valores BASE_SHA e FIM_SHA pelos hashes já resolvidos e os demais dados
pelos do contrato do líder:

```bash
/caminho/do/watchdog kit abrir --repo /projeto --grupo ID-DO-GRUPO --ticket R1-Standards --lider "$HERDR_PANE_ID" --workspace "$HERDR_WORKSPACE_ID" --leva 'Code Review' --aceite docs/issues/tarefa.md --spec docs/issues/spec.md --revisor Standards --base BASE_SHA --fim FIM_SHA
/caminho/do/watchdog kit abrir --repo /projeto --grupo ID-DO-GRUPO --ticket R1-Spec --lider "$HERDR_PANE_ID" --workspace "$HERDR_WORKSPACE_ID" --leva 'Code Review' --aceite docs/issues/tarefa.md --spec docs/issues/spec.md --revisor Spec --base BASE_SHA --fim FIM_SHA
```

O kit usa os modelos abaixo em vez do rodapé de executor. Salva contratos e
reserva caminhos distintos para os relatórios em
`/projeto/.watchdog/run/<data>/`, ignorada pelo git. Cada revisor recebe os
caminhos absolutos, o intervalo fixo e seu comando de aviso com trava.
Modelo e esforço continuam vindo do Dispatch. O líder fornece os ponteiros de
aceite de toda a rodada; se forem vários, use um índice na pasta de execução.

Espere os dois avisos e confira os dois relatórios salvos antes de apresentar
qualquer conclusão. Mostre uma tabela lado a lado, com eixo, número de achados,
pior severidade e link para o relatório completo; liste achados com arquivo e
linha, evidência e consequência. Se um revisor bloquear ou falhar, informe isso
e aguarde sua conclusão, sem apresentar revisão parcial como completa.

Após apresentar, aguarde o ok explícito do Vini para corrigir. Só então abra
um único executor novo pelo kit, com ticket e leva novos, numa aba nova só dele,
e entregue a lista de correções aprovada e os dois relatórios. Não reutilize os
revisores para implementar. Confira os aceites e testes antes de integrar.
Depois seguem `/retro` (ou `$retro` no Codex) e o teste do Vini. O Vini decide
merge danger e push; integrar localmente não autoriza sair da máquina.

### Contrato-modelo Standards

Você é o revisor Standards. Faça uma revisão somente leitura do intervalo fixo
informado no cabeçalho, na worktree fornecida. Leia AGENTS.md, GLOSSARY.md e
as normas documentadas apontadas pelo projeto, incluindo ADRs aplicáveis.
Consulte `git diff BASE..FIM` e o contexto dos arquivos alterados; use os hashes
do contrato, mesmo que a integração avance durante a revisão.

Foco: violações dos padrões documentados do repositório. Pistas: instruções
locais dos diretórios alterados, convenções explícitas e invariantes descritas
nas normas. Cite a regra e sua fonte para cada achado. Preferências pessoais e
problemas anteriores fora do intervalo ficam excluídos. A conformidade com
critérios funcionais pertence ao eixo Spec.

Escreva somente o relatório no caminho absoluto reservado no cabeçalho;
preserve código, índices git, TODO.md, HANDOFF*, issues, Left Undone e serviços
ou painéis em execução. Não faça correções, commits, merges, push ou envios
externos. Se faltar uma fonte, registre a limitação ou envie BLOQUEIO ao líder
pelo comando do contrato. Não abra outros agentes.

Relatório curto: eixo e intervalo; fontes lidas; contagem por severidade e pior
achado; para cada achado, arquivo:linha, regra, evidência e consequência.
Declare explicitamente zero achados quando for o caso e liste limitações.
Depois de salvar o relatório, envie um único aviso ao líder com seu caminho,
contagem e pior severidade, usando o comando fornecido no contrato.

### Contrato-modelo Spec

Você é o revisor Spec. Faça uma revisão somente leitura do intervalo fixo
informado no cabeçalho, na worktree fornecida. Leia AGENTS.md, GLOSSARY.md,
os ponteiros de aceite e a spec/plano indicados no contrato para toda a rodada.
Consulte `git diff BASE..FIM`, o contexto e os testes relevantes, usando os hashes
do contrato mesmo que a integração avance durante a revisão.

Foco: atendimento aos critérios de aceite e comportamento observável exigido
pela spec, inclusive suas costuras entre tarefas. Pistas: cenários de usuário,
fronteiras, erros, pontos de teste A e B aplicáveis e referências de linha da
spec nos testes que fixam comportamento. Relacione cada lacuna à fonte e linha
que exige o comportamento. Hipóteses sem evidência e funcionalidades fora do
escopo ficam excluídas. Estilo e padrões documentados pertencem a Standards.

Escreva somente o relatório no caminho absoluto reservado no cabeçalho;
preserve código, índices git, TODO.md, HANDOFF*, issues, Left Undone e serviços
ou painéis em execução. Não faça correções, commits, merges, push ou envios
externos. Verificações usam apenas dublês e recursos isolados. Se faltar uma
fonte, registre a limitação ou envie BLOQUEIO ao líder pelo comando do contrato.
Não abra outros agentes.

Relatório curto: eixo e intervalo; fontes lidas; contagem por severidade e pior
achado; para cada achado, arquivo:linha, requisito com linha, evidência e
consequência. Declare explicitamente zero achados quando for o caso e liste
limitações. Depois de salvar, envie um único aviso ao líder com caminho,
contagem e pior severidade, usando o comando fornecido no contrato.

### Fim dos contratos de revisão

Os modelos acima se aplicam apenas aos revisores; executores de correção usam
o rodapé comum e os testes do Dispatch.

## Configuração do projeto

Use [o modelo de Dispatch](templates/dispatch-agents.md) para registrar limites,
testes, branch de integração, modelo e esforço no `AGENTS.md` do projeto.
Mantenha a linha `Branch de integração: \`nome-da-branch\`` nesse formato: o
Watchdog a lê para anotar a base, mesmo quando o líder está em outra branch.
Sem configuração, usa a branch local atual; confira-a antes do despacho.


## CLI do kit do líder

Execute o Watchdog pelo caminho absoluto, com `--repo` apontando para o checkout
de integração do projeto acompanhado. Leia o aceite antes de abrir: o kit recebe
a tarefa liberada pelo líder e não decide dependências nem inicia outras tarefas.

```bash
/caminho/do/watchdog kit abrir --repo /projeto --grupo ID-DO-GRUPO --ticket T8 --lider "$HERDR_PANE_ID" --workspace "$HERDR_WORKSPACE_ID" --leva 'Kit · T8 T9' --aceite docs/issues/9-ticket.md --spec docs/issues/1-spec.md
/caminho/do/watchdog kit abrir --repo /projeto --grupo ID-DO-GRUPO --ticket T10 --lider "$HERDR_PANE_ID" --workspace "$HERDR_WORKSPACE_ID" --leva 'Kit · T10' --aceite docs/issues/11-ticket.md --spec docs/issues/1-spec.md --harness claude --modelo claude-haiku-5-5
/caminho/do/watchdog kit abrir --repo /projeto --grupo ID-DO-GRUPO --ticket T9 --lider "$HERDR_PANE_ID" --workspace "$HERDR_WORKSPACE_ID" --leva 'Kit · T8 T9' --depende T8 --aceite docs/issues/10-ticket.md --spec docs/issues/1-spec.md
/caminho/do/watchdog kit listar --repo /projeto --grupo ID-DO-GRUPO
/caminho/do/watchdog kit fechar --repo /projeto --issue 9 --copia docs/issues/9-ticket.md --comentario 'T8 concluído: commit SHA, testes RESULTADO. Evidências.'
```

`abrir` lê branch de integração, modelo, esforço e permissões do Dispatch do
projeto. O harness vem da linha opcional `Harness dos executores: codex|claude`
(padrão `codex`). `--harness claude --modelo claude-haiku-5-5` troca o provedor e
o modelo só deste executor; o contrato informa o par usado. Com Claude, `full access`
vira `--dangerously-skip-permissions`. `--lider` e `--workspace` são os do pane que
chama o kit (`$HERDR_PANE_ID` e `$HERDR_WORKSPACE_ID`), salvo pedido explícito do Vini. Cria `.worktrees/<ticket>` a partir da ponta da integração, com branch
própria; mantém `.watchdog/` e `.worktrees/` fora do git por exclusões locais.
Cria uma aba nomeada pela leva ou divide a aba existente. `--depende` pode ser
repetido para reaproveitar a leva de uma dependência do mesmo grupo; a ocupação
real é limitada por `--capacidade` (padrão 4). Primeiro procura uma aba da
dependência com espaço, depois uma aba viva da mesma leva com espaço; se ambas
estiverem cheias ou fechadas, cria outra aba.
Use `--session NOME` em `abrir` quando o Herdr exigir sessão explícita.

O contrato em `.watchdog/run/<data>/` inclui os ponteiros, configuração, panes,
rodapé comum e aviso com trava. O Codex inicia com `--no-daemon`; o contrato
é submetido com `agent prompt --wait --until working` sob a trava do T6.
O registro `.watchdog/executors.json` versão 1
identifica projeto, grupo, tarefa, leva, branch, base, worktree, pane, terminal,
sessão nativa confirmada quando disponível, modelo, esforço, contrato, estado e
`created_at` (segundos Unix, para a checagem aos 2, 3 e 4 minutos).
`listar` devolve esse registro em JSON, filtrado pelo grupo quando informado;
`watchdog_app.leader_kit.executors(repo, group=None)` oferece a mesma leitura
para Progress e revisão. Sessão nativa indisponível permanece `null`.
`state: ready` confirma abertura, entrega do contrato e início de trabalho; não significa tarefa
concluída. Estados `preparing`/`failed` conservam a operação e os recursos para
inspeção. Confira-os antes de repetir; o kit recusa duplicar a mesma tarefa do
mesmo grupo e nunca remove recursos após resultado incerto.

`fechar` é uma operação externa: use quando o Vini tiver autorizado o fechamento.
Guarda o comentário de evidências em `.watchdog/run/<data>/`, consulta o estado,
confere se o comentário idêntico já existe, publica com `gh issue comment
--body-file` quando necessário, fecha se ainda aberta e consulta novamente. Só então
atualiza estado, corpo e comentários da cópia local, preservando campos próprios
do cabeçalho. Se falhar, confira o estado remoto e o comentário guardado antes
de repetir. O kit não integra branches, atualiza TODO, faz commit ou push.

### Entrega parada

O Watchdog digita no pane do líder fazendo ao compositor uma pergunta só: "está
vazio?". Depois de uma espera por compositor vazio, cola o texto, dá Enter e
considera a entrega consumida quando o compositor volta a ficar vazio; se o texto
continuar lá, repete o Enter até duas vezes. Um rascunho do Vini nunca recebe
texto por cima. Se o texto ainda assim continuar no compositor, a entrega fica
**parada**: nada mais é digitado no pane, e ela fecha sozinha, como consumida,
quando o compositor esvaziar (por exemplo, quando o Vini apertar Enter) e a meta
é registrada no grupo. Nenhum aviso sobre a fila é digitado no seu pane.

Depois de dois minutos aguardando o compositor ou parada, a entrega aparece no
Tasks e no Progress ("ENTREGAS PARADAS"), com o pane, o começo do texto e o que a
libera (esvaziar o compositor ou apertar Enter lá), e o Vini recebe uma
notificação de desktop, uma só por entrega. A linha sai dos dois painéis quando a
entrega fecha, sem reiniciar. No Tasks, `x` pede confirmação e descarta a entrega
mais antiga; o equivalente na linha de comando é `watchdog pane discard --pane PANE
--id ID`, com o `id` que o `queue-snapshot` mostra. Descartar remove o registro,
nunca toca no pane, e a próxima entrega daquele pane segue. Só uma entrega
aguardando ou parada pode ser descartada; uma que já está sendo enviada é recusada.

Para ver o que espera num pane, sem alterar nada:

```bash
python -m watchdog_app.pane_delivery queue-snapshot --pane PANE
```

Se o processo de espera foi interrompido, retome-o com
`python -m watchdog_app.pane_delivery watch REGISTRO` (ou `resume REGISTRO`),
usando um registro `*.pending.json` ou `*.queued.*.json`; não reenvie o pedido
original. Use `--session NOME` quando o vínculo usa uma sessão Herdr explícita.
