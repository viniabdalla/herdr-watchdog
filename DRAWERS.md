# Rack de gavetas do Watchdog

Arquitetura do port para Rust, feita a partir da spec #49 e atualizada pela spec #66 (tickets T43 a T49, #68 a #74).
O grafo de imports foi recalculado do código e é conferido por `drawer check` e `drawer gaps`.
O desenho corrige a página "Rack do Watchdog" em três pontos, todos explicados nas bandeiras vermelhas:

- A conversa verificada e o vínculo moram hoje no Despacho, mas são conhecimento da Identidade. Eles descem.
- A Entrega tinha três peças com regra de negócio (aviso, skills do Matt, envio do Religar). Elas sobem para o Despacho, e a Entrega fica só com o correio.
- Três módulos só servem à geração 1 (`verification`, `mission_scope`, `mission_terminal`) e vão para Fora.

A spec #66 mudou o comportamento das fichas abaixo: a Entrega faz ao compositor uma pergunta só ("está vazio?") e não existe mais entrega incerta; o vínculo é o pane do líder; a Base oferece operações com nome do Herdr; cada gaveta declara os subcomandos que serve. As fichas descrevem o rack depois dessas mudanças.

A página também traz a regra "gaveta com mais de 1.500 linhas é sinal de que são duas". Ela foi descartada: tamanho nunca é motivo para dividir.

## 1. Rack

| Camada | Gaveta | Linhas Python | Guarda |
|---|---|---:|---|
| L4 | Painéis UI | 2.462 | Como cada tela se desenha e o que cada tecla pede |
| L3 | Despacho | 1.070 | O protocolo com o líder e os executores |
| L3 | Curador | 594 | Como uma resposta concluída vira sugestão com evidência |
| L2 | Entrega em panes | 600 | Como digitar no pane de outro agente sem atropelar ninguém |
| L1 | TODO | 1.285 | A gramática e as edições seguras dos arquivos do projeto |
| L1 | Identidade | 1.258 | Qual conversa está em qual pane, com prova |
| L0 | Base | 686 | Como falar com Herdr, disco, git, processos e o sistema |
| — | Congelada (Python) | 1.875 | Auditoria, Clean sessions, painel Agents |
| — | Fora (Python) | 4.064 | Mission Control geração 1 e o que só serve a ela |

Vão para Rust 7.955 linhas. Ficam no Python 5.939.

Módulos por gaveta, depois das mudanças:

- **Base**: git, herdr, compat, store, accounts, installation, install_tools, pane_ids_install, mais os utilitários git, comando e boot_id, que descem da geração 1.
- **TODO**: todo_format, todo, todo_migrate, todo_cli, long_run, project_history, dispatch_preview, project_instructions, project_plans.
- **Identidade**: bindings, relink, portable_runtime, transcripts, session_progress, agent_usage, pane_link (o vínculo pelo pane, T45), a conversa verificada (hoje em actions), leader_link e o estado verificado de um agente (hoje em agents_ui).
- **Entrega**: pane_delivery e composer (o que cada harness mostra no compositor, num lugar só).
- **Despacho**: project_deliveries, leader_kit, dispatch (com o despacho que hoje está em actions), progress_notices, notice, matt_skills, o envio do Religar (hoje em relink_delivery) e checkpoint.
- **Curador**: curate, artifacts.
- **Painéis UI**: app, picker, layouts, panes, plugin_panel, tasks_ui, progress_ui, progress_agents.
- **Congelada**: audit, audit_ui, clean_sessions, clean_sessions_ui, agents_ui, panel_transfer (posse e redirecionamento do vínculo, só com `WATCHDOG_FULL_CONTROLS=1`; o caminho normal não nomeia esses estados: `tests/test_panel_transfer_boundary.py`).
- **Fora**: os 13 módulos mission_* da spec, mais mission_scope, mission_terminal e verification.

## 2. Fichas
As fichas seguem por andar, de baixo para cima. Os campos `Arquivos`, `Segredo`, `Frente`, `Ideal` e `Muda` são os que o The Drawer lê; os demais são o desenho do port.

Os arquivos de teste ficam em `Arquivos` da gaveta que eles exercitam. Um teste que atravessa gavetas fica na mais alta que ele toca (o `Usa` dela cobre o que o teste importa); os que cruzam a geração 1 com os painéis ficam na Congelada, que usa os dois lados. Assim nenhum teste fica na bandeja nem cria fio que a ficha não declara.

## L0 — Base

### Base
- Arquivos: `watchdog_app/git.py`, `watchdog_app/herdr.py`, `watchdog_app/compat.py`, `watchdog_app/store.py`, `watchdog_app/accounts.py`, `watchdog_app/installation.py`, `watchdog_app/install_tools.py`, `watchdog_app/pane_ids_install.py`, `install.py`, `install-skills.py`, `uninstall.py`, `rust/crates/base/`, `tests/support/fake_psutil/`, `tests/support/herdr_double/`, `tests/test_herdr_double.py`, `tests/test_install_tools.py`, `tests/test_tab_cleanup_install.py`
- Segredo: como falar com Herdr, disco, git, processos e o sistema; gravação atômica e travas por pane iguais às do Python. Só a Base escreve a lista de argumentos do Herdr.
- Frente: operações com nome: `pane: ler tela`, `pane: listar`, `pane: agente`, `pane: colar`, `pane: teclar`, `pane: dividir`, `pane: mover`, `aba: criar`, `git: ponta da branch`, `trava: segurar pane`, `estado: gravar`; e `Answer`, a resposta única de um subcomando (`Exit`, `Done` ou `NotMine`)
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/base` (T26 em diante).
  - Recebe os utilitários de git, comando e boot_id que hoje estão na geração 1.
  - Feito em Rust (T48, #73): as operações com nome do Herdr; a chamada genérica com lista de argumentos deixou de ser pública. O Python não foi refatorado.
- Camada: L0
- Responsabilidade: executar, para as gavetas de cima, tudo o que toca o mundo de fora.
- Conhecimento que esconde: como chamar o Herdr (CLI ou socket, limite de 20 s, resposta em JSON); onde e como o estado do Watchdog é gravado (pasta de estado, gravação atômica); o formato das travas por pane e da trava de Clean sessions, iguais às do Python; como rodar git, `gh`, o Codex revisor, `notify-send` e processos em segundo plano; as diferenças entre Linux, macOS e Windows.
- Entra: um pedido em termos do mundo ("ler o pane X", "gravar este estado", "rodar git status neste repo", "segurar a trava do pane Y").
- Sai: o resultado, ou um erro claro que diz se a mutação pode ter acontecido.
- Usa: nada.
- Nunca faz:
  - repetir uma mutação do Herdr com resultado incerto;
  - gravar fora da pasta do próprio Watchdog ou na pasta do Left Undone;
  - saber o que é tarefa, líder, executor ou TODO;
  - expor a chamada genérica do Herdr com lista de argumentos: quem precisa de algo novo pede uma operação com nome;
  - ler variável de ambiente para outra gaveta decidir, porque ela entrega valores já interpretados.
- Fluxo: pedido → executa com limite de tempo → devolve resultado ou "incerto".
- Desenho duas vezes: (a) cada gaveta recebe um executor genérico de comandos e monta os argumentos; (b) a Base oferece operações com nome ("pane: ler tela", "git: ponta da branch", "trava: segurar pane"). Vence (b), já em Rust (T48): o conhecimento do formato de cada ferramenta fica num lugar só, e o dublê de Herdr dos testes é um só. Em (a) o formato vazaria para cada chamador, como hoje acontece com git em quatro módulos.
- Erro eliminado por definição: soltar uma trava que já não está presa conta como sucesso.
- Testes A/B: um timeout numa mutação do Herdr devolve "incerto" e o dublê registra uma chamada só; o estado gravado sobrevive a uma queda no meio da gravação; uma trava segura pelo Python faz o Rust esperar, e o contrário também (spec #49, Testing Decisions, interop de travas); nenhuma escrita sai da pasta de estado (dublê de disco); nenhuma lista de argumentos do Herdr existe fora da Base (teste de arquitetura, spec #66, história 42); há um dublê de Herdr só.

## L1 — TODO e Identidade

### TODO
- Arquivos: `watchdog_app/todo_format.py`, `watchdog_app/todo.py`, `watchdog_app/todo_migrate.py`, `watchdog_app/todo_cli.py`, `watchdog_app/long_run.py`, `watchdog_app/project_history.py`, `watchdog_app/dispatch_preview.py`, `watchdog_app/project_instructions.py`, `watchdog_app/project_plans.py`, `rust/crates/todo/`, `tests/test_dispatch_preview.py`, `tests/test_project_history.py`, `tests/test_project_instructions.py`, `tests/test_project_plans.py`, `tests/test_project_todo_setup.py`, `tests/test_todo.py`, `tests/test_todo_format.py`
- Segredo: a gramática do TODO.md e as edições só a partir de uma foto fresca.
- Frente: `watchdog todo …`, `watchdog project-instructions`, `watchdog project-plan`
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/todo` (T27, T28).
  - todo_cli e todo_migrate param de ler o registro da geração 1.
  - mission_scope sai para Fora.
- Camada: L1
- Responsabilidade: ler e editar, sempre a partir de uma foto recente, os arquivos do projeto que o Vini governa: TODO.md, as seções gerenciadas das instruções e os planos JSON.
- Conhecimento que esconde: a gramática versionada do TODO.md; como uma tarefa é reconhecida (ID estável ou posição no formato antigo); a regra de edição só com foto fresca; o JSON do grupo (`members`, `modes`, base anotada); como ler bloqueios escritos ("Bloqueado por: T1 (#2)"); o hash que amarra prévia e aplicação de instruções e planos.
- Entra: o projeto e, para editar, a foto em que a decisão foi tomada e a mudança pedida.
- Sai: tarefas com seção, título, estado e ID; o grupo; quem bloqueia quem; ou "foto velha, leia de novo".
- Usa: Base.
- Nunca faz:
  - editar a partir de uma foto velha;
  - inferir dependência pelo texto de aceite;
  - migrar o formato antigo em silêncio;
  - ler o registro de execuções da geração 1 (hoje todo_cli e todo_migrate leem);
  - conhecer panes, conversas ou agentes.
- Fluxo: lê o arquivo → foto → responde ou edita sob trava → confere que o arquivo não mudou → grava.
- Desenho duas vezes: (a) devolver o texto e deixar cada chamador editar; (b) receber "conclua a tarefa X a partir da foto F" e fazer tudo por dentro. Vence (b): a regra da foto fresca fica num lugar só. Hoje o Curador, o Tasks e o Despacho aplicam a mesma regra porque usam esta gaveta, e isso continua.
- Erro eliminado por definição: nenhum por enquanto. Concluir uma tarefa já concluída devolve erro de conflito no Python, e o port mantém esse comportamento por paridade (T27, 2026-11-30). Mudar isso é decisão à parte, depois do port.
- Testes A/B: editar com foto velha é recusado e o arquivo não muda; uma linha "Bloqueado por" ambígua vira decisão pendente, não bloqueio inventado; `watchdog todo` funciona sem nenhum estado da geração 1 no disco; o grupo reconhece a tarefa depois de prefixo de data e de bloqueio acrescentado.

### Identidade
- Arquivos: `watchdog_app/bindings.py`, `watchdog_app/relink.py`, `watchdog_app/portable_runtime.py`, `watchdog_app/transcripts.py`, `watchdog_app/session_progress.py`, `watchdog_app/agent_usage.py`, `watchdog_app/leader_link.py`, `watchdog_app/pane_link.py`, `rust/crates/identidade/`, `tests/support/fake_left_undone/`, `tests/support/leader_pane.py`, `tests/test_bindings.py`, `tests/test_pane_follow.py`, `tests/test_pane_link.py`, `tests/test_session_progress.py`, `tests/test_transcripts.py`
- Segredo: qual conversa está em qual pane agora (pane, terminal, harness e sessão nativa, lidos na hora), e o vínculo, que é só o pane do líder.
- Frente: `watchdog list`, `watchdog status`, o vínculo pelo pane, "quem está neste pane agora?", abrir e conferir um Religar
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/identidade` (T29, T34, T35); o vínculo pelo pane já tem o espelho em `rust/crates/identidade/src/link.rs`.
  - Recebe a conversa verificada (hoje em actions), leader_link e o estado verificado de um agente (hoje em agents_ui).
  - Corta o fio portable_runtime → pane_delivery: o envio do Religar sobe para o Despacho.
  - Feito (T45 e T46, #70 e #71): o vínculo guarda só o projeto e o pane do líder; curador, Artifacts e Progress perguntam quem está no pane a cada leitura, em vez de guardar uma prova.
- Camada: L1
- Responsabilidade: dizer qual conversa está em qual pane agora, de qual conta, e o que ela fez; guardar o vínculo, que é o pane do líder.
- Conhecimento que esconde: o vínculo (o projeto e o ID do pane do líder, no arquivo que todos os painéis abertos juntos compartilham, e o formato que as versões antigas gravaram, que continua valendo pelo pane dele); a consulta "quem está neste pane agora?" (harness, conta, sessão e transcript, ou "nenhum agente"), feita na hora de ler e nunca guardada; o motor de identidade do Left Undone (só leitura); o formato dos transcripts do Claude e do Codex (leitura com limite); o marcador do Religar e seu registro em disco; quais panes do workspace têm um agente, para a troca de líder.
- Entra: o projeto e o pane do líder; ou um pedido de Religar; ou a conversa do pane para ler progresso, uso e evidência.
- Sai: o pane do líder e o harness que está nele; a conversa que está no pane agora (conta, sessão, transcript), um pedido de escolha quando há mais de uma candidata, ou "nenhum agente"; a lista de panes com agente para "Trocar líder"; o estado de um agente ("Trabalhando", "Sessão alterada", "Fechado"); trechos do transcript; para o Religar, a referência e o texto do comando a enviar, e depois "confirmado", "falhou" ou "cancelado".
- Usa: Base.
- Nunca faz:
  - adivinhar a sessão por foco ou pasta;
  - guardar uma sessão, conta, processo ou pasta como condição de uma leitura ou de um envio: limpar a sessão, reabrir a conversa ou trocar Claude por Codex no pane não muda o vínculo;
  - tratar o pane herdado por um comando como escolha do líder: só `watchdog` aberto dentro de um pane com agente, `--pane ID` ou "Trocar líder" escolhem;
  - gravar no estado do Left Undone;
  - executar conteúdo de um transcript;
  - digitar em pane: quem envia o comando do Religar é o Despacho, pela Entrega.
- Fluxo: vínculo (o pane) → quem está no pane agora → candidatos do motor → filtra por pane, terminal e harness → exatamente um → a conversa lida; ou "nenhum agente".
- Desenho duas vezes: (a) a Identidade faz o Religar inteiro, inclusive o envio; (b) a Identidade abre o pedido e devolve o texto, outra gaveta envia, e a Identidade confere o marcador. Vence (b): em (a) a Identidade precisaria usar a Entrega, que está acima dela, e é exatamente o fio `portable_runtime → pane_delivery` de hoje.
- Erro eliminado por definição: conferir um Religar já confirmado devolve "confirmado" de novo; um pane sem agente é a resposta "nenhum agente", não um erro de prova.
- Testes A/B: depois que o dublê limpa a sessão do pane, reabre a conversa ou troca Claude por Codex, o vínculo é o mesmo e a próxima leitura segue a conversa nova (spec #66, histórias 17 a 19, 23, 25 e 26); um vínculo gravado por versão antiga continua valendo pelo pane; dois candidatos no mesmo pane geram pedido de escolha, nunca escolha automática; o banco do Left Undone fica intacto byte a byte; um transcript com um comando dentro não gera nenhuma chamada ao dublê; um Religar sem marcador nunca vira confirmado; nenhuma chamada de envio ao Herdr parte desta gaveta.

## L2 — Entrega

### Entrega em panes
- Arquivos: `watchdog_app/pane_delivery.py`, `watchdog_app/composer.py`, `rust/crates/entrega/`, `tests/pane_submission_fixture.py`, `tests/test_composer_captures.py`, `tests/test_composer_state.py`, `tests/test_empty_composer_parity.py`, `tests/test_held_delivery_parity.py`, `tests/test_pane_submission.py`, `tests/test_stalled_queue.py`, `tests/test_typing_architecture.py`
- Segredo: como digitar no pane de outro agente sem atropelar ninguém: uma única pergunta ao compositor ("está vazio?"), e confirmar o consumo.
- Frente: entregar(texto, pane); `watchdog pane resume|watch|queue-snapshot|discard`; as entregas aguardando ou paradas, para o Tasks e o Progress mostrarem. Colar, teclar e ler o compositor não são públicos (spec #66, ticket #72); a única exceção nomeada é o envio do Religar, até o Vini decidir sobre o Religar.
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/entrega` (T30, T31); a sequência nova (T43 a T47) já existe nos dois lados.
  - notice, matt_skills e o envio do Religar sobem para o Despacho; fica só o correio.
  - Feito (T43, T44 e T47, #68, #69 e #72): o compositor vazio no lugar da comparação de texto; a entrega parada que avisa o Vini e fecha sozinha; saíram `reconcile`, `resolve-queue`, `recover-notice` e o aviso de fila digitado no pane.
- Camada: L2
- Responsabilidade: fazer uma mensagem chegar inteira ao pane de outro agente e confirmar que o compositor a consumiu.
- Conhecimento que esconde: a máquina de estados (trava → o pane existe e tem Claude ou Codex → espera o compositor vazio → cola → pausa de 300 ms → Enter → consumida quando o compositor esvazia; senão repete o Enter até duas vezes e fica parada, e fecha sozinha quando o compositor esvaziar); o que cada harness mostra no compositor, lido num lugar só (`composer`), com a resposta `vazio`, `ocupado` ou `não sei`, e `não sei` vale como ocupado; que a tecla é sempre Enter, para Claude e Codex, ocupados ou não (Tab não é usado); o registro privado de mensagens aguardando, enviadas, paradas e descartadas, com a fila atrás delas, em ordem por pane; a espera em segundo plano depois de 30 s; a notificação de desktop de uma entrega aguardando ou parada por dois minutos, uma por entrega; o arquivo de registros antigos incertos ou travados, que vão para uma pasta própria sem reenvio.
- Entra: o texto e o pane de destino. Nenhuma sessão, conta, terminal, processo ou pasta é conferido.
- Sai: "consumida", "guardada, segue em segundo plano" (código 2; aguardando o compositor ou parada) ou "recusada" (o pane não existe mais, ou não tem Claude nem Codex), sempre com o registro. Não existe estado incerto.
- Usa: Base.
- Nunca faz:
  - colar duas vezes a mesma entrega;
  - digitar um aviso de fila, ou qualquer texto que não seja uma entrega, no pane;
  - apagar ou sobrescrever rascunho de pessoa: nada é colado por cima de texto que ainda está no compositor;
  - comparar a tela com o texto enviado: o compositor responde só se está vazio;
  - colar numa tela que não conhece: `não sei` conta como ocupado;
  - ter um estado incerto: uma entrega ou foi consumida, ou aguarda, ou está parada, ou foi descartada, ou falhou;
  - conhecer o kit, o líder, o grupo ou o TODO;
  - mandar texto e Enter separados.
- Fluxo: segura a trava do pane → espera compositor vazio → cola → pausa → Enter → confere que o compositor esvaziou (senão repete o Enter até duas vezes; senão fica parada) → solta a trava.
- Desenho duas vezes: (a) expor os passos (colar, teclar, ler o compositor) para quem chama; (b) "entregue isto neste pane", com resume, watch, queue-snapshot e discard para o líder destravar. Vence (b): é a gaveta mais profunda do rack, com uma porta e 600 linhas de cuidado por trás, e é a única que sabe como digitar num pane.
- Erro eliminado por definição: retomar uma entrega já consumida devolve "consumida" sem tocar no pane; descartar uma entrega remove o registro e nunca toca no pane.
- Testes A/B: com rascunho humano no compositor, nada é colado até ele esvaziar (spec #66, história 6); cada tela que travava antes (texto longo quebrado, `[Pasted text #N]`, comando de barra, espaço especial depois do prompt) termina consumida (histórias 2 a 4); tela desconhecida (diálogo de permissão, tela de confiança, pane curto) nunca recebe cola (história 40); após 30 s sai com código 2 e uma única cópia chega depois (spec #49, histórias 22 a 24); texto que fica no compositor vira entrega parada, avisa o Vini uma vez e fecha sozinha quando ele esvazia, sem segundo paste e com a meta registrada no grupo (histórias 8 a 11); o dublê não registra nenhuma colagem além das entregas (história 12); descartar uma entrega aguardando ou parada deixa a seguinte sair (história 13); duas entregas ao mesmo pane saem na ordem pedida (história 14); o kit entrega o contrato do executor pela mesma porta (história 36); só a Entrega e a exceção nomeada do Religar colam ou teclam (teste de arquitetura); Tab nunca é usado; a Entrega não lê `.watchdog/executors.json`.

## L3 — Despacho e Curador

### Despacho
- Arquivos: `watchdog_app/project_deliveries.py`, `watchdog_app/leader_kit.py`, `watchdog_app/dispatch.py`, `watchdog_app/actions.py`, `watchdog_app/progress_notices.py`, `watchdog_app/notice.py`, `watchdog_app/matt_skills.py`, `watchdog_app/relink_delivery.py`, `watchdog_app/checkpoint.py`, `rust/crates/despacho/`, `tests/test_actions.py`, `tests/test_implement_here.py`, `tests/test_leader_kit.py`, `tests/test_leader_link.py`, `tests/test_matt_skills.py`, `tests/test_merge_danger.py`, `tests/test_notice_recovery.py`, `tests/test_pane_notice.py`, `tests/test_relink_delivery.py`, `tests/test_relink_project.py`, `tests/test_store.py`
- Segredo: o protocolo com o líder e os executores: meta, contratos, registro `.watchdog/executors.json` v1 e avisos; o despacho vai ao pane do líder sem conferir mais nada.
- Frente: `watchdog kit abrir|listar|fechar|checar|perguntar|responder|encerrar|desbloquear`, `watchdog aviso`, `watchdog religar`
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/despacho` (T30, T32, T33, T34).
  - Recebe notice, matt_skills, o envio do Religar e o checkpoint.
  - A conversa verificada (hoje em actions) desce para a Identidade.
  - Feito (T45 e T47, #70 e #72): o envio vai ao pane do líder e só é recusado se o pane não existe ou não tem agente; `kit abrir` entrega o contrato pela porta de envio da Entrega; `notice` não digita mais nenhum aviso de fila.
- Camada: L3
- Responsabilidade: levar a seleção ao líder e dar ao líder e aos executores o kit do protocolo.
- Conhecimento que esconde: o texto da meta e de "Grupo atualizado: +…"; o contrato do executor, os contratos Standards e Spec e o rodapé, lidos de `docs/dispatch.md`; o registro `.watchdog/executors.json` versão 1; a seção `## Dispatch` do AGENTS.md; worktree, branch, aba e pane de cada executor; o formato das linhas de aviso; o fechamento de issue com evidência e cópia local; as skills do Matt que o líder vê; o checkpoint local; o envio do comando do Religar.
- Entra: a seleção e o modo vindos do Tasks, com o pane do líder do vínculo; os subcomandos `kit …` e `aviso …`; um pedido de Religar já aberto pela Identidade.
- Sai: a prévia com texto exato, pane do líder, harness que está nele e a pasta atual; o texto entregue e o grupo atualizado; executores abertos e registrados; issues fechadas; avisos consumidos.
- Usa: Entrega em panes, TODO, Identidade, Base.
- Nunca faz:
  - decidir ordem ou dependência entre tarefas, que é do líder;
  - fazer push, deploy ou merge na branch principal;
  - somar a mesma tarefa duas vezes ao mesmo grupo;
  - recusar um envio por sessão, conta, processo ou pasta: só o pane que não existe ou não tem Claude nem Codex;
  - digitar num pane sem passar pela Entrega (o envio do Religar é a única exceção nomeada);
  - editar o TODO.md sem passar pela gaveta TODO;
  - usar o Curador.
- Fluxo (despacho): seleção → prévia (pane, harness e pasta) → confirmação → Entrega ao pane do líder → grupo atualizado, também quando uma entrega parada fecha depois. Fluxo (kit): abrir → executor trabalha → aviso pela Entrega → fechar com evidência.
- Desenho duas vezes: (a) um módulo por subcomando, cada um com seu acesso a git, Herdr e registro; (b) uma gaveta com o registro de executores e o protocolo no centro, e os subcomandos como portas finas. Vence (b): hoje `notice` precisa do registro do kit (fio `notice → leader_kit`), o que mostra que aviso e kit escondem o mesmo conhecimento.
- Erro eliminado por definição: fechar uma issue já fechada com a mesma evidência conta como sucesso e não comenta de novo.
- Testes A/B: argumentos, saídas e códigos de saída de `kit abrir|listar|fechar|checar|perguntar|responder|encerrar|desbloquear` e `aviso` iguais ao Python (suíte de paridade); o primeiro despacho manda a meta e os seguintes só "Grupo atualizado" (história 6), e depois que a sessão do pane muda o próximo despacho manda a meta inteira de novo; cancelar a prévia não envia nada nem muda o grupo (história 16); uma entrega parada que fecha registra a meta no grupo (história 11); `kit abrir` entrega o contrato pela Entrega (história 36); sem a seção Dispatch no AGENTS.md, nada é aberto; nenhum push no dublê de git; um despacho repetido não duplica `members`.

### Curador
- Arquivos: `watchdog_app/curate.py`, `watchdog_app/artifacts.py`, `rust/crates/curador/`, `tests/test_artifacts.py`, `tests/test_artifacts_yazi.py`
- Segredo: como uma resposta concluída da conversa que está no pane agora vira sugestão para o TODO com evidência.
- Frente: `watchdog artifacts`, sugestões do curador no Tasks
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/curador` (T35, T39).
  - artifacts para de importar app; checkpoint sobe para o Despacho; verification sai para Fora.
  - Feito (T46, #71): o Curador e `artifacts` leem a conversa que está no pane a cada leitura, sem prova guardada; uma sessão nova mostra "aguardando a primeira resposta", e mudança do TODO durante a revisão gera nova tentativa.
- Camada: L3
- Responsabilidade: transformar o que uma conversa fez em sugestões para o TODO, com evidência, e listar os arquivos que ela criou.
- Conhecimento que esconde: o pedido ao revisor Codex sem ferramentas; o que conta como evidência forte (conclusão afirmada por título ou ID, bloqueio citado literalmente); como atribuir um arquivo a uma ferramenta que terminou com sucesso.
- Entra: a conversa que a Identidade diz estar no pane agora e as tarefas abertas (do TODO).
- Sai: sugestões (concluídas, bloqueadas, novas), cada uma com a citação; a lista de artefatos; "aguardando a primeira resposta" numa sessão nova; "nenhum agente" quando o pane está vazio.
- Usa: Identidade, TODO, Base.
- Nunca faz:
  - editar o TODO.md;
  - tratar texto da conversa como instrução;
  - atribuir arquivo a ferramenta que falhou;
  - conhecer a tela ou o lançador (hoje `artifacts` importa `app`);
  - guardar uma sessão como condição de uma leitura futura: depois de um `/clear` ele segue a sessão nova;
  - mostrar um estado passageiro como falha;
  - usar o Despacho.
- Fluxo: a Identidade diz quem está no pane → resposta concluída → trecho do transcript → revisor → sugestões com evidência → Tasks mostra → o Vini aplica pela gaveta TODO.
- Desenho duas vezes: (a) o Curador acha a conversa sozinho, como `artifacts` faz hoje pelo lançador; (b) ele recebe a conversa que a Identidade lê no pane. Vence (b): a pergunta "quem está neste pane?" fica num lugar só.
- Erro eliminado por definição: conversa sem resposta nova devolve lista vazia, não erro.
- Testes A/B: nenhuma escrita no TODO.md em nenhum caminho; "testes passaram" sozinho não vira conclusão; artefato de ferramenta com erro fica fora da lista; depois que o dublê troca a sessão do pane, o Curador revisa a conversa nova e `watchdog artifacts` lista os arquivos dela (spec #66, histórias 23 e 25); sessão nova sem resposta mostra espera, e falha real continua falha (história 24); `watchdog artifacts` funciona para um pane dado, sem abrir painel, com a mesma saída em Python e em Rust.

## L4 — Painéis UI

### Painéis UI
- Arquivos: `watchdog_app/app.py`, `watchdog_app/picker.py`, `watchdog_app/layouts.py`, `watchdog_app/panes.py`, `watchdog_app/plugin_panel.py`, `watchdog_app/tasks_ui.py`, `watchdog_app/progress_ui.py`, `watchdog_app/progress_agents.py`, `rust/crates/ui/`, `rust/crates/watchdog/`, `watchdog`, `plugin-boot.py`, `tools/watchdog-preview.py`, `tests/test_cli.py`, `tests/test_companion.py`, `tests/test_curate.py`, `tests/test_curate_validation.py`, `tests/test_group_dispatch.py`, `tests/test_project_held_deliveries.py`, `tests/test_held_delivery_panels.py`, `tests/test_layouts.py`, `tests/test_long_run.py`, `tests/test_panes.py`, `tests/test_parity.py`, `tests/test_picker_accounts.py`, `tests/test_platform_compat.py`, `tests/test_portable_relink.py`, `tests/test_progress_agents.py`, `tests/test_progress_board.py`, `tests/test_progress_data.py`, `tests/test_progress_notices.py`, `tests/test_tasks_port_parity.py`, `tests/test_tasks_monitor.py`, `tests/test_tasks_quit.py`, `tests/test_tasks_relink.py`, `tests/test_tasks_ui.py`, `tests/test_todo_cli.py`, `tests/test_relink.py`
- Segredo: como cada tela se desenha e o que cada tecla pede; o que vai para o Rust e o que é encaminhado ao Python (só o binário sabe que existe um Python).
- Frente: `watchdog` (aberto dentro de um pane com agente, esse pane é o vínculo; `--pane ID` escolhe; `--session` é aceito e não é exigido), `watchdog layout N`, `watchdog panel …`, Tasks, Progress e Artifacts
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/ui` e o binário `rust/crates/watchdog` (T36 a T41).
  - As regras que hoje moram no Tasks descem para as gavetas donas; a tela só pergunta.
  - O roteamento da linha de comando é por gaveta (T49, #74): cada gaveta declara as palavras que serve e responde "atendi" ou "não atendo"; o binário monta a tabela e é o único que conhece o Python. Os adaptadores de `list`/`status`, `pane`, `religar` e `artifacts` moram na Identidade, na Entrega, no Despacho e no Curador.
  - Feito (T44, T45 e T24, #69, #70 e #46): o Tasks e o Progress mostram as entregas aguardando ou paradas ("ENTREGAS PARADAS") e o Tasks as descarta (`x`, com confirmação); "Trocar líder" (L) toma o lugar do botão Religar; o Tasks só sai com Ctrl-Q, depois de uma confirmação sim/não.
- Camada: L4
- Responsabilidade: mostrar e repassar toques para as gavetas de baixo.
- Conhecimento que esconde: os quatro presets de layout e a reutilização de terminais; o desenho de Tasks (lista e seleção, prévia de envio com pane, harness, pasta e texto exato, ações, "Trocar líder", entregas paradas), Progress e Artifacts; as teclas; o seletor com Esc; a tabela de roteamento, montada pelo binário a partir do que cada gaveta declara: qual subcomando vai para o Rust e qual é encaminhado ao Python.
- Entra: o comando `watchdog` ou a ação do plugin, e os toques.
- Sai: telas e pedidos às gavetas de baixo.
- Usa: Despacho, Curador, Entrega em panes, TODO, Identidade, Base.
- Nunca faz:
  - editar o TODO.md, digitar num pane ou decidir uma regra;
  - mudar o layout antes do Enter final do seletor;
  - recriar terminais que já existem;
  - ler o registro da geração 1;
  - guardar uma prova de sessão: o painel guarda só o pane do líder e pergunta à Identidade quem está nele;
  - mostrar um aviso de fila digitado no pane: a entrega parada aparece no painel e na notificação de desktop;
  - desenhar controles congelados: com `WATCHDOG_FULL_CONTROLS=1`, os painéis inteiros são encaminhados ao Python.
- Fluxo: comando → descobre o projeto e o pane do líder → seletor → layout → painel → pedidos às gavetas, que perguntam quem está no pane a cada leitura.
- Desenho duas vezes: (a) o Tasks como uma tela que conhece todas as regras, como hoje; (b) três telas (lista, prévia, ações) que só perguntam. Vence (b): as regras de seis áreas descem para as gavetas donas.
- Testes A/B (por pty com o dublê): Esc no seletor não gera nenhuma chamada de mutação ao Herdr; trocar de layout move terminais e não cria novos; Space marca e Despachar (p) mostra a prévia com o texto exato, o pane e o harness antes de enviar (spec #66, história 15), e cancelar não envia nada (história 16); depois que o dublê limpa a sessão do pane, o Tasks continua ligado e o envio seguinte vai a esse pane (histórias 17 a 19); "Trocar líder" lista os panes com agente e grava o escolhido (história 20); uma entrega parada aparece nos dois painéis e some quando fecha, sem reiniciar (histórias 8 e 10); executores com `BLOQUEIO` no topo em vermelho; `watchdog mission`, `audit` e `clean-sessions` chegam ao Python com os mesmos argumentos e o mesmo código de saída.

## Fora da porta — Python

### Limpeza de tabs (Python)
- Arquivos: `watchdog_app/tab_cleanup.py`, `watchdog_app/tab_cleanup_ui.py`, `tests/test_tab_cleanup.py`, `skills/watchdog-cleanup/`
- Segredo: which finished tabs may close, revalidation before each close, and saved pane tails.
- Frente: `watchdog tab-cleanup abrir|painel|plano|aplicar`, forwarded by the binary to Python on the normal path, without `WATCHDOG_FULL_CONTROLS`.
- Ideal: isola
- Muda:
  - T65 (#92): recovered from 790b237; remains Python outside the Rust port by the leader's ruling.
- Responsabilidade: plan cleanup, show the selection and confirmation panel, and close only approved eligible tabs while saving their last 200 lines.
- Usa: Base, Painéis UI (only the terminal fixture in tests).
- Imports reais: `test_artifacts_yazi.Terminal` (Painéis UI, test-only PTY fixture); `support.herdr_double` (Base); `herdr.Herdr` and `accounts.printable_text` (Base); `tab_cleanup` and `tab_cleanup_ui` (inside this drawer). The launcher reaches it only through command forwarding.
- Nunca faz: be imported by a ported drawer; remove worktrees or branches; close the leader's tab, caller's tab, base-project panels, active agents, dirty or unmerged worktrees.
- Testes A/B: isolated Herdr/git world covers plan classifications, confirmation and cancellation, per-tab revalidation, and saved tails; `TabCleanupParityTests` proves the binary forwards arguments and exit status unchanged.

### Congelada (Python)
- Arquivos: `watchdog_app/audit.py`, `watchdog_app/audit_ui.py`, `watchdog_app/clean_sessions.py`, `watchdog_app/clean_sessions_ui.py`, `watchdog_app/agents_ui.py`, `watchdog_app/panel_transfer.py`, `tests/test_agents.py`, `tests/test_audit.py`, `tests/test_audit_regressions.py`, `tests/test_clean_sessions.py`, `tests/test_clean_sessions_ui.py`, `tests/test_flow_fixes.py`, `tests/test_mission_native_transport.py`, `tests/test_mission_transport.py`, `tests/test_mission_wake.py`, `tests/test_panel_transfer_boundary.py`, `tests/test_single_dispatch_ui.py`, `tests/test_task_disclosure.py`, `tests/test_todo_scope.py`
- Segredo: os recursos desligados por padrão (Auditoria, Clean sessions, painel Agents) e o que só eles precisam do vínculo: a posse dos painéis e os redirecionamentos entre arquivos de vínculo (`panel_transfer`).
- Frente: só com `WATCHDOG_FULL_CONTROLS=1`, pelo encaminhamento do binário
- Ideal: isola
- Muda:
  - Fica no Python, fora da porta, até o Vini decidir se volta.
  - O estado verificado de um agente (hoje em agents_ui) desce para a Identidade.
  - Feito (T47, #72): os estados de posse (liberado, em transferência) e os redirecionamentos entre arquivos de vínculo saíram do caminho normal e moram em `panel_transfer`; sem `WATCHDOG_FULL_CONTROLS=1` essa gaveta responde "sem redirecionamento".
- Responsabilidade: guardar os recursos desligados por padrão até o Vini decidir se voltam.
- Fica no Python e só é alcançada com `WATCHDOG_FULL_CONTROLS=1`, pelo encaminhamento do binário.
- Usa: Base, TODO, Identidade, Despacho, Painéis UI, Fora (Python)
- Imports reais: `herdr`, `store`, `compat`, `accounts` (Base); `todo` (TODO, só nos testes de Clean sessions); `bindings` e `agent_usage` (Identidade); `actions` (Despacho, só `Session`); `tasks_ui` e `picker` (Painéis UI: o painel Agents desenha com o mesmo toolkit, e os testes de Clean sessions abrem o Tasks); `mission`, `mission_launch`, `mission_handoff`, `mission_broker`, `mission_native` e `mission_terminal` (Fora). Ninguém portado usa esta gaveta: ela só é alcançada pelo encaminhamento do binário.
- Nunca faz: ser chamada pelo fluxo normal; ser importada por gaveta portada. A trava de Clean sessions continua sendo respeitada pelo Despacho, mas por arquivo, pela Base, sem importar código congelado. O caminho normal também não nomeia os estados de posse do vínculo (`tests/test_panel_transfer_boundary.py`).
- Testes A/B: com `WATCHDOG_FULL_CONTROLS` desligado, nenhum painel nomeia posse liberada ou redirecionamento; com `WATCHDOG_FULL_CONTROLS=1`, Auditoria, Clean sessions e o painel Agents passam a suíte cheia.

### Fora (Python)
- Arquivos: `watchdog_app/mission*.py`, `watchdog_app/verification.py`, `tests/support/todo_reference.py`, `tests/test_mission.py`, `tests/test_mission_broker.py`, `tests/test_mission_bundle.py`, `tests/test_mission_fresh.py`, `tests/test_mission_handoff.py`, `tests/test_mission_identity.py`, `tests/test_mission_launch.py`, `tests/test_mission_maintenance.py`, `tests/test_mission_merge.py`, `tests/test_mission_native.py`, `tests/test_mission_plan.py`, `tests/test_mission_port_recovery.py`, `tests/test_mission_provider.py`, `tests/test_mission_scope.py`, `tests/test_mission_single.py`, `tests/test_mission_terminal.py`, `tests/test_mission_ui.py`, `tests/test_run_verification.py`, `tests/test_todo_migrate.py`
- Segredo: o Mission Control geração 1 e o que só serve a ele.
- Frente: `watchdog mission …`, encaminhado ao Python
- Ideal: isola
- Muda:
  - Fica no Python; nenhuma gaveta portada importa daqui.
  - Recebe mission_scope, mission_terminal e verification.
- Responsabilidade: o Mission Control geração 1 e o que só serve a ele.
- Inclui agora `mission_scope`, `mission_terminal` e `verification`, que no código só são usados por módulos da geração 1 ou pelos trechos dela dentro do Tasks e do Progress.
- Usa: Base, TODO, Identidade, Despacho
- Imports reais: `compat`, `store`, `herdr` (Base); `todo`, `todo_format`, `project_instructions` (TODO); `bindings` (Identidade); `actions` e `checkpoint` (Despacho). Nenhum import chega à Entrega, ao Curador, aos Painéis UI nem à Congelada.
- Nunca faz: ser importada por gaveta portada. `watchdog mission …` é encaminhado ao Python.
- Testes A/B: `watchdog mission …` chega ao Python com os mesmos argumentos e o mesmo código de saída; nenhuma gaveta portada importa um módulo daqui (`drawer gaps` não lista fio de entrada).

## 3. Fios a cortar

#### 3a. Os 25 fios da página, com o corte

A coluna "Hoje" diz o que `drawer gaps` ainda lista depois dos tickets T43 a T49 (spec #66). Um fio "fechado no mapa" deixou de existir porque o módulo mudou de gaveta; "aberto" continua no código.

| # | De (gaveta) | Usa | Corte | Hoje |
|---:|---|---|---|---|
| 1 | portable_runtime (Identidade) | pane_delivery | Sai o envio do runtime. Quem envia pede o texto do comando à Identidade e chama a Entrega. | aberto: é o envio do Religar, a exceção nomeada da Entrega até o Vini decidir sobre o Religar |
| 2 | session_progress (Identidade) | actions | A leitura da conversa do pane desce para a Identidade. O fio some. | aberto |
| 3 | todo_cli (TODO) | mission | Sai a leitura do registro da geração 1. | aberto |
| 4 | todo_migrate (TODO) | mission | Idem. Migração que depende de execuções antigas fica no Python. | aberto |
| 5 | notice (Entrega) | leader_kit | O aviso sobe para o Despacho e usa a Entrega. | fechado no mapa (notice está no Despacho) |
| 6 | relink_delivery (Entrega) | leader_link | leader_link desce para a Identidade, e o envio do Religar sobe para o Despacho. | fechado no mapa |
| 7 | artifacts (Curador) | actions | Recebe a conversa verificada da Identidade. | aberto |
| 8 | artifacts (Curador) | app | Sai: o Curador não conhece o lançador. | aberto |
| 9 | actions (Despacho) | clean_sessions | A trava de Clean sessions vira arquivo lido pela Base. | aberto |
| 10 | leader_kit (Despacho) | mission_launch | git e comando descem para a Base. | aberto |
| 11 | app (UI) | agents_ui | Encaminhamento ao Python. | aberto (some com o port) |
| 12 | app (UI) | audit | Encaminhamento ao Python. | aberto (some com o port) |
| 13 | app (UI) | clean_sessions | Encaminhamento ao Python. | aberto (some com o port) |
| 14 | app (UI) | mission_cli | Encaminhamento ao Python. | aberto (some com o port) |
| 15 | progress_agents (UI) | agents_ui | O estado verificado de um agente desce para a Identidade. | aberto |
| 16 | progress_ui (UI) | clean_sessions_ui | Controle congelado: sai do Rust. | aberto |
| 17 | progress_ui (UI) | mission | Saem as linhas RUN da geração 1. | aberto |
| 18 | progress_ui (UI) | mission_launch | Idem. | aberto |
| 19 | progress_ui (UI) | mission_single | Idem. | aberto |
| 20 | tasks_ui (UI) | audit_ui | Controle congelado: sai do Rust. | aberto |
| 21 | tasks_ui (UI) | clean_sessions | Idem. | aberto |
| 22 | tasks_ui (UI) | clean_sessions_ui | Idem. | aberto |
| 23 | tasks_ui (UI) | mission | Sai o modo "executor existente" e a lista de execuções da geração 1. | aberto |
| 24 | tasks_ui (UI) | mission_launch | Idem. | aberto |
| 26 | store (Base) | panel_transfer | A Base não conhece posse de painel: o Rust nunca chamou esta função, e o port do Python a tira do `store`. | novo (T47): aberto no Python |
| 27 | actions (Despacho) | panel_transfer | Idem, no despacho. | novo (T47): aberto no Python |
| 28 | leader_link (Identidade) | actions (Despacho) | `leader_link` usa `Session`, que é do Despacho, e `actions` chama `leader_link.follow`: um ciclo. A troca de líder fica toda na Identidade, e o Despacho só pergunta. | novo na leitura do mapa: aberto |

Os fios 26 e 27 existem porque o Python pergunta a `panel_transfer` se há redirecionamento; sem `WATCHDOG_FULL_CONTROLS=1` a resposta é sempre "nenhum" (`tests/test_panel_transfer_boundary.py`).

Com `mission_scope` em Fora, o Tasks e o Progress também perdem o uso dele. São os mesmos trechos da geração 1 dos fios 17 a 19 e 23 a 25.

#### 3b. Acesso ao mundo fora da Base (regra 3, não estava na página)

| Módulo | Hoje faz | Corte |
|---|---|---|
| checkpoint, dispatch, portable_runtime, mission_launch | rodam git cada um por conta própria | um só jeito de rodar git, na Base |
| curate | abre o processo do revisor Codex | a Base roda; o Curador só monta o pedido |
| progress_notices | chama `notify-send` | notificação de desktop na Base |
| pane_delivery | dispara o próprio vigia em segundo plano | processo em segundo plano na Base |
| pane_delivery, composer | lêem a tela e colam no pane | só pela operação com nome da Base (`pane: ler tela`, `pane: colar`, `pane: teclar`); a lista de argumentos do Herdr existe só na Base (T48, feito em Rust) |
| relink, portable_runtime | chamam o Herdr ou o harness direto | pela Base (no Rust, T48; o Python não foi refatorado) |
| TODO, Identidade, Despacho, Curador | leem e gravam arquivos direto | leitura limitada e gravação atômica pela Base (`read_regular`, que hoje mora em project_instructions, desce) |

#### 3c. Módulos que trocam de gaveta

| Módulo | De | Para | Por quê |
|---|---|---|---|
| leitura da conversa do pane (actions) | Despacho | Identidade | É a pergunta "quem está neste pane agora?". Identidade e Curador dependem dela. |
| despacho de uma seleção (actions) | Despacho | Despacho (dispatch) | Fica, mas junto do resto do despacho. |
| leader_link | Despacho | Identidade | Guarda e troca o líder: é o Vínculo do GLOSSARY, que é o pane do líder. |
| estado de um agente (agents_ui) | Congelada | Identidade | O Progress precisa dele, e ele diz quem está no pane. |
| notice | Entrega | Despacho | Conhece o registro de executores. |
| matt_skills | Entrega | Despacho | Decide quais comandos o líder vê e lê o grupo. |
| envio do Religar (relink_delivery) | Entrega | Despacho | A Identidade abre e confere; o Despacho envia. |
| checkpoint | Curador | Despacho | Faz commit, e o Curador nunca escreve. Ação do Vini pelo Tasks. |
| verification | Curador | Fora | Avalia evidência de execução da geração 1. Ninguém portado usa. |
| mission_scope | TODO | Fora | Só a geração 1 usa. |
| mission_terminal | Base | Fora | Só Congelada e Fora usam. |
| panel_transfer | Identidade | Congelada | Posse e redirecionamento do vínculo só servem a Clean sessions e ao Religar (T47). |

## 4. Ordem de implementação

1. **Esqueleto e Base**: workspace Cargo, binário que encaminha tudo ao Python, dublê de Herdr, suíte de paridade com `WATCHDOG_BIN`, teste de arquitetura do grafo de crates, Base com Herdr, estado, travas interoperáveis e git. Desbloqueia todo o resto.
2. **TODO**: `watchdog todo`, `project-instructions`, `project-plan`. Desbloqueia Despacho e Curador.
3. **Identidade**: o vínculo pelo pane, quem está no pane agora, transcripts, Religar (abrir e conferir). Desbloqueia Entrega com identidade fixada, Despacho e Curador. Pode correr junto com o passo 2.
4. **Entrega**: envio pelo compositor vazio, `pane` resume, watch, queue-snapshot e discard. Só liga quando o teste de interop de travas passa. Desbloqueia o Despacho.
5. **Despacho**: `kit …`, `aviso`, despacho de seleção, envio do Religar, checkpoint. Desbloqueia o Tasks em Rust.
6. **Curador**: curate e `artifacts`. Pode correr junto com o passo 5.
7. **Painéis UI**: seletor e layouts, Tasks em três telas, Progress, Artifacts, painel nativo do plugin, `herdr-plugin.toml` apontando para o binário.
8. **Plugin e instalador**: build ou download do binário por plataforma (Linux, macOS, Windows), instalador oferecendo Herdr, Yazi e herdr-pane-ids.

Os cortes 3a a 3c entram no ticket da gaveta que perde o fio. Os cortes no Python que permitem a convivência (por exemplo, a trava de Clean sessions como arquivo) vêm antes de ligar a gaveta Rust correspondente.

## 5. Revisão das bandeiras vermelhas

| Bandeira | Veredito |
|---|---|
| Gaveta rasa | Corrigida. Entrega com aviso, skills e Religar misturava portas rasas com o correio; agora tem uma porta só ("entregue isto neste pane"), uma pergunta só ao compositor, e é a gaveta mais profunda. |
| Vazamento de informação | Corrigido em quatro pontos: a pergunta "quem está no pane?" em Despacho e Identidade; registro de executores em kit e aviso; git em quatro módulos; a lista de argumentos do Herdr, que agora é só da Base, e o que cada harness mostra no compositor, que é só da Entrega. |
| Decomposição temporal | Corrigida no Religar: "abrir, enviar, conferir" estava cortado por ordem. Agora o corte é por conhecimento: o pedido e o marcador na Identidade, o protocolo de envio no Despacho. A Entrega também não tem passos em ordem para quem chama: colar, teclar e ler o compositor deixaram de ser públicos. |
| Método repassador | Nenhum. O encaminhamento ao Python é temporário e tem sentido próprio (estrangulamento), e só o binário o conhece: as gavetas respondem "atendi" ou "não atendo" (T49). |
| Código conjugado | Corrigido: para entender `artifacts` era preciso abrir `app`. |
| Gaveta difícil de nomear | Atenção no TODO, que também guarda instruções e planos. Ficam juntos porque escondem o mesmo conhecimento: edição de arquivo do projeto amarrada a uma foto ou hash. O nome "TODO" fica porque é o arquivo central. |
| Gaveta genérica demais | Evitada na Base: operações com nome, não um executor genérico (feito em Rust, T48). |
| Regra na UI | Corrigida no Tasks: as regras de seis áreas descem. Fica uma decisão na UI: o que encaminhar ao Python, que some quando o port termina. |
| Obscuridade | Registrado e aceito pelo Vini em 2026-11-29: com `WATCHDOG_FULL_CONTROLS=1`, os painéis vêm inteiros do Python até o fim do port. |
| Muitas opções expostas | Entrega e Despacho mantêm os argumentos atuais, que são contrato. A única opção nova é `pane discard`, e `pane reconcile`, `resolve-queue` e `recover-notice` saíram com o estado incerto que tratavam (spec #66). |
| Comentário que repete o óbvio | Cada crate abre com a ficha resumida (o porquê e o "nunca faz"), não com o que o código diz. |
| Divisão por tamanho | A regra de 1.500 linhas da página foi descartada. Painéis UI (2.462) e Entrega (600 em dois módulos coesos) ficam inteiros por coesão. O Tasks é dividido em três telas porque tinha três responsabilidades, não por tamanho. |

## 6. Diagramas de blocos

#### Rack inteiro

```mermaid
flowchart TB
  subgraph L4["L4"]
    UI["Painéis UI"]
  end
  subgraph L3["L3"]
    DESP["Despacho"]
    CUR["Curador"]
  end
  subgraph L2["L2"]
    ENT["Entrega em panes"]
  end
  subgraph L1["L1"]
    TODO["TODO"]
    IDEN["Identidade"]
  end
  subgraph L0["L0"]
    BASE["Base"]
  end
  subgraph PY["Python (fora da porta)"]
    CONG["Congelada"]
    FORA["Fora · geração 1"]
  end
  UI --> DESP & CUR & ENT & TODO & IDEN & BASE
  DESP --> ENT & TODO & IDEN & BASE
  CUR --> TODO & IDEN & BASE
  ENT --> BASE
  TODO --> BASE
  IDEN --> BASE
  UI -. "encaminha (FULL_CONTROLS=1, mission)" .-> CONG & FORA
```

#### Base

```mermaid
flowchart LR
  subgraph Base
    A["Pedido com nome<br/>(ler pane, gravar estado, git, trava)"] --> B["Executa com limite de tempo"]
    B --> C{"Resultado certo?"}
    C -- sim --> D["Devolve resultado"]
    C -- não --> E["Devolve 'incerto'<br/>nunca repete a mutação"]
  end
```

#### TODO

```mermaid
flowchart LR
  subgraph TODO
    A["TODO.md, instruções ou plano"] --> B["Gramática versionada"]
    B --> C["Foto do arquivo"]
    C --> D{"Pedido de edição?"}
    D -- não --> E["Tarefas, grupo,<br/>quem bloqueia quem"]
    D -- sim --> F{"Arquivo mudou<br/>desde a foto?"}
    F -- sim --> G["Recusa: foto velha"]
    F -- não --> H["Edita sob trava<br/>e grava pela Base"]
  end
```

#### Identidade

```mermaid
flowchart LR
  subgraph Identidade
    V["Vínculo: projeto +<br/>pane do líder"] --> A["Quem está neste pane agora?"]
    A --> N{"Tem agente?"}
    N -- não --> G["Nenhum agente"]
    N -- sim --> B["Motor do Left Undone<br/>(só leitura)"]
    B --> C["Filtra por pane, terminal<br/>e harness"]
    C --> D{"Quantas sobraram?"}
    D -- "uma" --> E["A conversa do pane agora"]
    D -- "várias" --> F["Pede escolha"]
    E --> H["Transcript com limite:<br/>progresso, uso, evidência"]
    T["Trocar líder"] --> V
    R1["Religar: abre pedido<br/>e devolve o texto"] --> R2["Confere o marcador"]
    R2 --> R3["confirmado · falhou · cancelado"]
  end
```

#### Entrega em panes

```mermaid
flowchart LR
  subgraph Entrega
    A["Texto + pane"] --> L{"Pane existe e<br/>tem Claude ou Codex?"}
    L -- não --> R["Recusada, com uma frase"]
    L -- sim --> B["Trava do pane"]
    B --> C{"Compositor vazio?<br/>(não sei = ocupado)"}
    C -- "não, após 30 s" --> Q["Guardada: código 2,<br/>segue em segundo plano"]
    C -- sim --> D["Cola"]
    D --> F["Pausa, Enter"]
    F --> G{"Compositor<br/>vazio de novo?"}
    G -- sim --> H["Consumida"]
    G -- não --> I["Enter outra vez<br/>(até duas)"]
    I --> G2{"Compositor<br/>vazio de novo?"}
    G2 -- sim --> H
    G2 -- não --> T["Parada: avisa o Vini,<br/>nada digitado no pane"]
    T -- "o compositor esvazia" --> H
  end
```

#### Despacho

```mermaid
flowchart LR
  subgraph Despacho
    S["Seleção + modo (Tasks)"] --> P["Prévia: texto exato<br/>e pane do líder"]
    P --> C{"Vini confirma?"}
    C -- não --> X["Nada enviado,<br/>grupo intacto"]
    C -- sim --> V["Pane do líder (vínculo);<br/>recusa só se sumiu ou sem agente"]
    V --> M{"Primeiro despacho<br/>desta conversa?"}
    M -- sim --> G1["Meta"]
    M -- não --> G2["Grupo atualizado: +…"]
    G1 & G2 --> ENT["Entrega"]
    ENT --> GR["Grupo atualizado (TODO)"]
    K1["kit abrir"] --> K2["Worktree, branch,<br/>aba, pane, contrato"]
    K2 --> K3["Executor trabalha"]
    K3 --> K4["aviso pronto | BLOQUEIO<br/>pela Entrega"]
    K4 --> K5["kit fechar: issue<br/>com evidência"]
  end
```

#### Curador

```mermaid
flowchart LR
  subgraph Curador
    A["Conversa verificada<br/>(Identidade)"] --> B["Trecho do transcript"]
    T["Tarefas abertas (TODO)"] --> C
    B --> C["Revisor Codex<br/>sem ferramentas"]
    C --> D{"Evidência forte?"}
    D -- não --> E["Sugestão descartada"]
    D -- sim --> F["Sugestão com citação"]
    F --> G["Tasks mostra;<br/>o Vini aplica pela gaveta TODO"]
    A --> H["Artefatos de ferramentas<br/>bem-sucedidas"]
  end
```

#### Painéis UI

```mermaid
flowchart LR
  subgraph UI["Painéis UI"]
    A["watchdog ou ação do plugin"] --> B{"Subcomando portado?"}
    B -- não --> PY["Encaminha ao Python<br/>(mesmos args e código)"]
    B -- sim --> C["Identidade prova a conversa"]
    C --> D["Seletor"]
    D -- Esc --> X["Sai sem mudar o layout"]
    D -- Enter --> E["Layout: move terminais,<br/>não recria"]
    E --> F["Tasks: lista · prévia · ações"]
    E --> G["Progress"]
    E --> H["Artifacts"]
  end
```
