---
number: 49
title: "Spec: Port do Watchdog para Rust em rack de gavetas"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/49
blocked_by: []
updated: 2026-11-29
---

## Problem Statement

O Watchdog cresceu rápido. Hoje são cerca de 13,8 mil linhas de Python em 64 módulos. O Vini não é programador e quer conseguir estudar e dirigir o próprio código, mas o código não tem fronteiras que ele consiga enxergar:

- Duas gerações de coordenação convivem. O Mission Control antigo (módulos `mission_*`, cerca de 3,8 mil linhas) tem time fixo, fila nativa do Codex e Gossip legado. Ele está desligado por padrão, mas as telas do caminho normal ainda importam dele.
- A tela Tasks virou uma gaveta que engoliu as outras: 1.095 linhas usando 17 módulos de 6 áreas diferentes.
- Há ciclos e setas para cima. A tela de Artifacts importa o lançador. A entrega de avisos importa o kit do líder. O kit do líder busca utilitários de git dentro do Mission Control antigo.
- Ao todo são 25 dependências que quebram a regra "cada parte só usa as de baixo". Toda mudança corre o risco de mexer em algo distante, e um agente novo não sabe onde cada decisão mora.
- O Vini quer o Watchdog em Rust, como o The Drawer, mas uma tradução linha a linha carregaria os ciclos junto.

## Solution

O Watchdog é reescrito em Rust, organizado num **rack de gavetas**: seis gavetas em camadas, e cada gaveta só usa as de baixo. Só a geração atual vai para Rust, que é o **despacho** pelo kit do líder, orientado a prompt. O Mission Control antigo e os recursos desligados por padrão ficam no Python.

Do ponto de vista do Vini, nada muda no uso: os mesmos comandos `watchdog`, os mesmos layouts, os mesmos painéis Tasks, Progress e Artifacts, os mesmos textos entregues ao **líder** e aos **executores**. O que muda:

- Cada gaveta tem uma responsabilidade, uma ficha ("o que entra, o que sai, o que nunca faz") e um diagrama de blocos que o Vini consegue ler sem saber código.
- O Cargo impede fisicamente uma gaveta de usar outra acima dela, então o emaranhado não volta.
- O port é feito de baixo para cima. Python e Rust convivem durante a migração, usando os mesmos arquivos de estado e as mesmas travas por pane. O Vini nunca fica sem Watchdog funcionando.

O rack, de cima para baixo:

| Camada | Gaveta | Responsabilidade |
|---|---|---|
| L4 | Painéis UI | Mostrar e receber toques. Monta layouts no Herdr e desenha Tasks, Progress e Artifacts. |
| L3 | Despacho | Levar a seleção ao líder e dar ao líder o kit (abrir executor, aviso, fechar issue). |
| L3 | Curador | Revisar o que a sessão fez e propor mudanças no TODO, sempre com evidência. Listar artefatos. |
| L2 | Entrega em panes | Digitar uma mensagem no pane de outro agente sem atropelar rascunho, e confirmar o consumo. |
| L1 | TODO | Ler e editar o TODO.md a partir de uma foto recente. Manter o grupo. |
| L1 | Identidade | Dizer qual conversa está em qual pane, de qual conta, com prova. Religar. |
| L0 | Base | Falar com o mundo: Herdr, arquivos de estado, git, sistema operacional. |
| — | Congelada (Python) | Auditoria, Clean sessions, painel Agents. Desligados por padrão. |
| — | Fora (Python) | Mission Control geração 1 (`mission_*`). |

## User Stories

1. Como Vini, quero continuar abrindo o Watchdog com `watchdog` e `watchdog layout N`, para que o port não mude meu jeito de trabalhar.
2. Como Vini, quero que os quatro layouts continuem reaproveitando terminais em vez de reiniciá-los, para que nenhuma sessão em andamento seja perdida.
3. Como Vini, quero que Esc no seletor continue cancelando antes de qualquer mudança no layout, para que eu possa explorar sem medo.
4. Como Vini, quero que o Tasks continue mostrando as tarefas do TODO.md e a seleção com Space, para que eu marque tarefas como hoje.
5. Como Vini, quero que Despachar (p) e Implementar aqui (h) mostrem a prévia com o texto exato e o pane do líder antes de enviar, para que eu saiba o que vai acontecer.
6. Como Vini, quero que o primeiro despacho mande a meta e os seguintes só somem tarefas ao grupo, para que o líder não troque de objetivo no meio.
7. Como Vini, quero que o Verify Leader (v) continue montando o pedido de verificação e reconfirmando a identidade da sessão, para que o pedido nunca caia em outra conversa.
8. Como Vini, quero que o Progress continue mostrando a barra do grupo, a barra do projeto e a seção AGENTES, para que eu veja quem faz o quê e onde.
9. Como Vini, quero que executores com `BLOQUEIO` continuem aparecendo em vermelho no topo, e os que estão na fila com bolinha amarela, para que eu saiba onde agir.
10. Como Vini, quero que o botão Unblock do Progress continue mandando ao líder o pedido de destravar, para que eu não precise digitar comandos.
11. Como Vini, quero que o Artifacts continue listando os arquivos criados por ferramentas bem-sucedidas da conversa vinculada, para que eu ache o que foi produzido.
12. Como Vini, quero que o curador continue propondo mudanças no TODO com evidência e nunca as aplique sozinho, para que o TODO.md siga sendo a autoridade.
13. Como Vini, quero ler a ficha e o diagrama de cada gaveta, para que eu consiga estudar e dirigir o código sem ler Rust.
14. Como Vini, quero que o Python e o Rust funcionem ao mesmo tempo durante a migração, para que eu possa usar o Watchdog todo dia enquanto o port anda.
15. Como Vini, quero que os recursos congelados continuem disponíveis com `WATCHDOG_FULL_CONTROLS=1`, para que eu decida depois se eles voltam.
16. Como Vini, quero que o port não mexa no estado do Left Undone, para que meus dois apps continuem convivendo.
17. Como Vini, quero que o plugin do Herdr continue instalando e abrindo as mesmas ações e painéis em Linux, macOS e Windows, para que o Watchdog siga portátil.
18. Como Vini, quero que o instalador continue oferecendo Herdr, Yazi e herdr-pane-ids, para que uma máquina nova fique pronta como hoje.
19. Como líder, quero que `watchdog kit abrir` continue criando worktree, branch, aba e pane e entregando o contrato com o pane próprio e o pane do líder, para que o protocolo do `docs/dispatch.md` siga válido sem reescrita.
20. Como líder, quero que `kit listar`, `kit fechar`, `kit perguntar`, `kit responder`, `kit encerrar` e `kit desbloquear` mantenham argumentos, saídas e códigos de saída, para que minhas instruções atuais continuem funcionando.
21. Como líder, quero que o registro `.watchdog/executors.json` versão 1 continue igual, para que o Progress do Python e o do Rust leiam a mesma coisa.
22. Como executor, quero que `watchdog aviso … pronto|BLOQUEIO` continue esperando o compositor vazio, conferindo o texto inteiro, dando Enter e confirmando o consumo, para que meu aviso nunca se misture com outra mensagem.
23. Como executor, quero que um aviso guardado após 30 segundos continue saindo com código 2 e seguindo em segundo plano, para que eu não precise reenviar.
24. Como executor, quero que uma entrega incerta nunca seja reenviada às cegas, para que o líder nunca receba duas cópias.
25. Como líder, quero que as travas por pane em `$XDG_STATE_HOME/herdr-watchdog/pane-locks` sejam respeitadas igualmente pelo Python e pelo Rust, para que um aviso do Rust e um despacho do Python nunca colem ao mesmo tempo.
26. Como líder, quero que `resume`, `reconcile`, `queue-snapshot`, `resolve-queue` e `recover-notice` continuem existindo com o mesmo comportamento, para que eu consiga destravar uma fila travada.
27. Como líder, quero que o Religar continue reconectando uma conversa que mudou de pane, com prova por marcador, para que o vínculo siga o líder.
28. Como líder, quero que o vínculo nunca adivinhe uma sessão por foco ou pasta, para que o painel nunca fale com a conversa errada.
29. Como agente que mantém o Watchdog, quero que cada gaveta seja um crate separado com dependências só para baixo, para que eu não consiga criar um ciclo nem uma seta para cima.
30. Como agente que mantém o Watchdog, quero que a lista "nunca faz" de cada gaveta vire testes, para que a fronteira seja verificada e não só escrita.
31. Como agente que mantém o Watchdog, quero que só a Base fale com Herdr, disco, git e processos, para que exista um único dublê de Herdr nos testes.
32. Como agente que mantém o Watchdog, quero que o Tasks seja dividido em lista, prévia de envio e ações, para que nenhuma tela volte a concentrar regras de seis áreas.

## Implementation Decisions

- **Workspace Cargo com um crate por gaveta**: `base`, `todo`, `identidade`, `entrega`, `despacho`, `curador`, `ui`, mais o binário `watchdog`. O Cargo não permite ciclo entre crates. Um teste de arquitetura confere também que gavetas da mesma camada não se usam (TODO não usa Identidade; Despacho não usa Curador).
- **A gaveta chamada antes de "Orquestração" passa a se chamar Despacho**, para seguir o GLOSSARY.md, que pede para evitar "orquestrador".
- **Escopo do port**: só a geração atual. Ficam no Python a geração 1 do Mission Control (`mission`, `mission_native`, `mission_launch`, `mission_handoff`, `mission_transport`, `mission_identity`, `mission_plan`, `mission_single`, `mission_cli`, `mission_broker`, `mission_fresh`, `mission_maintenance`, `mission_merge`) e a gaveta Congelada (Auditoria, Clean sessions, painel Agents e as telas deles).
- **Convivência por estrangulamento**: o binário Rust `watchdog` atende os subcomandos já portados e encaminha os demais ao Python atual, com os mesmos argumentos, ambiente e código de saída. Cada gaveta portada tira subcomandos do encaminhamento. Com `WATCHDOG_FULL_CONTROLS=1`, os controles congelados continuam vindo do Python.
- **Ordem do port, de baixo para cima**: Base → TODO e Identidade → Entrega → Despacho e Curador → Painéis UI. Uma gaveta só é ligada no binário quando a suíte de paridade dela passa.
- **Formatos em disco são contrato e não mudam**: gramática do TODO.md (todo_format versionado), JSON do grupo (`members`, `modes`, base anotada), `.watchdog/executors.json` versão 1, `.watchdog/run/<data>/`, registros `*.pending.json`, `*.queued.*.json`, `*.stalled.json`, `*.reconciled.*.json`, e o estado do Watchdog em `WATCHDOG_STATE_DIR`. Python e Rust leem e gravam os mesmos arquivos durante a migração.
- **Travas por pane interoperáveis**: o Rust usa o mesmo arquivo de trava e a mesma semântica do Python em `$XDG_STATE_HOME/herdr-watchdog/pane-locks`. Isso é pré-requisito para a Entrega rodar em Rust enquanto qualquer escritor Python ainda existir.
- **Textos entregues a agentes são contrato**: o contrato do executor, os contratos-modelo Standards e Spec, o rodapé comum, as linhas de aviso (`[Tn · painel X] Tn pronto: …`, `BLOQUEIO: …`), o texto da meta e "Grupo atualizado: +…". Eles continuam vindo do `docs/dispatch.md` e saem iguais, porque os líderes já seguem esse protocolo.
- **Base**: é a única gaveta que executa o Herdr (CLI ou socket), git, `gh` e processos, e a única que lê o ambiente do SO. Mutação do Herdr com resultado incerto nunca é repetida. Os utilitários `git`, `command` e `boot_id`, que hoje moram na geração 1, descem para cá.
- **TODO**: o TODO.md é a autoridade. Toda edição parte de um snapshot e é recusada se o arquivo mudou. Migrações são explícitas. A leitura do `RunStore` da geração 1 por `todo_cli` e `todo_migrate` sai.
- **Identidade**: o vínculo é provado por pane, terminal, harness e sessão nativa, lendo o motor de identidade do Left Undone só para leitura. Transcripts são lidos com limite e nunca executados. O Religar usa marcador persistido. `portable_runtime` deixa de chamar a Entrega, e `session_progress` deixa de chamar o Despacho.
- **Entrega**: mantém a máquina de estados atual: trava → espera compositor vazio → cola → confere materialização → Enter → confere consumo. Em falha, vai para incerto, fila ou travada. O segundo Enter vira Tab só para aviso simples ao Codex ocupado, nunca para `/…` ou `$…`. A Entrega não conhece o kit. As setas `notice → leader_kit` e `relink_delivery → leader_link` são invertidas: quem chama a Entrega é o Despacho.
- **Despacho**: `kit abrir`, `listar`, `fechar`, `checar`, `perguntar`, `responder`, `encerrar`, `desbloquear` e `aviso` mantêm argumentos e saídas. Os papéis (líder, executor, revisores Standards e Spec) continuam fixos nesta versão. A leitura de papéis declarativos no estilo agent-graph é um spec separado.
- **Curador**: nunca edita o TODO.md. `artifacts` deixa de importar o lançador e as ações: recebe a conversa verificada pela Identidade e devolve a lista.
- **Painéis UI**: TUI com ratatui e crossterm no lugar de curses. O Tasks é dividido em três telas (lista e seleção; prévia de envio; ações), e todas as regras ficam nas gavetas de baixo. As leituras do `RunStore` da geração 1 por Tasks e Progress saem. O seletor e os layouts mantêm o comportamento de Esc e a reutilização de terminais.
- **Plugin e instalação**: `herdr-plugin.toml` passa a apontar ações e painéis para o binário. O build do plugin compila ou baixa o binário da plataforma. Linux, macOS e Windows continuam suportados.
- **Os 25 fios a cortar** estão listados, gaveta por gaveta, na página do rack. Cada um vira um item de aceite do ticket da gaveta correspondente.

## Testing Decisions

- **Uma costura só: o CLI `watchdog` mais um dublê do Herdr.** Os testes chamam o executável como caixa preta, com um Herdr dublê no PATH (ou no socket) que registra as chamadas e simula panes, compositor, rascunho humano, consumo e identidade. Nenhum teste chama função interna de uma gaveta.
- **Suíte de paridade**: a mesma suíte roda com `WATCHDOG_BIN` apontando para o Python atual e para o binário Rust. Uma gaveta só é ligada quando as duas execuções produzem as mesmas saídas, códigos de saída, arquivos de estado e chamadas ao Herdr dublê.
- **Bom teste**: testa comportamento observável (o que o CLI imprime, o que grava no disco, o que manda ao Herdr), nunca detalhe de implementação. Cada item "nunca faz" das fichas vira pelo menos um teste. Testes que fixam comportamento citam a linha da spec ou do `docs/dispatch.md` que o exige, conforme o AGENTS.md.
- **Painéis**: testados pela mesma costura, rodando o painel num pty com o Herdr dublê e conferindo a tela renderizada e as chamadas resultantes.
- **Interop de travas**: um teste segura a trava de um pane com o Python e confirma que o Rust espera, e o mesmo no sentido inverso.
- **Arquitetura**: um teste lê o grafo de crates e falha se houver dependência entre gavetas da mesma camada ou de uma gaveta para cima.
- **Prior art**: `tests/test_cli.py` (subprocess sobre o `watchdog`), os dublês de Herdr em `tests/test_relink_delivery.py`, `tests/test_actions.py` e `tests/test_progress_board.py`, e o teste por pty em `tests/test_tasks_relink_pty.py`. A suíte Python atual continua rodando nos dois modos (`env -u WATCHDOG_FULL_CONTROLS` e `WATCHDOG_FULL_CONTROLS=1`) enquanto o Python existir.

## Out of Scope

- Portar o Mission Control geração 1 (`mission_*`) para Rust.
- Portar a gaveta Congelada (Auditoria, Clean sessions, painel Agents). A volta de cada uma é decisão do Vini.
- Papéis declarativos no estilo agent-graph (nós, edges, boundaries em `.agent-graph/`) na gaveta Despacho. Vai para um spec separado.
- Transporte via agent-gossip.
- Mudar o protocolo do `docs/dispatch.md`, os textos entregues a agentes ou os formatos em disco.
- Mudanças no Left Undone, no herdr-pane-ids ou no The Drawer.
- Push, deploy e merge para a branch principal, que continuam sendo porta única do Vini.
- Apagar o Python legado. Isso só acontece depois que todas as gavetas estiverem em Rust, e por decisão do Vini.

## Further Notes

- O rack, as fichas, os diagramas de blocos e os 25 fios a cortar estão na página "Rack do Watchdog" (artefato do Vini no claude.ai), gerada a partir do `main` em 132d7ba. As contagens: 8.325 linhas vão para Rust, 5.434 ficam no Python.
- A skill `/spec-to-drawers` descreve o método usado para chegar ao rack (camadas + princípios do Ousterhout). Ela deve ser usada para as fichas detalhadas de cada gaveta antes do `/to-tickets`.
- Quando uma gaveta tem mais de 1.500 linhas, isso não é motivo para dividi-la. Só se divide por conhecimento vazado ou por duas responsabilidades sem relação.
