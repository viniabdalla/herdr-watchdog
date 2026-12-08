---
name: watchdog-setup
description: Prepara um repositório para o Watchdog. Cria o Git, o GitHub privado, o repo central no NAS e o TODO.md com as instruções de escrita, além das regras do projeto. Roda depois do /grill-with-docs e do /setup-matt-pocock-skills.
disable-model-invocation: true
---

# Watchdog setup

Prepara o projeto da pasta atual, ou da pasta que o Vini indicar, para o Watchdog.
Tudo é **idempotente**: só cria o que falta e acrescenta só a parte que falta.
Already prepared projects are checked and their managed rules are refreshed when outdated; project-specific Dispatch lines are preserved. Há **um único ok** do Vini, no
passo 3, antes de qualquer escrita local ou externa.

`<repo>` é a raiz do projeto, `<nome>` é o nome da pasta dela e
`<central>` é `/srv/dev-disk-by-uuid-90f50d7d-ad82-4396-930f-7ef07249b6ba/git/<nome>.git`
e `<tmp>` é uma pasta temporária (o scratchpad da sessão ou `mktemp -d`).

## 1. Levantar o estado (só leitura)

Termine este passo com cada linha abaixo marcada como *existe* ou *falta*:

- Watchdog atualizado: `watchdog setup --help` funciona. Se falhar, a instalação do
  Watchdog é anterior a esta skill. Avise o Vini e pare.
- Pasta: o projeto fica em `/mnt/nextcloud/00-workspaces/01-projects/<nome>`. Se estiver
  em outro lugar, avise antes de continuar.
- Git: `git -C <repo> rev-parse --show-toplevel`, a branch atual e se já existe commit.
- Remotos: `git -C <repo> remote -v` mostra `origin` (GitHub) e `nas`.
- GitHub: `gh repo view viniabdalla/<nome> --json visibility,url`.
- NAS: `ssh nas test -d <central>`.
- Arquivos: `watchdog setup check --repo <repo> --human`.
- Pré-requisitos, que não são escritos aqui: `GLOSSARY.md`, que vem do `/grill-with-docs`, e
  `docs/agents/issue-tracker.md`, que vem do `/setup-matt-pocock-skills`. Anote o que faltar.

## 2. Perguntar só o que falta

Faça numa única pergunta, e só para os itens que faltam:

- Para criar o `TODO.md`: `area`, `prioridade` (alta, média ou baixa) e `resumo` (uma linha).
- Para criar a seção `## Dispatch`: harness (`codex` ou `claude`), modelo, esforço, permissões,
  os testes do executor (só o que ele mexeu, rápidos; `--executor-tests`) e os da integração
  (a suíte completa, que o líder roda uma vez por leva; `--integration-tests`). Se a suíte
  completa leva poucos minutos, pode ir nos dois.
  Also ask which files, services and data executors must preserve (`Limites`, `--limits`),
  and which operations require a human decision (`Sempre porta única`, `--always-ask`).
  Unanswered fields retain their template markers; `setup check` names them and exits 1.
  The integration branch defaults to `main` and its checkout to `<repo>`.
- Offer the optional `Registro de tarefas` command (`--task-ledger`): use the machine's
  command that reads one JSON record on stdin, supplied by the user or the current
  machine's agent instructions. Omit the line when no ledger is configured.
  `setup check` proposes the missing line without writing; preview/apply with
  `--task-ledger COMMAND` adds the supplied command. Never put a machine-specific
  default in the template. Executors and reviewers receive the recording step;
  the leader follows the Task ledger section in the dispatch standard.

## 3. Mostrar o plano e pedir o ok

Gere a prévia, que cobre todos os arquivos locais de uma vez (TODO, CLAUDE.md, AGENTS.md,
`.gitignore`, a regra do TODO, a cópia local do tracker, `docs/issues/` e as Session Notes:
`docs/notes/session-notes.md` mais a seção `## Session Notes` do AGENTS.md, que aponta o líder para elas):

```bash
watchdog setup preview --repo <repo> --human --area … --prioridade … --resumo … [--harness … --model … --effort … --permissions … --executor-tests … --integration-tests … --limits … --always-ask … --task-ledger …]
```

Mostre ao Vini, numa só mensagem:

- as ações externas que faltam: `git init -b main`, o GitHub **privado** `viniabdalla/<nome>`
  e o repo central `<central>`;
- o diff da prévia;
- os pré-requisitos que faltam, vindos do passo 1;
- o commit "Preparar o projeto para o Watchdog" com push para `nas` e `origin`.

Espere o ok. Sem ok, encerre sem escrever nada.

## 4. Executar

Rode só os itens que faltam, nesta ordem:

1. `git -C <repo> init -b main`
2. `ssh nas git init --bare --initial-branch=main <central>` e depois
   `git -C <repo> remote add nas nas:<central>`
3. `gh repo create viniabdalla/<nome> --private --source <repo> --remote origin`, sem `--push`
4. `watchdog setup apply --repo <repo> --confirm`, com os mesmos argumentos da prévia.
   Ele grava tudo o que a prévia mostrou. Se um arquivo mudou depois da prévia, ele recusa sem gravar:
   gere a prévia de novo e peça o ok de novo.

Se um item falhar, pare. Informe o que já foi criado e o erro.

## 5. Conferir, commitar e enviar

O passo termina quando os dois comandos abaixo passam e o push chega aos dois remotos:

```bash
watchdog setup check --repo <repo> --human
watchdog todo validate --repo <repo>
```

Faça o stage só dos arquivos que esta skill escreveu: `TODO.md`, `CLAUDE.md`, `AGENTS.md`,
`.gitignore`, `docs/agents/todo.md`, `docs/agents/issue-tracker.md`, `docs/issues/README.md`
e `docs/notes/session-notes.md`.
Faça o commit "Preparar o projeto para o Watchdog" e depois
`git push -u origin main` e `git push nas main`.

## 6. Relatório

Diga ao Vini:

- o que foi criado e o que já existia, incluindo `docs/notes/session-notes.md`, as Session Notes
  que o líder lê no começo de cada sessão;
- os campos do `## Dispatch` que ficaram com marcador;
- os pré-requisitos que faltam;
- as URLs do GitHub e do NAS.

Diga também que instalar as regras não prova que um agente as leu. A conferência
é uma conversa real do líder confirmar a regra do TODO.

## Refresh an already prepared repository

Run `watchdog setup check --repo <repo> --human` even when `## Dispatch` already
exists. An outdated delegation paragraph or stale Watchdog paths require a refresh:
show `watchdog setup preview --repo <repo> --human`, then use the existing approval
step before `watchdog setup apply --repo <repo> --confirm`. Run check again.
The opening English paragraph uses this installation's absolute kit and dispatch
paths: inside Herdr, delegate implementations only through `watchdog kit abrir`;
outside Herdr, use the harness subagent engine; a leader may implement a simple
ticket in its own worktree (Implementar aqui). Keep the project's `docs/issues/`
copies. Preserve all other Dispatch lines, including branch, model and tests.
A missing `GLOSSARY.md` is a warning: executor contracts omit it until it exists.
Do not recreate repositories or remotes, commit, or push merely to refresh rules.
