## Agent skills

### Issue tracker

Issues e specs ficam no GitHub (viniabdalla/herdr-watchdog), com cópia local em docs/issues/. See `docs/agents/issue-tracker.md`.

### Triage labels

Rótulos padrão: needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: GLOSSARY.md na raiz e docs/adr/. See `docs/agents/domain.md`.

### TODO

TODO.md no formato do Watchdog, com tipos, quem cria em cada etapa e arquivos obrigatórios. See `docs/agents/todo.md`.

## Session Notes

`docs/notes/session-notes.md` is the project's living session notes: Vini's decisions, what is
pending on him ("🔴 Falta você") and what the leader did. Read it at the start of a session, even
when no pane has it open. The leader may append to it and update its own sections; never delete
what Vini or another agent wrote. Executors do not edit it.

## Dispatch

Ao receber uma meta ou atualização do grupo, leia o [padrão do dispatch](docs/dispatch.md)
e os ponteiros de aceite de cada tarefa em `docs/issues/`.

Branch de integração: `drawers`
Checkout de integração: `/home/tropico/.herdr/worktrees/herdr-watchdog/drawers`
Modelo dos executores: `gpt-6.1-sol`
Esforço dos executores: médio
Permissões dos executores: full access
Registro de tarefas: `~/.local/share/tropico-memory/venv/bin/python ~/Projects/hermes-build/memoria-local/activity_client.py record`

Testes do executor: antes do último commit, num modo só:
- os arquivos de teste que criou ou alterou e os da ficha da sua gaveta no `DRAWERS.md`;
- de `tests/test_parity.py`, só as classes dos comandos que alterou
  (`python3 -m unittest discover -s tests -p test_parity.py -k NomeDaClasse`);
- se o comando já é servido pelo Rust: `cargo build` e `cargo test`
  (`--manifest-path rust/Cargo.toml --workspace`) e a paridade acima com
  `WATCHDOG_BIN="$PWD/rust/target/debug/watchdog"`.
O executor não roda a suíte inteira, o segundo modo nem `rust/check.sh`.

Testes da integração: só o líder, uma vez por leva, no checkout de integração:
- `cargo build --manifest-path rust/Cargo.toml --workspace` e
  `cargo test --manifest-path rust/Cargo.toml --workspace`;
- `env -u WATCHDOG_FULL_CONTROLS WATCHDOG_BIN="$PWD/rust/target/debug/watchdog" python3 -m unittest discover -s tests`;
- `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests -p ARQUIVO`, para
  `test_task_disclosure.py`, `test_triage.py`, `test_held_delivery_panels.py`,
  `test_leader_link.py` e `test_tasks_quit.py`.
O líder integra juntas as tarefas prontas de uma mesma leva e roda os testes da integração
uma vez para a leva; se falharem, repete por tarefa para achar a que quebrou.

Toda execução de testes usa `env -u CODEX_THREAD_ID` e
`flock /home/tropico/.herdr/worktrees/herdr-watchdog/drawers/.watchdog/run/suites.lock`,
enquanto o bug de colisão da Triagem (fc9a6a01) estiver aberto.
Teste novo que precise dos controles congelados define `WATCHDOG_FULL_CONTROLS=1` ele mesmo.
Tickets novos usam a linha de aceite "The executor tests of the Dispatch section pass",
no lugar de "Both mandatory suites and `rust/check.sh` pass"; tickets fechados ficam como estão.
Faça merge da integração na própria branch antes do último commit.
Use TDD, com recursos isolados, pelos pontos A e B aplicáveis da spec #1;
testes que fixam comportamento citam suas linhas.

Executores preservam `TODO.md`, `HANDOFF*`, issues e suas cópias, Left Undone,
painéis Watchdog em execução e arquivos de outras tarefas.
Use `.worktrees/<ticket>` e `.watchdog/run/<data>/`, ignoradas pelo git.
Integre somente no checkout de integração; implemente sempre em worktrees.
Sempre porta única: push, deploy, envio real externo, perda de dados e merge
para a branch principal. Dependem da decisão do Vini.
