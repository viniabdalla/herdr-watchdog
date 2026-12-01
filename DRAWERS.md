# Rack de gavetas do Watchdog

Arquitetura do port para Rust, feita a partir da spec #49 e do código em `main` (132d7ba).
O grafo de imports foi recalculado do código e bate exatamente com a página "Rack do Watchdog".
Este documento corrige a página em três pontos, todos explicados nas bandeiras vermelhas:

- A conversa verificada e o vínculo moram hoje no Despacho, mas são conhecimento da Identidade. Eles descem.
- A Entrega tinha três peças com regra de negócio (aviso, skills do Matt, envio do Religar). Elas sobem para o Despacho, e a Entrega fica só com o correio.
- Três módulos só servem à geração 1 (`verification`, `mission_scope`, `mission_terminal`) e vão para Fora.

A página também traz a regra "gaveta com mais de 1.500 linhas é sinal de que são duas". Ela foi descartada: tamanho nunca é motivo para dividir.

## 1. Rack

| Camada | Gaveta | Linhas Python | Guarda |
|---|---|---:|---|
| L4 | Painéis UI | 2.462 | Como cada tela se desenha e o que cada tecla pede |
| L3 | Despacho | 1.070 | O protocolo com o líder e os executores |
| L3 | Curador | 594 | Como uma resposta concluída vira sugestão com evidência |
| L2 | Entrega em panes | 691 | Como digitar no pane de outro agente sem atropelar ninguém |
| L1 | TODO | 1.285 | A gramática e as edições seguras dos arquivos do projeto |
| L1 | Identidade | 1.258 | Qual conversa está em qual pane, com prova |
| L0 | Base | 686 | Como falar com Herdr, disco, git, processos e o sistema |
| — | Congelada (Python) | 1.649 | Auditoria, Clean sessions, painel Agents |
| — | Fora (Python) | 4.064 | Mission Control geração 1 e o que só serve a ela |

Vão para Rust 8.046 linhas. Ficam no Python 5.713.

Módulos por gaveta, depois das mudanças:

- **Base**: herdr, compat, store, accounts, installation, install_tools, pane_ids_install, mais os utilitários git, comando e boot_id, que descem da geração 1.
- **TODO**: todo_format, todo, todo_migrate, todo_cli, long_run, project_history, dispatch_preview, project_instructions, project_plans.
- **Identidade**: bindings, relink, portable_runtime, transcripts, session_progress, agent_usage, a conversa verificada (hoje em actions), leader_link e o estado verificado de um agente (hoje em agents_ui).
- **Entrega**: pane_delivery.
- **Despacho**: leader_kit, dispatch (com o despacho que hoje está em actions), progress_notices, notice, matt_skills, o envio do Religar (hoje em relink_delivery) e checkpoint.
- **Curador**: curate, artifacts.
- **Painéis UI**: app, picker, layouts, panes, plugin_panel, tasks_ui, progress_ui, progress_agents.
- **Congelada**: audit, audit_ui, clean_sessions, clean_sessions_ui, agents_ui, panel_transfer (posse e redirecionamento do vínculo, só com `WATCHDOG_FULL_CONTROLS=1`; o caminho normal não nomeia esses estados — `tests/test_panel_transfer_boundary.py`).
- **Fora**: os 13 módulos mission_* da spec, mais mission_scope, mission_terminal e verification.

## 2. Fichas
As fichas seguem por andar, de baixo para cima. Os campos `Arquivos`, `Segredo`, `Frente`, `Ideal` e `Muda` são os que o The Drawer lê; os demais são o desenho do port.

## L0 — Base

### Base
- Arquivos: `watchdog_app/herdr.py`, `watchdog_app/compat.py`, `watchdog_app/store.py`, `watchdog_app/accounts.py`, `watchdog_app/installation.py`, `watchdog_app/install_tools.py`, `watchdog_app/pane_ids_install.py`, `rust/crates/base/`
- Segredo: como falar com Herdr, disco, git, processos e o sistema; gravação atômica e travas por pane iguais às do Python.
- Frente: operações com nome: `pane: ler tela`, `git: ponta da branch`, `trava: segurar pane`, `estado: gravar`
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/base` (T26 em diante).
  - Recebe os utilitários de git, comando e boot_id que hoje estão na geração 1.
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
  - ler variável de ambiente para outra gaveta decidir, porque ela entrega valores já interpretados.
- Fluxo: pedido → executa com limite de tempo → devolve resultado ou "incerto".
- Desenho duas vezes: (a) cada gaveta recebe um executor genérico de comandos e monta os argumentos; (b) a Base oferece operações com nome ("pane: ler tela", "git: ponta da branch", "trava: segurar pane"). Vence (b): o conhecimento do formato de cada ferramenta fica num lugar só, e o dublê de Herdr dos testes é um só. Em (a) o formato vazaria para cada chamador, como hoje acontece com git em quatro módulos.
- Erro eliminado por definição: soltar uma trava que já não está presa conta como sucesso.
- Testes A/B: um timeout numa mutação do Herdr devolve "incerto" e o dublê registra uma chamada só; o estado gravado sobrevive a uma queda no meio da gravação; uma trava segura pelo Python faz o Rust esperar, e o contrário também (spec #49, Testing Decisions, interop de travas); nenhuma escrita sai da pasta de estado (dublê de disco).

## L1 — TODO e Identidade

### TODO
- Arquivos: `watchdog_app/todo_format.py`, `watchdog_app/todo.py`, `watchdog_app/todo_migrate.py`, `watchdog_app/todo_cli.py`, `watchdog_app/long_run.py`, `watchdog_app/project_history.py`, `watchdog_app/dispatch_preview.py`, `watchdog_app/project_instructions.py`, `watchdog_app/project_plans.py`, `rust/crates/todo/`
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
- Arquivos: `watchdog_app/bindings.py`, `watchdog_app/relink.py`, `watchdog_app/portable_runtime.py`, `watchdog_app/transcripts.py`, `watchdog_app/session_progress.py`, `watchdog_app/agent_usage.py`, `watchdog_app/leader_link.py`, `rust/crates/identidade/`
- Segredo: qual conversa está em qual pane, com prova (pane, terminal, harness e sessão nativa).
- Frente: `watchdog list`, `watchdog status`, conversa verificada, abrir e conferir um Religar
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/identidade` (T29, T34, T35).
  - Recebe a conversa verificada (hoje em actions), leader_link e o estado verificado de um agente (hoje em agents_ui).
  - Corta o fio portable_runtime → pane_delivery: o envio do Religar sobe para o Despacho.
- Camada: L1
- Responsabilidade: dizer, com prova, qual conversa está em qual pane, de qual conta, e o que ela fez.
- Conhecimento que esconde: o motor de identidade do Left Undone (só leitura); como pane, terminal, harness e sessão nativa se confirmam entre si; o formato dos transcripts do Claude e do Codex (leitura com limite); o marcador do Religar e seu registro em disco; como seguir o líder quando a sessão é limpa no mesmo pane.
- Entra: o pane e a sessão de onde o pedido parte; ou um pedido de Religar; ou a conversa verificada para ler progresso, uso e evidência.
- Sai: a conversa verificada (conta, sessão, pane), um pedido de escolha quando há mais de uma candidata, ou "nenhuma, confira o registro nativo"; o estado verificado de um agente ("Trabalhando", "Sessão alterada", "Fechado"); trechos do transcript; para o Religar, a referência e o texto do comando a enviar, e depois "confirmado", "falhou" ou "cancelado".
- Usa: Base.
- Nunca faz:
  - adivinhar a sessão por foco ou pasta;
  - tratar o pane herdado por um comando como prova;
  - gravar no estado do Left Undone;
  - executar conteúdo de um transcript;
  - digitar em pane: quem envia o comando do Religar é o Despacho, pela Entrega.
- Fluxo: pane e sessão → candidatos do motor → filtra por pane, terminal e sessão → exatamente um → conversa verificada.
- Desenho duas vezes: (a) a Identidade faz o Religar inteiro, inclusive o envio; (b) a Identidade abre o pedido e devolve o texto, outra gaveta envia, e a Identidade confere o marcador. Vence (b): em (a) a Identidade precisaria usar a Entrega, que está acima dela, e é exatamente o fio `portable_runtime → pane_delivery` de hoje.
- Erro eliminado por definição: conferir um Religar já confirmado devolve "confirmado" de novo.
- Testes A/B: dois candidatos no mesmo pane geram pedido de escolha, nunca escolha automática; o banco do Left Undone fica intacto byte a byte; um transcript com um comando dentro não gera nenhuma chamada ao dublê; um Religar sem marcador nunca vira confirmado; nenhuma chamada de envio ao Herdr parte desta gaveta.

## L2 — Entrega

### Entrega em panes
- Arquivos: `watchdog_app/pane_delivery.py`, `rust/crates/entrega/`
- Segredo: como digitar no pane de outro agente sem atropelar ninguém e confirmar o consumo.
- Frente: entregar(texto, pane); `watchdog pane resume|watch|queue-snapshot|discard`. Colar, teclar e ler o compositor não são públicos (spec #66, ticket #72); a única exceção nomeada é o envio do Religar, até o Vini decidir sobre o Religar.
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/entrega` (T30, T31).
  - notice, matt_skills e o envio do Religar sobem para o Despacho; fica só o correio.
- Camada: L2
- Responsabilidade: fazer uma mensagem chegar inteira ao pane de outro agente e confirmar que foi lida.
- Conhecimento que esconde: a máquina de estados (trava → o pane existe e tem Claude ou Codex → compositor vazio → cola → Enter → consumida quando o compositor esvazia; senão repete o Enter e fica parada); quando o segundo Enter vira Tab (só aviso simples ao Codex ocupado, nunca `/…` ou `$…`); o registro privado de mensagens aguardando, enviadas, paradas e descartadas, com a fila atrás delas; a espera em segundo plano depois de 30 s; o aviso de desktop de uma entrega parada por dois minutos; o arquivo de registros antigos incertos ou travados.
- Entra: o texto e o pane de destino. Nenhuma sessão, conta, terminal ou processo é conferido.
- Sai: "consumida", "guardada, segue em segundo plano" (código 2) ou "recusada" (o pane não existe mais, ou não tem Claude nem Codex), sempre com o registro. Não existe estado incerto.
- Usa: Base.
- Nunca faz:
  - colar duas vezes a mesma entrega;
  - digitar um aviso de fila no pane;
  - apagar ou sobrescrever rascunho de pessoa;
  - comparar a tela com o texto enviado;
  - conhecer o kit, o líder, o grupo ou o TODO;
  - mandar texto e Enter separados.
- Fluxo: segura a trava do pane → espera compositor vazio → cola → pausa → Enter → confere que o compositor esvaziou → solta a trava.
- Desenho duas vezes: (a) expor os passos (colar, teclar, ler o compositor) para quem chama; (b) "entregue isto neste pane", com resume, watch, queue-snapshot e discard para o líder destravar. Vence (b): é a gaveta mais profunda do rack, com uma porta e 691 linhas de cuidado por trás.
- Erro eliminado por definição: retomar uma entrega já consumida devolve "consumida" sem tocar no pane.
- Testes A/B: com rascunho humano no compositor, nada é colado até ele esvaziar; após 30 s sai com código 2 e uma única cópia chega depois (spec #49, histórias 22 a 24); texto que fica no compositor vira entrega parada e fecha quando ele esvazia, sem segundo paste; o kit entrega o contrato do executor pela mesma porta (spec #66, história 36); só a Entrega e a exceção nomeada do Religar colam ou teclam (teste de arquitetura); Tab nunca é usado para `/…` ou `$…`; a Entrega não lê `.watchdog/executors.json`.

## L3 — Despacho e Curador

### Despacho
- Arquivos: `watchdog_app/leader_kit.py`, `watchdog_app/dispatch.py`, `watchdog_app/actions.py`, `watchdog_app/progress_notices.py`, `watchdog_app/notice.py`, `watchdog_app/matt_skills.py`, `watchdog_app/relink_delivery.py`, `watchdog_app/checkpoint.py`, `rust/crates/despacho/`
- Segredo: o protocolo com o líder e os executores: meta, contratos, registro `.watchdog/executors.json` v1 e avisos.
- Frente: `watchdog kit abrir|listar|fechar|checar|perguntar|responder|encerrar|desbloquear`, `watchdog aviso`, `watchdog religar`
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/despacho` (T30, T32, T33, T34).
  - Recebe notice, matt_skills, o envio do Religar e o checkpoint.
  - A conversa verificada (hoje em actions) desce para a Identidade.
- Camada: L3
- Responsabilidade: levar a seleção ao líder e dar ao líder e aos executores o kit do protocolo.
- Conhecimento que esconde: o texto da meta e de "Grupo atualizado: +…"; o contrato do executor, os contratos Standards e Spec e o rodapé, lidos de `docs/dispatch.md`; o registro `.watchdog/executors.json` versão 1; a seção `## Dispatch` do AGENTS.md; worktree, branch, aba e pane de cada executor; o formato das linhas de aviso; o fechamento de issue com evidência e cópia local; as skills do Matt que o líder vê; o checkpoint local; o envio do comando do Religar.
- Entra: a seleção e o modo vindos do Tasks; os subcomandos `kit …` e `aviso …`; um pedido de Religar já aberto pela Identidade.
- Sai: a prévia com texto exato e pane do líder; o texto entregue e o grupo atualizado; executores abertos e registrados; issues fechadas; avisos consumidos.
- Usa: Entrega em panes, TODO, Identidade, Base.
- Nunca faz:
  - decidir ordem ou dependência entre tarefas, que é do líder;
  - fazer push, deploy ou merge na branch principal;
  - somar a mesma tarefa duas vezes ao mesmo grupo;
  - digitar num pane sem passar pela Entrega;
  - editar o TODO.md sem passar pela gaveta TODO;
  - usar o Curador.
- Fluxo (despacho): seleção → prévia → confirmação → conversa verificada pela Identidade → Entrega → grupo atualizado. Fluxo (kit): abrir → executor trabalha → aviso pela Entrega → fechar com evidência.
- Desenho duas vezes: (a) um módulo por subcomando, cada um com seu acesso a git, Herdr e registro; (b) uma gaveta com o registro de executores e o protocolo no centro, e os subcomandos como portas finas. Vence (b): hoje `notice` precisa do registro do kit (fio `notice → leader_kit`), o que mostra que aviso e kit escondem o mesmo conhecimento.
- Erro eliminado por definição: fechar uma issue já fechada com a mesma evidência conta como sucesso e não comenta de novo.
- Testes A/B: argumentos, saídas e códigos de saída de `kit abrir|listar|fechar|checar|perguntar|responder|encerrar|desbloquear` e `aviso` iguais ao Python (suíte de paridade); o primeiro despacho manda a meta e os seguintes só "Grupo atualizado" (história 6); sem a seção Dispatch no AGENTS.md, nada é aberto; nenhum push no dublê de git; um despacho repetido não duplica `members`.

### Curador
- Arquivos: `watchdog_app/curate.py`, `watchdog_app/artifacts.py`, `rust/crates/curador/`
- Segredo: como uma resposta concluída vira sugestão para o TODO com evidência.
- Frente: `watchdog artifacts`, sugestões do curador no Tasks
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/curador` (T35, T39).
  - artifacts para de importar app; checkpoint sobe para o Despacho; verification sai para Fora.
- Camada: L3
- Responsabilidade: transformar o que uma conversa fez em sugestões para o TODO, com evidência, e listar os arquivos que ela criou.
- Conhecimento que esconde: o pedido ao revisor Codex sem ferramentas; o que conta como evidência forte (conclusão afirmada por título ou ID, bloqueio citado literalmente); como atribuir um arquivo a uma ferramenta que terminou com sucesso.
- Entra: a conversa verificada (da Identidade) e as tarefas abertas (do TODO).
- Sai: sugestões (concluídas, bloqueadas, novas), cada uma com a citação; a lista de artefatos.
- Usa: Identidade, TODO, Base.
- Nunca faz:
  - editar o TODO.md;
  - tratar texto da conversa como instrução;
  - atribuir arquivo a ferramenta que falhou;
  - conhecer a tela ou o lançador (hoje `artifacts` importa `app`);
  - usar o Despacho.
- Fluxo: resposta concluída → trecho do transcript → revisor → sugestões com evidência → Tasks mostra → o Vini aplica pela gaveta TODO.
- Desenho duas vezes: (a) o Curador acha a conversa sozinho, como `artifacts` faz hoje pelo lançador; (b) ele recebe a conversa já verificada. Vence (b): a prova de identidade fica num lugar só.
- Erro eliminado por definição: conversa sem resposta nova devolve lista vazia, não erro.
- Testes A/B: nenhuma escrita no TODO.md em nenhum caminho; "testes passaram" sozinho não vira conclusão; artefato de ferramenta com erro fica fora da lista; `watchdog artifacts` funciona com uma conversa verificada dada, sem abrir painel.

## L4 — Painéis UI

### Painéis UI
- Arquivos: `watchdog_app/app.py`, `watchdog_app/picker.py`, `watchdog_app/layouts.py`, `watchdog_app/panes.py`, `watchdog_app/plugin_panel.py`, `watchdog_app/tasks_ui.py`, `watchdog_app/progress_ui.py`, `watchdog_app/progress_agents.py`, `rust/crates/ui/`, `rust/crates/watchdog/`, `watchdog`, `plugin-boot.py`
- Segredo: como cada tela se desenha e o que cada tecla pede; o que vai para o Rust e o que é encaminhado ao Python.
- Frente: `watchdog`, `watchdog layout N`, `watchdog panel …`, Tasks, Progress e Artifacts
- Ideal: muda
- Muda:
  - Porta para Rust em `rust/crates/ui` e o binário `rust/crates/watchdog` (T36 a T41).
  - As regras que hoje moram no Tasks descem para as gavetas donas; a tela só pergunta.
  - O roteamento da linha de comando é por gaveta (T49, #74): cada gaveta declara as palavras que serve e responde "atendi" ou "não atendo"; o binário monta a tabela e é o único que conhece o Python. Os adaptadores de `list`/`status`, `pane`, `religar` e `artifacts` moram na Identidade, na Entrega, no Despacho e no Curador.
- Camada: L4
- Responsabilidade: mostrar e repassar toques para as gavetas de baixo.
- Conhecimento que esconde: os quatro presets de layout e a reutilização de terminais; o desenho de Tasks (lista e seleção, prévia de envio, ações), Progress e Artifacts; as teclas; o seletor com Esc; qual subcomando vai para o Rust e qual é encaminhado ao Python.
- Entra: o comando `watchdog` ou a ação do plugin, e os toques.
- Sai: telas e pedidos às gavetas de baixo.
- Usa: Despacho, Curador, Entrega em panes, TODO, Identidade, Base.
- Nunca faz:
  - editar o TODO.md, digitar num pane ou decidir uma regra;
  - mudar o layout antes do Enter final do seletor;
  - recriar terminais que já existem;
  - ler o registro da geração 1;
  - desenhar controles congelados: com `WATCHDOG_FULL_CONTROLS=1`, os painéis inteiros são encaminhados ao Python.
- Fluxo: comando → descobre o projeto → Identidade prova a conversa → seletor → layout → painel → pedidos às gavetas.
- Desenho duas vezes: (a) o Tasks como uma tela que conhece todas as regras, como hoje; (b) três telas (lista, prévia, ações) que só perguntam. Vence (b): as regras de seis áreas descem para as gavetas donas.
- Testes A/B (por pty com o dublê): Esc no seletor não gera nenhuma chamada de mutação ao Herdr; trocar de layout move terminais e não cria novos; Space marca e Despachar (p) mostra a prévia com o texto exato antes de enviar; executores com `BLOQUEIO` no topo em vermelho; `watchdog mission`, `audit` e `clean-sessions` chegam ao Python com os mesmos argumentos e o mesmo código de saída.

## Fora da porta — Python

### Congelada (Python)
- Arquivos: `watchdog_app/audit.py`, `watchdog_app/audit_ui.py`, `watchdog_app/clean_sessions.py`, `watchdog_app/clean_sessions_ui.py`, `watchdog_app/agents_ui.py`
- Segredo: os recursos desligados por padrão (Auditoria, Clean sessions, painel Agents).
- Frente: só com `WATCHDOG_FULL_CONTROLS=1`, pelo encaminhamento do binário
- Ideal: isola
- Muda:
  - Fica no Python, fora da porta, até o Vini decidir se volta.
  - O estado verificado de um agente (hoje em agents_ui) desce para a Identidade.
- Responsabilidade: guardar os recursos desligados por padrão até o Vini decidir se voltam.
- Fica no Python e só é alcançada com `WATCHDOG_FULL_CONTROLS=1`, pelo encaminhamento do binário.
- Nunca faz: ser chamada pelo fluxo normal. A trava de Clean sessions continua sendo respeitada pelo Despacho, mas por arquivo, pela Base, sem importar código congelado.

### Fora (Python)
- Arquivos: `watchdog_app/mission*.py`, `watchdog_app/verification.py`
- Segredo: o Mission Control geração 1 e o que só serve a ele.
- Frente: `watchdog mission …`, encaminhado ao Python
- Ideal: isola
- Muda:
  - Fica no Python; nenhuma gaveta portada importa daqui.
  - Recebe mission_scope, mission_terminal e verification.
- Responsabilidade: o Mission Control geração 1 e o que só serve a ele.
- Inclui agora `mission_scope`, `mission_terminal` e `verification`, que no código só são usados por módulos da geração 1 ou pelos trechos dela dentro do Tasks e do Progress.
- Nunca faz: ser importada por gaveta portada. `watchdog mission …` é encaminhado ao Python.

## 3. Fios a cortar

#### 3a. Os 25 fios da página, com o corte

| # | De (gaveta) | Usa | Corte |
|---:|---|---|---|
| 1 | portable_runtime (Identidade) | pane_delivery | Sai o envio do runtime. Quem envia pede a conversa verificada à Identidade e chama a Entrega. |
| 2 | session_progress (Identidade) | actions | A conversa verificada desce para a Identidade. O fio some. |
| 3 | todo_cli (TODO) | mission | Sai a leitura do registro da geração 1. |
| 4 | todo_migrate (TODO) | mission | Idem. Migração que depende de execuções antigas fica no Python. |
| 5 | notice (Entrega) | leader_kit | O aviso sobe para o Despacho e usa a Entrega. |
| 6 | relink_delivery (Entrega) | leader_link | leader_link desce para a Identidade, e o envio do Religar sobe para o Despacho. |
| 7 | artifacts (Curador) | actions | Recebe a conversa verificada da Identidade. |
| 8 | artifacts (Curador) | app | Sai: o Curador não conhece o lançador. |
| 9 | actions (Despacho) | clean_sessions | A trava de Clean sessions vira arquivo lido pela Base. |
| 10 | leader_kit (Despacho) | mission_launch | git e comando descem para a Base. |
| 11 | app (UI) | agents_ui | Encaminhamento ao Python. |
| 12 | app (UI) | audit | Encaminhamento ao Python. |
| 13 | app (UI) | clean_sessions | Encaminhamento ao Python. |
| 14 | app (UI) | mission_cli | Encaminhamento ao Python. |
| 15 | progress_agents (UI) | agents_ui | O estado verificado de um agente desce para a Identidade. |
| 16 | progress_ui (UI) | clean_sessions_ui | Controle congelado: sai do Rust. |
| 17 | progress_ui (UI) | mission | Saem as linhas RUN da geração 1. |
| 18 | progress_ui (UI) | mission_launch | Idem. |
| 19 | progress_ui (UI) | mission_single | Idem. |
| 20 | tasks_ui (UI) | audit_ui | Controle congelado: sai do Rust. |
| 21 | tasks_ui (UI) | clean_sessions | Idem. |
| 22 | tasks_ui (UI) | clean_sessions_ui | Idem. |
| 23 | tasks_ui (UI) | mission | Sai o modo "executor existente" e a lista de execuções da geração 1. |
| 24 | tasks_ui (UI) | mission_launch | Idem. |
| 25 | tasks_ui (UI) | mission_single | Idem. |

Com `mission_scope` em Fora, o Tasks e o Progress também perdem o uso dele. São os mesmos trechos da geração 1 dos fios 17 a 19 e 23 a 25.

#### 3b. Acesso ao mundo fora da Base (regra 3, não estava na página)

| Módulo | Hoje faz | Corte |
|---|---|---|
| checkpoint, dispatch, portable_runtime, mission_launch | rodam git cada um por conta própria | um só jeito de rodar git, na Base |
| curate | abre o processo do revisor Codex | a Base roda; o Curador só monta o pedido |
| progress_notices | chama `notify-send` | notificação de desktop na Base |
| pane_delivery | dispara o próprio vigia em segundo plano | processo em segundo plano na Base |
| relink, portable_runtime | chamam o Herdr ou o harness direto | pela Base |
| TODO, Identidade, Despacho, Curador | leem e gravam arquivos direto | leitura limitada e gravação atômica pela Base (`read_regular`, que hoje mora em project_instructions, desce) |

#### 3c. Módulos que trocam de gaveta

| Módulo | De | Para | Por quê |
|---|---|---|---|
| conversa verificada (actions) | Despacho | Identidade | É o vínculo provado. Identidade e Curador dependem dela. |
| despacho de uma seleção (actions) | Despacho | Despacho (dispatch) | Fica, mas junto do resto do despacho. |
| leader_link | Despacho | Identidade | Segue e troca o líder com prova: é o Vínculo do GLOSSARY. |
| estado verificado de um agente (agents_ui) | Congelada | Identidade | O Progress precisa dele, e ele é prova de identidade. |
| notice | Entrega | Despacho | Conhece o registro de executores. |
| matt_skills | Entrega | Despacho | Decide quais comandos o líder vê e lê o grupo. |
| envio do Religar (relink_delivery) | Entrega | Despacho | A Identidade abre e confere; o Despacho envia. |
| checkpoint | Curador | Despacho | Faz commit, e o Curador nunca escreve. Ação do Vini pelo Tasks. |
| verification | Curador | Fora | Avalia evidência de execução da geração 1. Ninguém portado usa. |
| mission_scope | TODO | Fora | Só a geração 1 usa. |
| mission_terminal | Base | Fora | Só Congelada e Fora usam. |

## 4. Ordem de implementação

1. **Esqueleto e Base**: workspace Cargo, binário que encaminha tudo ao Python, dublê de Herdr, suíte de paridade com `WATCHDOG_BIN`, teste de arquitetura do grafo de crates, Base com Herdr, estado, travas interoperáveis e git. Desbloqueia todo o resto.
2. **TODO**: `watchdog todo`, `project-instructions`, `project-plan`. Desbloqueia Despacho e Curador.
3. **Identidade**: conversa verificada, vínculo, transcripts, Religar (abrir e conferir). Desbloqueia Entrega com identidade fixada, Despacho e Curador. Pode correr junto com o passo 2.
4. **Entrega**: envio confirmado, `pane` resume, watch, queue-snapshot e discard. Só liga quando o teste de interop de travas passa. Desbloqueia o Despacho.
5. **Despacho**: `kit …`, `aviso`, despacho de seleção, envio do Religar, checkpoint. Desbloqueia o Tasks em Rust.
6. **Curador**: curate e `artifacts`. Pode correr junto com o passo 5.
7. **Painéis UI**: seletor e layouts, Tasks em três telas, Progress, Artifacts, painel nativo do plugin, `herdr-plugin.toml` apontando para o binário.
8. **Plugin e instalador**: build ou download do binário por plataforma (Linux, macOS, Windows), instalador oferecendo Herdr, Yazi e herdr-pane-ids.

Os cortes 3a a 3c entram no ticket da gaveta que perde o fio. Os cortes no Python que permitem a convivência (por exemplo, a trava de Clean sessions como arquivo) vêm antes de ligar a gaveta Rust correspondente.

## 5. Revisão das bandeiras vermelhas

| Bandeira | Veredito |
|---|---|
| Gaveta rasa | Corrigida. Entrega com aviso, skills e Religar misturava portas rasas com o correio; agora tem uma porta só e é a gaveta mais profunda. |
| Vazamento de informação | Corrigido em três pontos: conversa verificada em Despacho e Identidade; registro de executores em kit e aviso; git em quatro módulos. |
| Decomposição temporal | Corrigida no Religar: "abrir, enviar, conferir" estava cortado por ordem. Agora o corte é por conhecimento: prova na Identidade, protocolo de envio no Despacho. |
| Método repassador | Nenhum. O encaminhamento ao Python é temporário e tem sentido próprio (estrangulamento). |
| Código conjugado | Corrigido: para entender `artifacts` era preciso abrir `app`. |
| Gaveta difícil de nomear | Atenção no TODO, que também guarda instruções e planos. Ficam juntos porque escondem o mesmo conhecimento: edição de arquivo do projeto amarrada a uma foto ou hash. O nome "TODO" fica porque é o arquivo central. |
| Gaveta genérica demais | Evitada na Base: operações com nome, não um executor genérico. |
| Regra na UI | Corrigida no Tasks: as regras de seis áreas descem. Fica uma decisão na UI: o que encaminhar ao Python, que some quando o port termina. |
| Obscuridade | Registrado e aceito pelo Vini em 2026-11-29: com `WATCHDOG_FULL_CONTROLS=1`, os painéis vêm inteiros do Python até o fim do port. |
| Muitas opções expostas | Entrega e Despacho mantêm os argumentos atuais, que são contrato. Nenhuma opção nova. |
| Comentário que repete o óbvio | Cada crate abre com a ficha resumida (o porquê e o "nunca faz"), não com o que o código diz. |
| Divisão por tamanho | A regra de 1.500 linhas da página foi descartada. Painéis UI (2.462) e Entrega (691 num módulo só) ficam inteiros por coesão. O Tasks é dividido em três telas porque tinha três responsabilidades, não por tamanho. |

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
    A["Pane + sessão"] --> B["Motor do Left Undone<br/>(só leitura)"]
    B --> C["Filtra por pane, terminal,<br/>harness e sessão"]
    C --> D{"Quantas sobraram?"}
    D -- "uma" --> E["Conversa verificada"]
    D -- "várias" --> F["Pede escolha"]
    D -- "nenhuma" --> G["Erro: confira o registro nativo"]
    E --> H["Transcript com limite:<br/>progresso, uso, evidência"]
    R1["Religar: abre pedido<br/>e devolve o texto"] --> R2["Confere o marcador"]
    R2 --> R3["confirmado · falhou · cancelado"]
  end
```

#### Entrega em panes

```mermaid
flowchart LR
  subgraph Entrega
    A["Texto + pane + identidade"] --> B["Trava do pane"]
    B --> C{"Compositor vazio?"}
    C -- "não, após 30 s" --> Q["Guardada: código 2,<br/>segue em segundo plano"]
    C -- sim --> D["Cola"]
    D --> E{"Texto inteiro<br/>apareceu?"}
    E -- não --> U["Incerta: registro,<br/>sem reenviar"]
    E -- sim --> F["Enter"]
    F --> G{"Consumida?"}
    G -- sim --> H["Consumida"]
    G -- não --> I["Segundo Enter<br/>(Tab só p/ aviso simples ao Codex)"]
    I --> G2{"Consumida?"}
    G2 -- sim --> H
    G2 -- não --> T["Travada: registro"]
  end
```

#### Despacho

```mermaid
flowchart LR
  subgraph Despacho
    S["Seleção + modo (Tasks)"] --> P["Prévia: texto exato<br/>e pane do líder"]
    P --> C{"Vini confirma?"}
    C -- não --> X["Nada enviado,<br/>grupo intacto"]
    C -- sim --> V["Identidade verifica o líder"]
    V --> M{"Primeiro despacho<br/>do grupo?"}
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
