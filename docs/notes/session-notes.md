# Notas da madrugada · 03→04/12

Legenda: 🟢 feito · 🟡 rodando · 🔴 precisa de você

## 🟢 23:07 · Leva T39 + T40 (Spec49)
Dois executores Codex no ar. Os contratos travaram no
compositor; destravei com um *Enter* em cada e seguiram.

## 🟢 23:30 · T59 (#86) · ticket do ledger
Ticket novo: executor e líder gravam cada tarefa no
histórico, com `projeto · ticket · worktree` no texto.

## 🟢 23:40 · T40 e T39 integrados no drawers
Painel Artifacts, plugin e ações do Tasks agora em Rust.
Issues #63 e #64 fechadas com evidência.

## 🟢 00:10 · Primeira bateria: 4 falhas eram minhas
Um teste ficou velho com o commit de ontem (setup).
Corrigi; a outra falha é a colisão já na Triagem.

## 🟢 00:15 · PC do Office na bateria
Suíte Python lá, Rust aqui: 16 min em vez de ~20.
Cópia por git bundle, sem push.

## 🟢 00:17 · T41 (#65) integrado, issue segue aberta
Linux e macOS OK. Windows: 51 erros de APIs só de Unix;
lista em .watchdog/run/2026-12-03/T41-windows-blocker.md

## 🟢 00:30 · T59 integrado; ledger ligado aqui
AGENTS.md já tem a linha "Registro de tarefas".
Issue #86 fechada. Tudo em commit local a7b2aba.

## 🟢 00:58 · Bateria completa limpa aqui
1123 testes Python OK, zero falhas. No Office um teste
falha até antes da leva: é o ambiente de lá, não código.

## 🔴 Pra você amanhã de manhã
- Windows: abrir ticket para portar as APIs Unix
  (item na Triagem) ou adiar? #65 espera isso.
- Triagem cresceu: 3 bugs de entrega, prefixo do
  ledger ("drawers" no lugar do projeto), Windows.
- Nada saiu da máquina: push para nas/GitHub e o
  merge drawers→main continuam com você.
- Painéis velhos dos executores ainda abertos
  (wA:p1Q, p1R, p1S, p1T): /watchdog-cleanup.

## 🧭 O que eu faria em seguida
1. Bug do contrato travado no compositor (Triagem):
   aconteceu em 4 de 4 aberturas hoje. É o maior atrito.
2. Colisão das suítes (fc9a6a01): gerou 2 falsos
   alarmes na bateria. Corrigir antes da próxima leva.
3. Prefixo do ledger com o nome do projeto: pequeno.
4. Merge drawers→main: tira o watchdog-dev dos
   outros projetos.

## 🧭 08:49 · Próxima sessão (handoff salvo)
1. Merge drawers→main local; você testa na main.
2. Com seu ok: push main e drawers para nas e GitHub.
3. Worktree nova a partir da main para os bugs,
   começando pelo contrato travado no compositor.

## 🟢 Manhã 04/12 · main virou o Watchdog principal

### Repositório (local, sem push)
- 🟢 main avançou até drawers: as duas em 42f98e4
- 🟢 issues #36 e #37 copiadas do legado
  para docs/issues/
- 🟢 trabalho que só existia no legado salvo
  em 6 branches archive/*

### Instalação (agora da main, em 01-projects)
- 🟢 launcher ~/.local/bin/watchdog → main
- 🟢 plugin do herdr → main
- 🟢 skill religar (~/.codex/skills) → main
- 🟢 .watchdog-runtime e binário Rust criados na main
- 🟢 watchdog-dev usa o Python da main
- 🟢 backup do que era antigo no scratchpad
  (legacy-install-backup)

### Painéis trocados para a main (15)
- 🟢 w1 git-todo: tasks, progress
- 🟢 w3 tropicdesk: tasks, progress
- 🟢 w7 gitea: tasks, progress
- 🟢 w8 the-drawer: tasks, progress
- 🟢 wG tropic-labs: tasks, progress
- 🟢 wR herdr-master: tasks, progress
- 🟢 wY workflow-tracker: tasks, progress, artifacts

### Painéis que ficaram na dev (🟡 = mantido de propósito)
- 🟡 wA drawers: tasks, progress
  (só o Python passou a ser o da main)

### Outros
- 🟢 shell w2:pB saiu da pasta legada
- 🟢 nada roda mais do clone legado

## 🟢 Triagem atualizada (já na main, 98e8c9a)

### Selo no título do Tasks
- 🟢 `main ✓` verde: igual à ponta da branch
- 🟢 `main ↓3` / `dev ↓12` amarelo: commits atrás
- 🟢 sem hash; worktree segue na 2ª linha

### Sugestões para o Tasks e o Progress
- 🟢 Tasks abre, atualiza e fecha os painéis,
  na mesma versão dele
- 🟢 Progress continua lendo TODO e agentes
  direto (fica atual mesmo com prévia aberta)
- 🟢 executores avisam o líder direto,
  mesmo com o Tasks fechado
- 🟢 Mission Control futuro: mesmo projeto e
  pane do líder, mesmas leituras do Watchdog
- 🟢 1º passo: Tasks mostra "Progress fechado"
  ou "Progress em outra versão"
- 🟢 depois: atualizar reabre o Progress
  na versão do Tasks

### Atualizar um de teste, depois os outros
- 🟢 item na Triagem, sem mudança

## 🟢 Tarde 04/12 · Session Notes e T60

### Notas
- 🟢 notas agora em docs/notes/session-notes.md
  (versionadas, vão no push)
- 🟢 AGENTS.md tem a seção "Session Notes":
  o líder lê no começo de cada sessão

### T60 (#87) · setup cria as Session Notes
- 🟢 watchdog setup cria o arquivo e a seção
  do AGENTS.md nos outros projetos
- 🟢 testes do ticket, Rust e 5 arquivos de
  controles completos OK; issue #87 fechada
- 🟡 suíte completa: 21 falhas, todas do binário
  Rust velho ("templates changed"); depois de
  recompilar, a classe passou (21 testes)
- 🟢 binários da main e da dev recompilados
- 🟢 skill /watchdog-setup agora é link para a main
  (backup das cópias de teste no scratchpad)

### Achado: /watchdog-cleanup dependia do legado
- 🟢 worktree tab-cleanup recriada em 01-projects;
  skill reapontada, funcionando
- 🟢 Triagem: levar o painel tab-cleanup para a main

### Triagem (já na main)
- 🟢 botão no Tasks para abrir as Session Notes

## 🟢 Push da main
- 🟢 main b5aa3d4 no GitHub e no NAS
- 🟢 legado em ~/Projects fica (decisão do Vini)

## 🟢 Triagem aceita · 5 tickets em Próximo
- 🟢 T61 (#88) selo main/dev no título do Tasks
- 🟢 T62 (#89) Tasks avisa Progress fechado ou
  em outra versão (depois do T61)
- 🟢 T63 (#90) atualizar um de teste, depois
  promover (depois do T61 e T62)
- 🟢 T64 (#91) tecla no Tasks abre as Session Notes
- 🟢 T65 (#92) levar o tab-cleanup para a main

## 🟢 Tarde 04/12 · long run T61–T66
- 🟢 push da main 257d632 no GitHub e no NAS
- 🟢 critérios de T61–T66 aceitos pelo Vini
- 🟢 Windows (T41): Vini não testa agora
- 🟢 bug dos BLOQUEADOS: tela corrigida à mão
  (6 registros); correção no código é o T66 (#93)
- 🟡 T61 (#88) worker Codex em w2:pK
- 🟡 T65 (#92) worker Codex em w2:pM
  (fica em Python, ficha nova no DRAWERS.md)
- 🟡 T66 (#93) worker Codex em w2:pN
- 🟡 depois: T62 + T64, e por fim T63

## 🟢 Leva T61 T65 T66 integrada (dev 160c978)
- 🟢 T61 (#88) selo main ✓ / main ↓N / dev
- 🟢 T65 (#92) tab-cleanup e /watchdog-cleanup
  na dev; chega à main instalada no merge
- 🟢 T66 (#93) fim dos falsos BLOQUEADOS;
  fechou também #85 e #35
- 🟢 testes da integração: Rust OK,
  1150 testes Python OK, 5 suítes full OK
- 🟢 T66 visto ao vivo: T62 e T64 abriram e
  ficaram `ready` sem mexer no registro
- 🟡 achado: DRAWERS.md cita
  tests/test_notice_recovery.py, que não
  existe (item em Próximo)

## 🟢 Triagem T61–T66 inteira na dev
- 🟢 T64 (#91) tecla no Tasks abre as
  Session Notes no nvim
- 🟢 T62 (#89) "Progress fechado" /
  "Progress em outra versão"; voltou uma vez
  (gravava no estado e quebrava o teste
  read-only do Progress); agora usa
  XDG_RUNTIME_DIR
- 🟢 T63 (#90) Versões (V no Tasks e
  `watchdog versions`): testar num workspace,
  depois PROMOVER; uso em
  docs/panel-versions.md
- 🟢 testes da integração: Rust OK,
  1172 testes Python OK, 5 suítes full OK
- 🟡 painéis abertos antes do registro de
  presença mostram `?` até reiniciar
- 🟡 achado: a ficha do Painéis UI não manda
  rodar o teste read-only do Progress
  (item em Próximo)

## 🟢 Manhã 07/12 · performance e Left Undone

### Feito
- 🟢 workspaces renomeados: w2 → herdr-watchdog
  (era "git-todo"), wA → watchdog-dev
- 🟢 painéis do watchdog-dev (wA:p3, wA:p4) de
  volta na dev, em Python (o Tasks em Rust está
  incompleto: item na Triagem)
- 🟢 T67 (#94) aceito: CPU dos painéis
- 🟢 T68 (#95) entregas paradas só do próprio
  projeto, no máximo 3 na tela
- 🟢 T69 (#96) projeto por dois caminhos: causa
  do "No verified conversation matches" no
  herdr-master (/run/media/… vs /mnt/nextcloud)
- 🟢 T70 (#97) Watchdog sem Left Undone (o
  left-undone-herdr; o mod do Claude não entra)
- 🟡 Triagem: versions update-test (fica para
  depois) e o Tasks em Rust
- 🟡 w13 (tropico-homologacoes) ainda roda a dev

### Ordem
1. Leva 1, em paralelo: T69, T67, T68
2. integrar, suíte completa, medir CPU
   (< 0,3 núcleo no total, nenhum painel > 3%)
3. ok do Vini → merge na main e push
4. Leva 2: T70 (depois do T69 e do T67)
5. integrar, suíte completa, ok → merge e push

### Prompt para o líder
```
Você é o líder do herdr-watchdog na worktree dev
(/home/tropico/.herdr/worktrees/herdr-watchdog/drawers, branch drawers).
Leia AGENTS.md, docs/dispatch.md e docs/notes/session-notes.md.

Leva 1, em paralelo: T69 (#96), T67 (#94) e T68 (#95), pelo dispatch padrão.
Ao terminar: integre a leva junta, rode os testes da integração uma vez e meça a
CPU dos painéis do Watchdog por 10 min (meta do #94: soma < 0,3 núcleo, nenhum
painel > 3%). Confira à mão que `watchdog` no wR:p4 reconhece o líder wR:p1.
Registre no ledger e atualize TODO.md e as Session Notes.
Peça o ok do Vini para o merge na main e o push (nas e origin).

Leva 2: T70 (#97), só depois do T69 e do T67 integrados. Mesmo fechamento,
com a checagem do aceite: sem `left-undone` no PATH, os painéis reconhecem um
líder Claude e um Codex.

Fica de fora: o bug do versions update-test e o Tasks em Rust (Triagem).
Não mexa no Left Undone nem no mod do Claude.
```

## 🔴 Falta você
- 🔴 liberar as 8 entregas paradas no w13:p1
  (esvaziar o compositor ou Enter)
- 🔴 colar o prompt acima no líder para começar
  a leva 1
- 🔴 ok para merge da dev na main e push,
  depois de cada leva integrada
- 🔴 terminar de testar os painéis trocados
- 🔴 decidir: w13 volta para a main? (hoje na dev)
