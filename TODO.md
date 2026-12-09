---
watchdog_todo: 1
status: ativo
area: pessoal
prioridade: alta
resumo: Painéis Herdr para tarefas de projetos, progresso das sessões e arquivos criados pela IA
atualizado: 2026-12-09
motivo:
---

# TODO — Herdr Watchdog

Cada projeto usa seu próprio TODO.md com estas seções. O progresso conta as
tarefas atualmente listadas aqui; não estima o projeto inteiro.
Os itens em Próximo são planos pendentes, inclusive os acordos registrados abaixo;
o estado de cada tarefa indica o que foi entregue e o que falta.
Este TODO adota o formato versionado do Watchdog desde 2026-11-18;
os pedidos e as conclusões anteriores foram preservados na migração.

A spec #1 tem os tickets T1–T13 em Feito. O aceite manual T14 (#15) está em andamento.

O brainstorm foi encerrado na spec anterior. Em 25/11, Vini retirou do escopo a transferência de orquestração entre Watchdog e Left Undone.

Como escrever neste arquivo: `docs/agents/todo.md` (um item por ticket, criado depois do `/to-tickets`).

## Triagem
- [ ] [Bug] Tests leak the caller's harness and collide across parallel suites
  ID: fc9a6a01-1ba9-43ee-b070-4bf6856e3742
  Resumo:
    Full suites run in parallel by several executors break each other, and tests read the executor's own CODEX_THREAD_ID.
  Origem: sugestao-agente
  Referência: spec #78 run, 2026-12-02 (executor BLOQUEIO messages from T53, T55, T58)
  Execução:
    Fake agents share pane IDs (e.g. wT36:c1) while identity discovery scans every host process; CODEX_THREAD_ID from a Codex executor reaches launcher/status tests; the Tasks preview PTY test (tests/test_tasks_port_parity.py) fails now and then under load. Workaround in use: one flock for every test run and env -u CODEX_THREAD_ID.
    QA 2026-12-03 (.watchdog/run/2026-12-03/qa-testes-relatorio.md): section 5 (d) lists the four collision causes and the fix (unique pane IDs per sandbox, two more env names removed, XDG_STATE_HOME isolated), about one ticket; section 7.1: tests/test_mission_ui.py:41 isolates WATCHDOG_STATE_DIR but not XDG_STATE_HOME, so it reads the machine's real held deliveries and fails.
  Aceite:
    a definir na triagem
- [ ] [Bug #29] Prévia do despacho classifica errado dependências em texto solto
  ID: 1cdb7fd0-2848-4f93-a26d-9bfd2bd00a7a
  Resumo:
    Visto na rodada A/B/C do aceite T14 em test-watchdog-erase.
  Origem: pedido-humano
  Referência: docs/issues/29-previa-dependencia-texto-solto.md
  Execução:
    Aguarda a triagem do Vini (needs-triage).
  Aceite:
    Os critérios da issue #29.
- [ ] [Bug #30] Um item do TODO sem ID derruba o Tasks inteiro
  ID: d08d60fb-90ff-4286-9b3b-84573aa17eff
  Resumo:
    Visto na rodada A/B/C do aceite T14 em test-watchdog-erase.
  Origem: pedido-humano
  Referência: docs/issues/30-todo-item-sem-id-derruba-tasks.md
  Execução:
    Aguarda a triagem do Vini (needs-triage).
  Aceite:
    Os critérios da issue #30.
- [ ] [Bug #31] Seleção guarda tarefas que sumiram do TODO e trava o despacho
  ID: 1c768125-eac9-42cf-917d-394c99e7b9c2
  Resumo:
    Visto na rodada A/B/C do aceite T14 em test-watchdog-erase.
  Origem: pedido-humano
  Referência: docs/issues/31-selecao-fantasma-trava-despacho.md
  Execução:
    Aguarda a triagem do Vini (needs-triage).
  Aceite:
    Os critérios da issue #31.
- [ ] [Bug #32] Meta colada no Claude sem Enter: despacho não confirmado e Fila travada falsa
  ID: fabe3044-b23a-4475-a920-71c8c7077d63
  Resumo:
    Visto na rodada A/B/C do aceite T14 em test-watchdog-erase. É o mais grave: travou a fila do líder e deixou o grupo sem goal.
  Origem: pedido-humano
  Referência: docs/issues/32-meta-colada-sem-enter-no-claude.md
  Execução:
    Aguarda a triagem do Vini (needs-triage).
  Aceite:
    Os critérios da issue #32.
- [ ] [Bug #33] Curador mostra falha em estados transitórios depois do /clear
  ID: ee7dfc7b-de01-4441-a248-160bbfe66e3d
  Resumo:
    Visto na rodada A/B/C do aceite T14 em test-watchdog-erase.
  Origem: pedido-humano
  Referência: docs/issues/33-curador-falha-transitoria-apos-clear.md
  Execução:
    Aguarda a triagem do Vini (needs-triage).
  Aceite:
    Os critérios da issue #33.
- [ ] [Bug #34] kit abrir para na tela de confiança do Codex e entrega sem trava
  ID: 13e604b6-d07e-481a-9543-8b79a0857acb
  Resumo:
    Visto na rodada A/B/C do aceite T14 em test-watchdog-erase.
  Origem: pedido-humano
  Referência: docs/issues/34-kit-abrir-tela-de-confianca-codex.md
  Execução:
    Aguarda a triagem do Vini (needs-triage).
  Aceite:
    Os critérios da issue #34.
- [ ] [Feature] Correções da revisão R3: três P2 no Progress e um P3 no instalador
  ID: fb43c591-17d7-4201-b5a8-5b416e7bb648
  Resumo:
    Vini pediu spec antes de implementar; depois os tickets vão para o Dispatch.
  Origem: pedido-humano
  Referência: .watchdog/run/2026-11-25/R3-Integral-Spec-c6ed3067-relatorio.md e R3-Integral-Standards-8ea9753c-relatorio.md
  Execução:
    Ainda não iniciada.
  Aceite:
    Spec publicada com aprovação do Vini e tickets prontos para o Dispatch.
- [ ] [Feature] Trazer a tradução já existente para os painéis desta branch
  ID: ba3b21fa-c410-4952-8fe8-222a5bc6f9de
  Resumo:
    A tradução EN/pt-BR e o seletor compartilhado foram entregues no P9 da branch feat/bundled-matt-workflow.
  Origem: legado-nao-confirmado
  Execução:
    Run 7aa353c2-9f6d-4e2f-b038-886a7fd92115, candidato b1b75b3 integrado naquela branch. O guia de lá é docs/interface-languages.md e o fechamento do P9 está em d45b935. Este checkout ainda tem rótulos em inglês e não contém o catálogo do P9. Resta conferir o reaproveitamento nos quatro painéis e o idioma inicial. O P9 inicia em inglês.
  Aceite:
    Demonstrar com evidência verificável o resultado já solicitado: apresentar primeiro os painéis Tarefas, Progresso, Arquivos e Agentes em português para facilitar o uso.
- [ ] [Bug] Reenviar meta may open Codex's "Replace goal?" question, which Watchdog reads as an empty composer
  ID: 43493ab4-871e-4ffd-9e04-0880344efc1b
  Resumo:
    Tested on 2026-12-01: a second /goal with the first still open makes Codex 0.167.0 ask "Replace goal?" and wait; pane_delivery.composer_of returns empty with the question on screen. In Claude Code 2.1.319 the second /goal replaces the first without asking. Not tested through the Reenviar meta button.
  Origem: sugestao-agente
  Referência: .watchdog/run/2026-12-01/teste-goal-resultado.md and the first comment on issue #27
  Execução:
    Aguarda a triagem do Vini.
  Aceite:
    a definir na triagem

- [ ] [Bug] Two tests break when run in a PID namespace (small PIDs)
  ID: 6780ab4c-873a-49b1-9dfa-d26ab5e99619
  Resumo:
    tests/test_parity.py:1358 replaces the fake agent PID everywhere with 999999 using word boundaries; in a PID namespace the agent gets PID 24 and "spec #24" in TODO.md is rewritten, so Religar parity fails. test_mission_provider.py:106 fails when python is PID 1. Both pass outside a namespace and with a shell as PID 1.
  Origem: sugestao-agente
  Execução:
    Aguarda a triagem do Vini. Leaders and executors isolate suites with unshare to avoid shared /proc collisions, so these artifacts recur.
  Aceite:
    a definir na triagem

- [ ] [Bug] Despachar from Tasks did not record the group T23, T25, T33, T37, T38
  ID: bece4877-6b51-47ec-bc6b-0063baefb793
  Resumo:
    On 2026-12-01 Vini dispatched these five tasks from Tasks, but the long-run file (~/.local/state/herdr-watchdog/long-runs/3a24a036….json) kept its 11:25 content with the old, all-done members; no new base or modes were written. The leader ran the group with kit --grupo 3a24a036, so Progress group bars do not count these tasks.
  Origem: sugestao-agente
  Execução:
    Aguarda a triagem do Vini.
  Aceite:
    a definir na triagem
- [ ] [Bug] pane_delivery.send reported consumed while the text stayed in an idle Codex composer
  ID: 5462e947-8962-458b-8a9d-59753013b5a2
  Resumo:
    On 2026-12-01 a leader reply to T25 (pane wA:p19, Codex gpt-6.1-sol) returned "consumed", but the text was still in the composer minutes later; one manual Enter submitted it. A later reply to T37 in the same setup went through.
  Origem: sugestao-agente
  Execução:
    Aguarda a triagem do Vini.
  Aceite:
    a definir na triagem
- [ ] [Bug] Delivery confirmation trusts an empty composer instead of a positive check
  ID: a813445a-03dd-4cfe-8048-8912fe9fa1bf
  Resumo:
    "Consumed" means only "composer looks empty"; a fresh Codex pane can keep the pasted text unsent, and then the kit marks a working executor as failed.
  Origem: sugestao-agente
  Referência: docs/dispatch.md "Entrega parada"; related Triagem item 5462e947
  Execução:
    2026-12-03, group spec49-t39-t40: `kit abrir` left both contracts (T39 wA:p1Q, T40 wA:p1R) held in fresh Codex composers; one manual Enter each started the work, the watchers closed, but `kit listar` keeps state failed. Needs a positive signal (agent turned working, or the text shows in the transcript) and a kit state that recovers once the delivery closes.
    2026-12-04: T66 (#93) delivered the recovery half (kit state recovers once the receipt is consumed). Still open: a positive delivery signal instead of "composer looks empty".
  Aceite:
    a definir na triagem
- [ ] [Bug] watchdog aviso marks the notice in the kit registry before sending it
  ID: 3e52f7c3-4b15-44c0-a185-36cba7cb5a74
  Resumo:
    `mark_notice` runs before `send`, so a refused or failed notice still sets or clears BLOQUEADOS in Progress.
  Origem: sugestao-agente
  Referência: watchdog_app/notice.py:36
  Execução:
    Mark after a consumed or held (exit 2) delivery only; a refused one (exit 1) leaves the registry unchanged.
  Aceite:
    a definir na triagem
- [ ] [Feature] Windows build: gate or port the Unix-only APIs in the Rust crates
  ID: 6154bf1d-98d7-45d5-beef-494f29abecd0
  Resumo:
    Base, Identidade, TODO, Entrega and the binary use flock, UnixStream, CommandExt, MetadataExt and termios unconditionally, so `cargo check` for Windows fails; spec #49 story 17 requires Windows.
  Origem: sugestao-agente
  Referência: spec #49 story 17; T41 (#65) BLOQUEIO 2026-12-03, list in .watchdog/run/2026-12-03/T41-windows-blocker.md
  Execução:
    T41 delivers Linux, macOS and the Windows manifest; its Windows build criterion stays open until this is done. Needs Vini to decide: new ticket now, or later.
  Aceite:
    a definir na triagem
- [ ] [Bug] Ledger prefix names the integration checkout, not the project
  ID: ead2daca-e2a7-41e4-aa3d-8249e806a917
  Resumo:
    T59 defines PROJECT as the integration checkout's folder name, so records from this repo start with "drawers" instead of "herdr-watchdog".
  Origem: sugestao-agente
  Referência: issue #86; docs/dispatch.md "Task ledger"; record 0cf97b80 (2026-12-04)
  Execução:
    Use the main repository's name (git common dir's parent folder, or the origin remote name) in the kit's prefix, Python and Rust, and in docs/dispatch.md.
  Aceite:
    a definir na triagem

- [ ] [Bug] versions update-test stops a panel and reports "Pane ocupado após encerrar" without starting the new one
  ID: 685a5897-8b52-45b4-a56b-54184a885234
  Resumo:
    On 2026-12-07 `watchdog-dev versions update-test --workspace wA --target-root <dev>` sent SIGINT to wA:p3 (Tasks), then refused with "Pane ocupado após encerrar: wA:p3" and left the pane on a bare shell; wA:p4 was not touched. The leader relaunched both by hand with the command target_command builds.
  Origem: sugestao-agente
  Referência: watchdog_app/panel_rollout.py:111 (replace_panel), T63 (#90)
  Execução:
    The check right after the old process exits sees a short-lived foreground process (likely the shell's prompt hook); wait until only the shell is in the foreground, within the deadline, before refusing.
  Aceite:
    a definir na triagem
- [ ] [Bug] Rust Tasks panel drops the leader line and lets held deliveries fill the pane
  ID: 3f54b784-23bb-4999-9632-c5c7be9fcd39
  Resumo:
    `watchdog panel tasks` served by Rust (dev release binary, 2026-12-07 on wA:p3) prints the full repo path instead of "worktree · leader pane · harness · session", has no Codex line, Triagem or Próximo on screen because every held delivery is drawn, and differs from the Python Tasks. The leader put wA:p3 back on the Python preview.
  Origem: sugestao-agente
  Referência: rust/crates/ui/src/tasks.rs:192 (draw); T38 (#62)
  Execução:
    Bring the Rust draw to parity with watchdog_app/tasks_ui.py, or keep `panel tasks` forwarded to Python until it is.
  Aceite:
    a definir na triagem
- [ ] [Bug] Contract delivery waits forever on a Codex composer drawn without background
  ID: 1852102f-0d87-4848-a761-527fa18721bf
  Resumo:
    On 2026-12-07 `kit abrir` for FIX-L1 (wA:p23) and T70 (wA:p24) left the contract "waiting": composer.state() returned `unknown` because the new Codex composer had no background colour (tab never shown, tiny terminal). The leader discarded the delivery and pasted the contract by hand; Codex needed 2-3 Enters to submit.
  Origem: sugestao-agente
  Referência: watchdog_app/composer.py:56 (closed = bg is not None); .watchdog/run/2026-12-07/
  Execução:
    Recognise Codex's empty composer without a background (dim placeholder on the marker row plus Codex footer), or size the pane before pasting.
  Aceite:
    a definir na triagem
- [ ] [Bug] test_artifacts_plugin_port fails on drawers before leva 1
  ID: cca8ab25-5e4a-4678-95e8-5f77c18fb671
  Resumo:
    test_plugin_tasks_and_progress_store_the_same_link fails at bcf3972 (before T67 T68 T69) and still fails after; the only failure left in the leva 1 integration gate.
  Origem: sugestao-agente
  Referência: tests/test_artifacts_plugin_port.py:122; .watchdog/run/2026-12-07/leva1-bisect.log
  Execução:
    Reproduce alone under flock; check whether the Tasks plugin preview waits for a marker the current draw no longer prints.
  Aceite:
    a definir na triagem
- [ ] [Feature] Reorganize button in the Watchdog panel: label tabs and panes by role, close finished workers
  ID: bc893aa3-d1d0-4177-b5a8-c7a79ceeebea
  Resumo:
    A "Reorganize" action Vini presses in the panel, like Despachar / Implementar aqui, that makes the leader's Herdr workspace readable: who is in each tab, finished workers gone.
  Origem: pedido-humano
  Referência: Vini's request relayed by the tropico-homologacoes leader (w13:p1) on 2026-12-07; behaviour spec /mnt/nextcloud/00-workspaces/01-projects/tropico-homologacoes/docs/skills/watchdog-reorganize/SKILL.md
  Execução:
    Follow the skill's five steps: map the workspace (tabs, panes, `kit listar` executors); close panes of workers whose ticket is integrated and issue closed, or whose attempt was replaced (worktree kept); rename tabs by role (leader tab "Líder + Watchdog + Auditor", one tab per worker "<ticket> <short subject>", retries "(tentativa N)", stale tabs "(antigo)"); rename panes with the same words (Líder, Auditor, Watchdog Tasks, Watchdog Progress, worker label); then show who is where. Short subjects come from the TODO ticket titles; labels in Portuguese. Leave running, blocked and not-yet-reviewed workers open. Not to be implemented until Vini asks.
  Aceite:
    Pressing the button in a workspace with a leader, the Watchdog panels and live plus integrated workers (fake Herdr test) closes only the integrated/replaced worker panes, gives every tab and pane its role label, and shows a tab → who table; a second press changes nothing.
- [ ] [Feature] Auditoria externa: botão que faz o líder abrir um Fable na própria aba
  ID: 9cacab3f-1eb4-4036-bb44-f0361bde1fc7
  Resumo:
    Um botão no Tasks pede ao líder (Claude ou Codex) que abra, na aba onde ele está, um pane novo com Fable em contexto limpo, somente leitura, para auditar o estado do projeto; o relatório volta ao líder. Substitui a Auditoria atual, que só funciona com líder Codex.
  Origem: pedido-humano
  Referência: Vini em 2026-12-08 (faz essa auditoria à mão hoje); watchdog_app/audit.py (exige líder Codex); docs/dispatch.md (revisores Standards/Spec pelo kit)
  Execução:
    Reuse `kit abrir` with a third reviewer type "Auditor" (`--harness claude --modelo claude-fable-5-1`), split in the leader's tab instead of a new tab; read-only contract pointing at TODO.md, Session Notes, open issues and the commit range; report in .watchdog/run/<date>/auditoria-*.md and one `watchdog aviso` to the leader. Button shown in "Mostrar ações" in the normal (not full-controls) mode, with preview before opening.
    Find the leader by the panel's pane (spec #66), like Tasks and Progress do: today audit.py still demands the exact session stored in the binding ("Link changed or session unknown"), which predates #66.
  Aceite:
    a definir na triagem
- [ ] [Feature] Automatic Watchdog tab cleanup skill (no confirmation panel)
  ID: 1b6ed24c-d960-4635-b3fd-cdbba1e70f8c
  Resumo:
    A skill Vini runs to clean a Watchdog workspace in one go: it closes every tab the tab-cleanup plan marks FECHAR, without opening the panel or asking per tab, and reports what it closed.
  Origem: pedido-humano
  Referência: Vini on 2026-12-08 after using /watchdog-cleanup ("essa é bacana, mas quero rodar algo que limpa automático"); skills/watchdog-cleanup/SKILL.md; `watchdog tab-cleanup plano|aplicar`
  Execução:
    New skill (e.g. watchdog-autoclean) or a flag of the existing one: run `tab-cleanup plano <WS> --json`, then `tab-cleanup aplicar <WS> --tabs <every FECHAR tab>`; MANTER and REVISAR tabs are never touched; each tab is revalidated at close time and its last 200 lines saved, as today. Prints a table of closed and kept tabs. Decide in triage whether it may also remove merged, clean worktrees.
  Aceite:
    a definir na triagem
## Em andamento
## Próximo
- [ ] T72 (#99) kit abrir accepts sub-issue tickets with a dot (T29.1)
  ID: 04556e92-f293-4245-b4f4-9d212c6a1bf7
  Resumo:
    `kit abrir --ticket T29.1` fails with "Ticket deve ser um identificador simples". Accept dots inside the ticket (not leading/trailing, no `..`, no `.lock`), Python and Rust, and in fechar/encerrar.
  Origem: pedido-humano
  Referência: issue #99 (docs/issues/99-t72-kit-dotted-tickets.md); TropicDesk leader report at Vini's request, 2026-12-08; moved from Triagem by Vini on 2026-12-09
  Execução:
    Sem bloqueios.
  Aceite:
    The criteria of issue #99.
- [ ] [Feature] Progress read-only tests are missing from the drawer card that T62 touched
  ID: d8e202b0-4668-48b0-b8c3-dca3997428a6
  Resumo:
    T62 changed Progress but its executor tests did not include tests/test_progress_panel_parity.py, so the read-only break only showed in the leader gate.
  Origem: sugestao-agente
  Referência: leva T62 T64 gate, 2026-12-04 (.watchdog/run/2026-12-04-leva-T62-T64/py-suite.log)
  Execução:
    Add test_progress_panel_parity.py to the DRAWERS.md card of the drawer that owns the Progress panel (Painéis UI).
  Aceite:
    An executor that changes the Progress panel runs the read-only parity tests in its executor tests.
- [ ] [Feature] DRAWERS.md lists a test file that does not exist
  ID: 76cbea4c-bef3-4109-854a-2a6187642488
  Resumo:
    The Despacho drawer card names tests/test_notice_recovery.py, which is not in the checkout; executors following the card cannot run it.
  Origem: sugestao-agente
  Referência: T66 pronto notice, 2026-12-04; DRAWERS.md (Despacho card, Arquivos line)
  Execução:
    Remove the entry or point it at the test that replaced it (T66 tests live in tests/test_leader_kit.py and tests/test_progress_agents.py).
  Aceite:
    Every test file named in DRAWERS.md exists.
- [ ] [Verificação] Rodar /watchdog-setup num repo novo real
  ID: 18a83442-e20a-4eb0-856c-bfd1c1ae776c
  Resumo:
    conferir a skill de ponta a ponta, com GitHub e NAS de verdade, depois do /grill-with-docs e do /setup-matt-pocock-skills.
  Origem: pedido-humano
  Execução:
    Run on the-drawer on 2026-11-29 with the uncommitted code (gaps in Triagem). On 2026-12-01 the code was committed on feat/watchdog-setup (28136d3), merged into drawers, and the skill installed globally pointing at `watchdog-dev`. Vini is testing; merge into main after his ok.
  Aceite:
    Repo criado nos dois remotos, primeiro commit enviado, checks current e o líder confirma ter lido a regra do TODO.
- [ ] [Verificação] Conferir o limite de contexto e a leitura após compactação
  ID: e3f85c0d-2191-449c-a650-95e52a95c3e2
  Resumo:
    Confirmar o limite usado por cada sessão e observar a leitura depois de compactar.
  Origem: pedido-humano
  Execução:
    O Progress já mostra usado/limite, barra por nível e ausência de dados (spec #21, a74a7ae e tests/test_progress_board.py). Agents mostra o percentual e permite ajustar a janela do Claude. O mesmo UUID consta em Feito na branch feat/bundled-matt-workflow (9fb46f3). Neste checkout o Codex usa a janela informada pela sessão. Resta confirmar a política dos 500.000 tokens e observar uma compactação real.
  Aceite:
    mostrar usado/limite, percentual e estado em texto e cor. Sugestão: verde abaixo de 80%, amarelo a partir de 80%, vermelho ao atingir ou ultrapassar 100%. Dado ausente aparece como indisponível. Verificar o limite exato e a atualização após compactação.
- [ ] [Verificação] Validar a auditoria independente em uma aba real
  ID: cfd2e586-f9a2-413f-b9cc-5598ef64970d
  Resumo:
    A auditoria já existe. Falta observar a sessão nova na pasta do projeto e a entrega do relatório ao líder.
  Origem: pedido-humano
  Execução:
    2026-12-08: not possible with a Claude leader. `watchdog audit open` (gpt-6.2-astra, ~/.codex) refuses: "Auditoria requer líder Codex verificado para entrega por thread". The button exists only with WATCHDOG_FULL_CONTROLS=1. Vini audits by hand with Fable; replacement proposed in Triagem ("Auditoria externa: botão que faz o líder abrir um Fable").
  Aceite:
    Demonstrar com evidência verificável o resultado já solicitado: abrir uma nova janela no Herdr para uma sessão com contexto limpo, iniciada no diretório do projeto e dedicada à leitura do estado atual.
- [ ] [Verificação] Confirmar a leitura das instruções de TODO por um agente
  ID: 9f4cdfb9-3b30-4d69-a178-aa3ff61301a6
  Resumo:
    A instalação e a verificação de AGENTS.md e CLAUDE.md já existem. Falta o registro da leitura pelo agente do projeto.
  Origem: legado-nao-confirmado
  Execução:
    2026-12-08: `watchdog project-instructions check` = outdated: AGENTS.md lacks the "Watchdog TODO rules v1" block (+25 lines), docs/agents/todo.md lacks the local TODO model (+63); CLAUDE.md and issue-tracker.md current; agent_reading manual-unobserved. The leader (Claude, session dd11384d) read the v1 block in conversation. Left: apply with Vini ok (`project-instructions preview` then `apply --confirm`), then check = current.
  Aceite:
    identificar instruções ausentes ou desatualizadas, apresentar a atualização antes de aplicá-la e verificar sua leitura pelo agente; não criar outra lista nem alterar TODOs de outros projetos sem autorização.
- [ ] T51 (#76) Run the installed Watchdog from a checkout with the new behavior
  ID: 008ee57e-b79c-438f-a5cf-a87e2807ba25
  Resumo:
    The installed plugin and launcher run a legacy folder on main, without spec #66. After Vini decides how the integration reaches main, install from the canonical project folder and check a real dispatch to a Claude leader.
  Origem: pedido-humano
  Referência: spec #66 and issue #76 (docs/issues/76-t51-instalacao-checkout-novo.md)
  Execução:
    Blockers T44 (#69), T45 (#70) and T46 (#71) are integrated.
    Human-gated after that (issue labelled ready-for-human): merging into main is a one-way door and Vini's decision. No agent merges into main or pushes.
  Aceite:
    The criteria of issue #76.
## Bloqueado
- [ ] T41 (#65) Build or download the binary per platform in the plugin and installer
  ID: 7b48d3ba-a57b-4c8c-8aa4-06695e4de6d4
  Resumo:
    The plugin build compiles or downloads the `watchdog` binary for Linux, macOS and Windows, and the installer keeps offering Herdr, Yazi and herdr-pane-ids.
  Origem: pedido-humano
  Referência: spec #49 and issue #65 (docs/issues/65-t41-build-plugin-instalador.md); architecture in DRAWERS.md
  Execução:
    Integrated in 51967b0 (commit b55fd4b): Linux build, macOS check and Windows manifest done; the Windows build fails on existing Unix-only APIs (.watchdog/run/2026-12-03/T41-windows-blocker.md).
    Bloqueado por: decisão do Vini sobre o item da Triagem "Windows build: gate or port the Unix-only APIs".
  Aceite:
    The criteria of issue #65.
- [ ] [Verificação] Dar aceite ao modo Para um agente
  ID: 56b84864-b28d-4a82-b341-84b8d3545e3e
  Resumo:
    O modo econômico já teve execução real com um executor e revisão pelo líder.
  Origem: pedido-humano
  Execução:
    Implementação 98c09e4. Menu, escolha do executor e confirmação verificados em docs/verification/2026-11-18-single-agent-dispatch.md. O run 539166d4-316b-4906-b5ef-5336a50a8717 terminou em modo single, com executor existente. O líder aprovou o candidato 8b93f6e na versão 12 e o integrou em 2f207ad.
  Aceite:
    escolha explícita do modo, revisão pelo líder e evidências verificáveis antes de aceitar a entrega.
  Motivo: O teste com modelo real já ocorreu. Falta o aceite do Vini previsto na tarefa.
- [ ] [Verificação] Decide whether Religar leaves the Watchdog
  ID: fe69075a-e99b-4d1a-aaf4-9fe136f137aa
  Resumo:
    Spec #66 takes Religar out of the normal path: the link is the leader's pane and Tasks offers "Trocar líder". The `watchdog religar` command and its code stay untouched until this decision.
  Origem: sugestao-agente
  Referência: spec #66 (docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md)
  Execução:
    Bloqueado por: decisão do Vini sobre o Religar.
  Aceite:
    Vini says keep or remove. If remove, a ticket is opened for the removal and for dropping the Religar exception in the architecture test (T47).
  Motivo: Removing a command is Vini's call. Until then T47 keeps the Religar sender as a named exception.

## Feito
- [x] 2026-12-08 T71 (#98) watchdog setup makes the Dispatch section force the kit
  ID: 7a817b14-2757-4afb-b3c4-7bacdf92178c
  Resumo:
    Leaders delegated tickets with harness subagents because the project's Dispatch section never says the kit is mandatory (TropicDesk, 2026-12-08). The setup skill installs and refreshes an unconditional paragraph, in English: inside Herdr delegate only through the kit; outside Herdr use the harness's subagents; a simple ticket may be done by the leader itself. New and existing repos.
  Origem: pedido-humano
  Referência: issue #98 (docs/issues/98-t71-setup-dispatch-forces-kit.md); TropicDesk leader report at Vini's request; Vini chose to fix it through the repo setup skill on 2026-12-08
  Execução:
    Integrated 2026-12-08 (71476d3, merge ee8c9c4; main 691e2d5). Gate: cargo OK, 5 FULL_CONTROLS suites OK; Python suite only the pre-existing test_artifacts_plugin_port failure (Triagem). Installed release binary rebuilt. Manual: `watchdog setup apply` on tropico-homologacoes -> check current (repo commit 7579177, not pushed); TropicDesk left with its own local fix 947bcdb, by Vini's choice.
  Aceite:
    The criteria of issue #98.
- [x] 2026-12-07 T67 (#94) Preview panes stop rescanning every process when the leader is not recognised
  ID: fa9ca608-7f48-4852-914b-f3b1db3a8979
  Resumo:
    19 idle Watchdog panes use 2.7 CPU cores: Session.leader() reruns bindings.discover on every check when the leader is not recognised. Remember the answer per (kind, session, pane, terminal) and recheck only on change, every 60 s, or on a key/click/send.
  Origem: pedido-humano
  Referência: issue #94 (docs/issues/94-t67-preview-panes-stop-rescanning.md); opened by the herdr-master leader (wR:p1) at Vini's request on 2026-12-04; analysis in the Fable session wR:p11; accepted from Triagem by Vini on 2026-12-07
  Execução:
    Integrated 2026-12-07: 6b30736 + fix rounds FIX-L1 (da1d96c) and FIX2-L1 (event-driven Progress hint, Vini decision; dead presence pruned; TODO/runs/version badge/curator tail reread only on change). Real panels, 10 min: 0.093 core total, max 2.69% (was 1.05 core). Gate green (.watchdog/run/2026-12-07/final2-integracao.log). Issue closed.
  Aceite:
    The criteria of issue #94 (sum of the 19 panes below 0.3 core, no pane above 3%).
- [x] 2026-12-07 T70 (#97) Watchdog identifies conversations without Left Undone
  ID: bf94a225-62fe-4400-9e26-59e7baaea52c
  Resumo:
    Watchdog's own engine verifies Claude and Codex; no import, state read, send or companion panel from left-undone-herdr.
  Origem: pedido-humano
  Referência: issue #97 (docs/issues/97-t70-identity-without-left-undone.md); Vini on 2026-12-07
  Execução:
    Integrated 2026-12-07 (5864da0, fixture fix 391270f). Without left-undone in PATH: Claude wA:p1 and Codex wA:p25 recognised, Python and Rust; no Left Undone reference in code. Gate green. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #97.
- [x] 2026-12-07 T69 (#96) A project reached by two paths still finds its leader
  ID: 87f51c8c-b897-4dd7-9714-31e4e9cc44a8
  Resumo:
    herdr-master's leader started under /run/media/.../KINGSTON240/nextcloud and Watchdog looks under /mnt/nextcloud (same folder): compare projects by device and inode, Python and Rust.
  Origem: pedido-humano
  Referência: issue #96 (docs/issues/96-t69-project-two-paths.md); Vini's screenshot of wR:p4 on 2026-12-07
  Execução:
    Integrated 2026-12-07 (branch c99c137, merge 75d961b). Checked by hand: dev `list` from wR:p4 (/mnt path) finds the leader wR:p1, Python and Rust; installed main does not. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #96.
- [x] 2026-12-07 T68 (#95) ENTREGAS PARADAS shows only the panel's own project, uncertain deliveries included
  ID: 63548b7f-e4d9-4f8e-808d-2ed1693b846d
  Resumo:
    Tasks and Progress list every project's held deliveries from the shared pane-locks folder and skip uncertain ones. Filter by the project's panes (leader, executors, workspaces of this repo) and list uncertain ones with their release hint.
  Origem: sugestao-agente
  Referência: issue #95 (docs/issues/95-t68-held-deliveries-per-project.md); accepted from Triagem by Vini on 2026-12-07 as the next task
  Execução:
    Integrated 2026-12-07 (branch a08558e, merge 13a9a80) plus fix round FIX-L1 (da1d96c): no Herdr call without held records, cached workspace discovery. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #95.
- [x] 2026-12-04 T63 (#90) Update one test workspace first, then promote to the rest
  ID: 0e89adf0-6644-459f-8cdd-ad53b5d0b4d6
  Resumo:
    Versions view, "update test" on one workspace in place, "promote" to the others after Vini's ok, excluded workspaces untouched.
  Origem: pedido-humano
  Referência: issue #90 (docs/issues/90-t63-staged-panel-rollout.md); accepted from Triagem by Vini on 2026-12-04
  Execução:
    Integrated (branch commit fd3100d, merge af3af5c); issue closed. Usage in docs/panel-versions.md. Gate: cargo OK, Python suite OK, five FULL_CONTROLS suites OK (.watchdog/run/2026-12-04-leva-T63/). Panels started before presence registration show ? until restarted.
  Aceite:
    The criteria of issue #90.
- [x] 2026-12-04 T62 (#89) Tasks says when its Progress is closed or on another version
  ID: 959fe226-ef18-4971-af20-8417f7711c9e
  Resumo:
    First step of "Tasks owns the panels' lifecycle and version": "Progress fechado" / "Progress em outra versão". Progress keeps reading the drawers; executors keep reporting to the leader.
  Origem: pedido-humano
  Referência: issue #89 (docs/issues/89-t62-tasks-progress-version-hint.md); accepted from Triagem by Vini on 2026-12-04
  Execução:
    Integrated (merge b12b9a9) after one send-back: presence moved from the state root to XDG_RUNTIME_DIR so the Progress read-only tests pass unedited; issue closed. Gate: cargo OK, Python suite OK, five FULL_CONTROLS suites OK (.watchdog/run/2026-12-04-leva-T62-rework/).
  Aceite:
    The criteria of issue #89.
- [x] 2026-12-04 T64 (#91) A Tasks key opens the project's Session Notes
  ID: 72514407-4657-4ce9-94c5-f327ea21d0cd
  Resumo:
    Opens docs/notes/session-notes.md of the watched worktree in nvim in a pane of the same workspace; reuses the pane; creates the file from the template.
  Origem: pedido-humano
  Referência: issue #91 (docs/issues/91-t64-tasks-opens-session-notes.md); accepted from Triagem by Vini on 2026-12-04
  Execução:
    Integrated (branch commit cf35d95, merge 1c1a64c); issue closed. Gate with T62 failed only on T62; test_progress_panel_parity on T64 alone OK (logs .watchdog/run/2026-12-04-leva-T62-T64/).
  Aceite:
    The criteria of issue #91.
- [x] 2026-12-04 T66 (#93) Executors that started are not listed as Bloqueado after a held or failed opening
  ID: 64b975e2-fc71-4c54-82be-a916ae0747f8
  Resumo:
    A contract held in a fresh Codex composer leaves the executor `failed`, so Progress lists working and finished executors under BLOQUEADOS. Covers #85, #35 and the recovery half of Triagem a813445a.
  Origem: pedido-humano
  Referência: issue #93 (docs/issues/93-t66-started-executors-not-blocked.md); Vini's screenshots of 2026-12-04 (w2 Progress)
  Execução:
    Integrated (branch commit 1b97a2b, merge b0b95ac); issues #93, #85 and #35 closed. Integration gate on drawers: cargo build + test OK; 1150 Python tests OK (7 skipped); five FULL_CONTROLS suites OK (logs .watchdog/run/2026-12-04-leva-T61-T65-T66/).
  Aceite:
    The criteria of issue #93.
- [x] 2026-12-04 T65 (#92) Bring the tab-cleanup panel into main
  ID: 6579a1a1-eb1e-472f-8b7a-627da28f56b8
  Resumo:
    `watchdog tab-cleanup` and the /watchdog-cleanup skill move from the archive/tab-cleanup worktree into main, in the drawer DRAWERS.md assigns.
  Origem: pedido-humano
  Referência: issue #92 (docs/issues/92-t65-tab-cleanup-into-main.md); accepted from Triagem by Vini on 2026-12-04
  Execução:
    Integrated (branch commit 751de5e, merge b588d2a); stays in Python by leader ruling; issue closed. Promotion to the installed main still needs Vini's merge. Integration gate on drawers: cargo build + test OK; 1150 Python tests OK (7 skipped); five FULL_CONTROLS suites OK (logs .watchdog/run/2026-12-04-leva-T61-T65-T66/).
  Aceite:
    The criteria of issue #92.
- [x] 2026-12-04 T61 (#88) Tasks title badge: main or dev, and how many commits behind
  ID: eabbf549-d120-4648-8189-f578d8c87833
  Resumo:
    Right end of the Tasks title: `main ✓`, `main ↓3`, `dev ↓12`; no hash; worktree stays on the second line.
  Origem: pedido-humano
  Referência: issue #88 (docs/issues/88-t61-tasks-title-badge.md); accepted from Triagem by Vini on 2026-12-04
  Execução:
    Integrated (branch commit c6f194a, merge 2ce4b36); issue closed. Integration gate on drawers: cargo build + test OK; 1150 Python tests OK (7 skipped); five FULL_CONTROLS suites OK (logs .watchdog/run/2026-12-04-leva-T61-T65-T66/).
  Aceite:
    The criteria of issue #88.
- [x] 2026-12-04 [Bug #35] Progress mostra executor ativo como Bloqueado com JSON cru
  ID: 515fcc72-d3e2-40c3-a401-51733c0aef30
  Resumo:
    Visto na rodada A/B/C do aceite T14 em test-watchdog-erase.
  Origem: pedido-humano
  Referência: docs/issues/35-progress-executor-ativo-bloqueado.md
  Execução:
    Covered by T66 (#93), integrated 2026-12-04; issue closed.
  Aceite:
    Os critérios da issue #35.
- [x] 2026-12-04 T60 (#87) watchdog setup adds Session Notes (docs/notes/session-notes.md and the AGENTS.md pointer)
  ID: dbd3af0f-a8c8-45e2-9c1f-9fb3f9ef0a6c
  Resumo:
    Setup creates the session notes file from a template and the `## Session Notes` section in AGENTS.md, both only when missing; the /watchdog-setup skill lists them.
  Origem: pedido-humano
  Referência: issue #87 (docs/issues/87-t60-setup-session-notes.md)
  Execução:
    Leader implemented it in .worktrees/T60 (commit 37a94ea), integrated in ddf37f3. New templates change the Rust binary's template digest: rebuild the binary after merging.
  Aceite:
    Issue #87 closed with evidence. Gate at ddf37f3: cargo build/test OK; 5 full-controls files OK; full Python suite 1126 tests, 21 failures all in ProjectInstructionsParityTests from the stale binary ("templates changed"), class rerun OK (21 tests) after cargo build.
- [x] 2026-12-04 Main becomes the installed Watchdog; legacy ~/Projects clone retired
  ID: e578634d-6b68-4286-b80a-7830a2d7a040
  Resumo:
    main fast-forwarded to drawers (8edc323) in 01-projects; install.py run there: `watchdog` launcher (Rust release + main's .watchdog-runtime), Herdr plugin link and religar skill now point at 01-projects. watchdog-dev uses main's runtime Python.
  Origem: pedido-humano
  Referência: issues #36 and #37 copied into docs/issues from the legacy clone
  Execução:
    Unique work of the legacy clone saved as local branches archive/* in this repo (tab-cleanup, universal-closure-p10, wip-single-agent-dispatch, wip-clean-sessions-retry-fix, wip-tasks-somente-leitura, wip-legacy-root). Not pushed.
  Aceite:
    `watchdog --help` and `watchdog list` run from the new install; plugins.json has no path under ~/Projects/herdr-watchdog. Deleting the legacy folder waits for Vini's test.
- [x] 2026-12-04 T59 (#86) Executors and the leader record every task in the task ledger
  ID: c6f724c5-d242-4ce2-9d31-c3359b881fd0
  Resumo:
    Optional `Registro de tarefas` line in Dispatch; ledger `task` text starts with `<project> · <ticket> (#issue) · <worktree>:`; the kit adds a mandatory ledger step to executor and review contracts, and docs/dispatch.md makes the leader record each leva, integration, own implementation and review round.
  Origem: pedido-humano
  Referência: issue #86 (docs/issues/86-t59-task-ledger-records.md)
  Execução:
    Executor commit 8e771e9, integrated in ff0ff95; this repo's AGENTS.md now has the Registro de tarefas line. Follow-up in Triagem: prefix names the checkout, not the project.
  Aceite:
    Issue #86 closed with evidence. Leva gate on ff0ff95: cargo build/test OK, 5 full-controls files OK, full Python suite at a7b2aba on this PC: 1123 tests OK.
- [x] 2026-12-04 T40 (#64) Serve the Artifacts panel and the native plugin panel from Rust
  ID: db656234-3098-4158-bb1a-7a9ef21eb9aa
  Resumo:
    Port the Artifacts panel and the native plugin pane entry (store the leader's pane as the link before opening the screen, spec #66), and point `herdr-plugin.toml` actions and panels at the binary.
  Origem: pedido-humano
  Referência: spec #49, spec #66 and issue #64 (docs/issues/64-t40-artifacts-plugin-panel-em-rust.md); architecture in DRAWERS.md
  Execução:
    Executor commit 9d62b44, integrated in a5994ed.
  Aceite:
    Issue #64 closed with evidence. Leva gate on ff0ff95: cargo build/test OK, 5 full-controls files OK, full Python suite at a7b2aba on this PC: 1123 tests OK.
- [x] 2026-12-04 T39 (#63) Serve Tasks actions from Rust: curator suggestions, checkpoint, Matt skills, Trocar líder
  ID: b9b36be2-8ce7-4c44-a238-e3ac4e5d8b80
  Resumo:
    Port the third Tasks screen. "Trocar líder" takes the place of the Religar button (spec #66).
  Origem: pedido-humano
  Referência: spec #49, spec #66 and issue #63 (docs/issues/63-t39-tasks-acoes-em-rust.md); architecture in DRAWERS.md
  Execução:
    Executor commit 880ef42, integrated in ea1597d (4 union conflicts with T40). Checkpoint in Despacho only, no new key on the normal screen (leader ruling).
  Aceite:
    Issue #63 closed with evidence. Leva gate on ff0ff95: cargo build/test OK, 5 full-controls files OK, full Python suite at a7b2aba on this PC: 1123 tests OK.
- [x] 2026-12-03 [Feature] Test economy for every project: setup splits executor and integration tests
  ID: 43c527e1-631c-4ca5-bd88-0ac29c85a922
  Resumo:
    Every Watchdog project now separates what the executor tests (only what it touched) from the full suite the leader runs once per leva; existing projects get the split proposed by setup check.
  Origem: pedido-humano
  Referência: .watchdog/run/2026-12-03/qa-testes-relatorio.md; Vini asked on 2026-12-03 to make the economy global
  Execução:
    docs/dispatch.md: footer names `Testes do executor`; integration step states the rule for every project and the fallback for the old field. docs/templates/dispatch-agents.md: `Testes obrigatórios` replaced by `Testes do executor` and `Testes da integração`. project_setup: new flags --executor-tests/--integration-tests (--tests kept as old name for integration), and preview/apply split an old `Testes obrigatórios` into the two fields (old command becomes integration, executor gets the marker that check reports). Kit (Python and Rust) refuses placeholders in the two new fields. Skill watchdog-setup (repo and both installed copies) asks both. This repo's AGENTS.md uses the labelled form. Rust rebuilt (debug and release) for the template guard.
  Aceite:
    tests.test_project_setup (17) and test_leader_kit OK; test_kit_placeholders_parity OK with Python and Rust; KitParityTests with Rust OK; cargo test OK; preview on a copy of the-drawer proposes the split.
- [x] 2026-12-03 [Feature] Cheaper test policy: executor tests its drawer, leader runs one integration gate per leva
  ID: fdc469a5-3923-4a8a-bb17-085e8ba1552b
  Resumo:
    Executors no longer run both full suites and rust/check.sh; the leader runs one gate per leva (Rust build and tests, whole suite with the Rust binary as parity subject, second mode only for 5 files).
  Origem: pedido-humano
  Referência: .watchdog/run/2026-12-03/qa-testes-relatorio.md (QA round by Fable, sections 6 and 9, approved by Vini)
  Execução:
    AGENTS.md Dispatch and docs/dispatch.md (contract footer line 54, integration step 2) rewritten with the section 6 text, plus the integrate-by-leva sentence and the new ticket acceptance line. A "Testes obrigatórios:" label line was kept so the kit and setup still find the field. No test deleted. Spec #49 sentence on two modes kept as written. Pointers to QA sections 5 (d) and 7.1 added to Triagem item fc9a6a01. Lock path moved to .watchdog/run/suites.lock.
  Aceite:
    One gate measured green in 17.2 min (QA section 1); kit tests that read the edited files pass.
- [x] 2026-12-03 T54 (#80) Kit parity tests stable under load
  ID: 28ef24eb-14ad-45ed-88db-8728e641b274
  Resumo:
    The kit parity tests stop failing when the machine is busy (Python and Rust poll the agent a different number of times).
  Origem: pedido-humano
  Referência: spec #78 and issue #80 (docs/issues/80-t54-kit-parity-under-load.md)
  Execução:
    Codex executor (kit group spec78), commit 699eced, integrated in b27c587. Kit parity collapses adjacent identical read-only agent get/read polls; every mutation, distinct read, delivery and file stays compared.
  Aceite:
    Criteria of issue met; executor: 10x6 kit parity runs per mode under CPU load OK; leader final run on drawers c4aecbf under the lock: default 1081 OK, full controls 1081 OK, rust/check.sh OK, release parity 175 OK. Issue closed.
- [x] 2026-12-03 T56 (#82) One spelling for the project path in setup and project-instructions
  ID: 5a908108-9fa1-418d-b2e7-1d67736b3647
  Resumo:
    Setup and project-instructions accept ~/nextcloud and /run/media and always write /mnt/nextcloud.
  Origem: pedido-humano
  Referência: spec #78 and issue #82 (docs/issues/82-t56-one-path-spelling.md)
  Execução:
    Codex executor (kit group spec78), commit 064f8d2, integrated in a557f43. Setup and project-instructions share one canonical project path: symlinks resolved, /mnt/nextcloud spelling only for the same device and inode; symlinked docs/agents still refused.
  Aceite:
    Criteria of issue met; executor: focused 50 Python + 21 Rust OK; default suite had only the known Tasks preview PTY flake; leader final run on drawers c4aecbf under the lock: default 1081 OK, full controls 1081 OK, rust/check.sh OK, release parity 175 OK. Issue closed.
- [x] 2026-12-03 T58 (#83) watchdog-dev refuses to write instructions from stale templates
  ID: 11bf7ca4-2a13-4541-a179-ecd0d01051de
  Resumo:
    When templates changed and the binary was not rebuilt, watchdog-dev warns and refuses apply.
  Origem: pedido-humano
  Referência: spec #78 and issue #83 (docs/issues/83-t58-stale-templates-guard.md)
  Execução:
    Codex executor (kit group spec78), commit c1a476d, integrated in c4aecbf. The binary embeds a build-time digest of docs/templates; with stale templates, apply refuses before writing, check and preview warn and run.
  Aceite:
    Criteria of issue met; executor: Rust guard tests OK; leader final run on drawers c4aecbf under the lock: default 1081 OK, full controls 1081 OK, rust/check.sh OK, release parity 175 OK. Issue closed.
- [x] 2026-12-02 T57 (#84) setup check warns when the global watchdog cannot read the project's TODO.md
  ID: 571dc42e-29fd-4866-aa77-c278e03c5201
  Resumo:
    A warning, not a failure, naming watchdog-dev when the global watchdog rejects the TODO.
  Origem: pedido-humano
  Referência: spec #78 and issue #84 (docs/issues/84-t57-global-watchdog-warning.md)
  Execução:
    Codex executor (kit group spec78), commit c9048cc, integrated in 34a00ad. setup check probes the PATH watchdog with todo validate and warns on stderr; exit status and JSON unchanged.
  Aceite:
    Criteria of issue #84 met; executor suites 1076 tests per mode OK, rust/check.sh OK; leader focused setup tests (15) under the lock on 34a00ad OK; watchdog-dev setup check on drawers prints the warning for ~/.local/bin/watchdog. Issue closed.
- [x] 2026-12-02 T55 (#81) Setup and kit name unfilled placeholder fields
  ID: 26cf0e0f-9da1-4677-b131-915b1beac494
  Resumo:
    `setup check` and `kit abrir` name each field still holding a <...> placeholder; new --limits and --always-ask.
  Origem: pedido-humano
  Referência: spec #78 and issue #81 (docs/issues/81-t55-placeholders-by-name.md)
  Execução:
    Codex executor (kit group spec78), commit f4db3af, integrated in 556f935. setup check and kit abrir name placeholder fields; new --limits and --always-ask.
  Aceite:
    Criteria of issue #81 met; executor suites 1070 tests per mode OK, rust/check.sh OK; leader parity under the lock on 556f935 OK. Issue closed.
- [x] 2026-12-02 T53 (#79) watchdog-dev in a leftover panel shell becomes that panel
  ID: 6faf2909-45c4-4893-b0a0-e8ad594c8d3f
  Resumo:
    Typing watchdog-dev in the shell left in a dead panel pane brings the panels back there; no new tab, no --repo.
  Origem: pedido-humano
  Referência: spec #78 and issue #79 (docs/issues/79-t53-leftover-panel-shell.md)
  Execução:
    Codex executor (kit group spec78), commit 6b9c74b, integrated in 038b795. Python and Rust recognise the launcher by its own foreground PID, restore the saved layout without arguments, arrange the other panels and exec the panel in the same pane.
  Aceite:
    Criteria of issue #79 met; executor suites 1069 tests per mode (only the known Tasks PTY intermittent), rust/check.sh PASS; leader parity under the lock on 556f935 OK. Issue closed.
- [x] 2026-12-02 [Bug] watchdog-dev stopped at "pane ... not found" after a panel was closed by hand
  ID: bf8c81ae-bf74-446b-bec7-d305938a02e3
  Resumo:
    Closing a Watchdog panel by hand made the launcher fail on the next run; now it opens that panel again.
  Origem: pedido-humano
  Referência: Vini's screenshots of tropic-labs (wG:p7) and the-drawer (w8:p11), 2026-12-02
  Execução:
    fix/closed-panel 3c785ac, integrated in 8bc8fa4: Python and Rust forget a panel pane Herdr no longer has and open it again; a replaced terminal is still refused. Stale entries were also removed by hand from the saved state files (backup in the leader's scratchpad).
  Aceite:
    Launcher parity test for a closed panel; both suites and rust/check.sh green (kit parity flake only, see T54).
- [x] 2026-12-02 [Feature] /watchdog-setup gaps found on the-drawer
  ID: 4e31f258-6406-4fe8-b150-ef3f7c1d3e9a
  Resumo:
    Run on the-drawer (commit af9fe6f, 2026-11-29): stale project-instructions preview after `setup apply`; too many questions (infer area, resumo, tests); `Limites:` and `Sempre porta única:` left as placeholders; `/run/media` path instead of `/mnt/nextcloud`; templates and checks force pt-BR (rule: agent text in English); duplicate PUBLISH section; managed TODO block lands inside `## Dispatch`.
  Origem: sugestao-agente
  Referência: ai-memory message 01a22593 from the-drawer; skills/watchdog-setup/SKILL.md; watchdog_app/project_setup.py
  Execução:
    Audited on 2026-12-02 (.watchdog/run/2026-12-02/setup-audit.md). Vini approved fixes 1-3: one-step setup (one preview, one apply), managed block only in AGENTS.md before ## Dispatch with CLAUDE.md as @AGENTS.md, the ## Watchdog statement, the local-copy rule and docs/issues/ (fix/setup-one-step 12f3ac5, integrated in 8fa2efb). The remaining gaps became spec #78 (T55-T58).
  Aceite:
    Fixes 1-3 of the audit; both suites and rust/check.sh green on the branch (kit parity flake only, see T54).

- [x] 2026-12-01 T37 (#61) Serve the Progress panel from Rust
  ID: 6a1c682f-9ff7-4628-a2d0-ccc99b7300fa
  Resumo:
    Port Progress: group bar, project bar and the AGENTES section with BLOQUEIO executors in red at the top and queued ones with a yellow dot, plus the Unblock button that asks the leader. Held deliveries and the agent in each pane follow spec #66.
  Origem: pedido-humano
  Referência: spec #49, spec #66 and issue #61 (docs/issues/61-t37-progress-em-rust.md); architecture in DRAWERS.md
  Execução:
    Codex gpt-6.1-sol executor via kit (wA:p1C), commits 224f109, 5d1c85e and 45368fd (merge of drawers 5c56ab1 resolving conflicts with T38 in held.rs, serve.rs and never_does.rs), integrated in this merge. Progress served natively in Rust, with the T25 integration-checkout registry (rust/crates/despacho/src/registry.rs:118). Leader checks, isolated: cargo green; parity 208/208, pane-link 11/11, pane-follow 12/12 with both binaries; full-controls suite 1058 OK; default suite 1058 with one pty timing flake (test_progress_board scroll, passes 6/6 alone). Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #61.
- [x] 2026-12-01 T38 (#62) Serve Tasks list, selection, preview and dispatch from Rust
  ID: 52d3cb1f-c258-4353-a399-bfca5b267e1d
  Resumo:
    Port the first two Tasks screens: the task list with Space selection, and the send preview with the exact text and the leader pane for Despachar (p), Implementar aqui (h) and Verify Leader (v). Sends and the link follow spec #66.
  Origem: pedido-humano
  Referência: spec #49, spec #66 and issue #62 (docs/issues/62-t38-tasks-lista-previa-despacho-em-rust.md); architecture in DRAWERS.md
  Execução:
    Codex gpt-6.1-sol executor via kit (wA:p1B), commit 9a40aca, integrated in this merge. Tasks list, Space selection, p/h/v preview with exact text, cumulative group, delivery waits and held/discard served from Rust. Leader checks, isolated: cargo green; parity with the Python launcher 201/201 and with the Rust binary 200/201, the one failure being the PID-namespace artifact of test_parity.py:1358 (passes 3/3 outside); both suites 1051 tests, only the PID-1 artifact of test_mission_provider (Triagem). Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #62.
- [x] 2026-12-01 T23 (#28) Carry the marked tasks to the six skill buttons of Tasks
  ID: da3dc660-82bc-4771-ac62-6e07bf5e5c6c
  Resumo:
    With tasks marked, the preview of the six skill buttons carries them to the leader; with none marked, nothing changes. Done in Python, before T39 (#63).
  Origem: pedido-humano
  Referência: spec #24 e issue #28 (docs/issues/28-selecao-nos-seis-botoes-de-skill.md)
  Execução:
    Claude Sonnet 5.5 executor via kit (wA:p18), commit 434bc33, integrated in this merge. The six skill buttons carry the marked tasks (TODO path, title and ID, panel order, no Triage); a busy composer closes the preview and a second Enter saves no copy. Leader checks, isolated: both suites 1042 tests green apart from the PID-1 harness artifact (passes with a shell as PID 1); cargo green; parity 192/192, pane-link 11/11, pane-follow 12/12 with both binaries. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #28.
- [x] 2026-12-01 [Bug] Rust project-instructions drifted from Python after the /watchdog-setup merge
  ID: 1c338bd7-7136-4f3d-8f0a-8fdb3f4876b1
  Resumo:
    9c85b28 changed the TODO rule template wording and the model block fence in Python only; 3 cargo project_files tests and 14 ProjectInstructions parity tests failed with the Rust binary.
  Origem: sugestao-agente
  Execução:
    Leader fix in its own worktree, commit ec82d1f, integrated in 91820f3. Cargo and parity with both binaries green at the T23 integration. The test_mission_provider "failure" logged earlier was an artifact of the leader running suites with python as PID 1 in the namespace; with a shell as PID 1 it passes, so that Triagem item was removed.
  Aceite:
    cargo test and test_*parity.py green with the Rust binary.
- [x] 2026-12-01 T33 (#57) Serve `kit fechar`, `perguntar`, `responder` and `desbloquear` from Rust
  ID: d3b22aea-c7a1-48e7-9c84-50b37643582a
  Resumo:
    Port the rest of the kit: closing an issue only with an evidence comment and then updating the local copy, leader questions and answers, and the unblock request, with the same notices that Progress reads.
  Origem: pedido-humano
  Referência: spec #49 and issue #57 (docs/issues/57-t33-kit-fechar-perguntar-em-rust.md); architecture in DRAWERS.md
  Execução:
    Codex gpt-6.1-sol executor via kit (wA:p1A), commit 8cc0954, integrated in this merge. kit fechar, perguntar, responder and desbloquear served from Rust. Leader checks in an isolated PID namespace: both suites 1033 tests, only the pre-existing test_mission_provider failure; parity with the Python launcher 192/192, pane-link 11/11, pane-follow 12/12; with the Rust binary pane-link and pane-follow OK, 15 ProjectInstructions/Religar parity failures and 3 cargo project_files failures that come from the /watchdog-setup merge 9c85b28 (absent at f394771), fixed separately. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #57.
- [x] 2026-12-01 T25 (#48) Progress mostra os executores do checkout de integração
  ID: c00475cc-d266-4fb6-b8cd-31c2dc3219b7
  Resumo:
    O Progress lê também o .watchdog/executors.json do "Checkout de integração:" do Dispatch; hoje o T24 (Haiku) não aparece em AGENTES.
  Origem: pedido-humano
  Referência: spec #47 e issue #48 (docs/issues/48-t25-progress-executores-da-integracao.md)
  Execução:
    Codex gpt-6.1-sol executor via kit (wA:p19), commit 0d9eb66, integrated in this merge. Progress reads the panel registry plus the Dispatch "Checkout de integração" registry, once per executor id, read-only; unblock prompt uses the record project. Leader checks in an isolated PID namespace: both suites 1030 tests, only the pre-existing test_mission_provider failure (Triagem). Issue still open: closing waits for Vini.
  Aceite:
    Os critérios da issue #48.
- [x] 2026-12-01 [Feature] Skill /watchdog-setup prepara um repo novo para o Watchdog
  ID: 1ea93e87-0dbc-4569-9f5c-a12c5507bb2a
  Resumo:
    uma skill cria Git, GitHub privado, repo central no NAS, TODO.md com instruções de escrita no topo, Dispatch, CLAUDE.md e .gitignore, e instala a regra do TODO.
  Origem: pedido-humano
  Referência: skills/watchdog-setup/SKILL.md; watchdog_app/project_setup.py
  Execução:
    Written on 2026-11-28 and left staged in the main checkout; committed on feat/watchdog-setup (28136d3) and merged into drawers on 2026-12-01.
  Aceite:
    `watchdog setup check` and the skill run on a real repo (see the Verificação item).
- [x] 2026-12-01 T50 (#75) Update DRAWERS.md to the new rack and quiet The Drawer's list
  ID: 34cf220c-8cd9-448e-821d-1986d1188f68
  Resumo:
    DRAWERS.md, GLOSSARY.md and the README describe the rack after T43 to T49; the Python drawers declare their real Usa and tests are mapped to drawers, so `drawer gaps` shows only what is really missing. No code change.
  Origem: pedido-humano
  Referência: spec #66 and issue #75 (docs/issues/75-t50-drawers-md-rack-novo.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor via kit (wA:p14; contract delivered by agent prompt because the kit's Entrega delivery was held on the fresh pane), commit 7a97aa0, integrated in 4f4cca5. DRAWERS.md describes the rack after T43 to T49; Frozen and Outside drawers declare their real Usa; tests mapped to owner drawers (drawer check: 267 files mapped; drawer gaps: no tray test file, no undeclared Python-drawer use); GLOSSARY gains Entrega parada; README on held deliveries. Integration checks at 4f4cca5 in an isolated PID namespace: rust/check.sh OK (parity 189/189, pane-link 11/11, pane-follow 12/12, both modes); Python suites 1017 per mode OK except one KitParity tab-capacity test in the full-controls run that passed 3/3 alone (timing flake). Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #75.
- [x] 2026-12-01 T52 (#77) Triage section in TODO.md, shown as a collapsible group at the top of Tasks
  ID: 255400a0-bd53-451e-9f60-3d65faae3e61
  Resumo:
    First slice of spec #44: a `## Triagem` section for what is not decided yet, shown as a collapsed TRIAGE group at the top of Tasks, outside Progress and dispatch. Asked by Vini because untriaged bugs filled the first screen of NEXT.
  Origem: pedido-humano
  Referência: spec #44 and issue #77 (docs/issues/77-t52-triagem-secao-e-grupo-no-tasks.md)
  Execução:
    Codex executor (gpt-6.1-sol, medium) opened by the kit from the session in pane wA:pE (group spec44-triagem), commit 45e9b6c; Vini then added T52 to group 3a24a036 and the leader in wA:p1 integrated it in 6769059. Integration checks at 6769059 in an isolated PID namespace: rust/check.sh OK (parity 189/189, pane-link 11/11, pane-follow 12/12, both modes); Python suites 1017 per mode OK. After integration the [Bug #n] and [Feature] items of Próximo moved into ## Triagem. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #77.
- [x] 2026-12-01 T48 (#73) Give the Base named Herdr operations
  ID: 4aa8ff55-b2ef-4a7f-b4d7-5c68c3cf8e1f
  Resumo:
    The Base offers named Herdr operations and stops exposing the generic call, so no Herdr argument list is written outside it. Rust only, no behavior change.
  Origem: pedido-humano
  Referência: spec #66 and issue #73 (docs/issues/73-t48-herdr-operacoes-com-nome.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor via kit (wA:pZ; contract delivered by agent prompt because the kit's Entrega delivery was held on the fresh pane), commit 4a7e99f plus drawers merges, integrated in 3ca9bfc. The Base offers named Herdr operations (agent_get, pane_list, paste, pane_move, open_picker, ...); call/exec/output are private; forwarding helpers in kit and launcher gone; architecture tests forbid Herdr argument lists outside the Base and any public generic call. Integration checks at 3ca9bfc in an isolated PID namespace: rust/check.sh OK (parity 188/188, pane-link 11/11, pane-follow 12/12, both modes); Python suites 1004 per mode OK. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #73.
- [x] 2026-12-01 T24 (#46) Tasks só sai com Ctrl-Q, com confirmação sim/não
  ID: 0c8b784e-dccc-40bd-a86e-77bf96c55961
  Resumo:
    Esc e q não fecham mais o Tasks; só Ctrl-Q (tecla ou botão [Quit Ctrl-Q]) sai, depois de confirmar sim/não.
  Origem: pedido-humano
  Referência: spec #45 e issue #46 (docs/issues/46-t24-tasks-sai-so-com-ctrl-q.md)
  Execução:
    The 2026-11-27 Haiku run (df7e4c9) only reached branch feat/tasks-somente-leitura of another clone. Sonnet executor via kit (wA:p11) ported it to the current tasks_ui: commit 8966a18, integrated in 45cc4d0. Esc and q no longer close Tasks; Ctrl-Q or [Quit Ctrl-Q] asks yes/no; IXON off; README updated; the Rust ui crate has only pickers, no change. Integration checks at 45cc4d0 in an isolated PID namespace: rust/check.sh OK (parity 188/188, pane-link 11/11, pane-follow 12/12, both modes); Python suites 1004 per mode OK. Issue still open: closing waits for Vini.
  Aceite:
    Os critérios da issue #46.
- [x] 2026-12-01 T49 (#74) Each drawer declares the subcommands it serves
  ID: 12c888db-5558-4468-867f-97e9e77aa91f
  Resumo:
    Each drawer declares its words and answers handled or not mine; only the binary knows about forwarding to Python; the central list of served subcommands is gone. Rust only, no behavior change.
  Origem: pedido-humano
  Referência: spec #66 and issue #74 (docs/issues/74-t49-roteamento-por-gaveta.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor via kit (wA:p0; the kit's Entrega delivery was held because the new pane's composer was unreadable, so the contract went by agent prompt), commit 0616e07, integrated in 6f75ed7. Each drawer declares the subcommands it serves; the central list is gone; one Answer type in the Base (drawers cannot depend on the binary); only the binary forwards to Python, enforced by an architecture test; list/status, pane, religar and artifacts adapters moved to Identidade, Entrega, Despacho and Curador; environment read once at the entry. Integration checks at 6f75ed7 in an isolated PID namespace: rust/check.sh OK (parity 188/188, pane-link 11/11, pane-follow 12/12, both modes); Python suites 986 per mode OK. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #74.
- [x] 2026-12-01 T47 (#72) Remove the reconciliation and link-transfer machinery and close the Entrega front
  ID: 5c691cf5-eef8-495f-937c-4beda0ee2b50
  Resumo:
    Delete what T43 to T46 made unreachable (reconcile, resolve-queue, recover-notice, uncertain and stalled deliveries, link transfer) and make the Entrega the only place that types into a pane.
  Origem: pedido-humano
  Referência: spec #66 and issue #72 (docs/issues/72-t47-limpeza-reconciliacao-frente-entrega.md)
  Execução:
    Sonnet executor via kit (wA:pY), commits 6db4097 and 1c2a706 (sent back once: link states were still on the normal path), integrated in c963d87. kit abrir delivers the contract through the Entrega under the pane lock; paste/keys/composer reading are private to the Entrega, with Religar as the named exception in architecture tests (Python and Rust); released/transferring and successor redirects moved to the Frozen panel_transfer.py, with a boundary test; dead Entrega code and queue_notice removed. archive_legacy kept on purpose (spec #66 archives old records on first run). Integration checks at c963d87 in an isolated PID namespace: rust/check.sh OK (parity 188/188, pane-link 11/11, pane-follow 12/12, both modes); Python suites 986 per mode OK. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #72.
- [x] 2026-12-01 T46 (#71) Curator, Artifacts and Progress read whoever is in the leader's pane now
  ID: fdb3ed9c-d839-4b81-b538-9ef9b52bdd54
  Resumo:
    Identity answers "who is in this pane now?" at every read, so the three panels follow the conversation in the leader's pane. Covers bug #33.
  Origem: pedido-humano
  Referência: spec #66 and issue #71 (docs/issues/71-t46-curador-artifacts-progress-seguem-pane.md)
  Execução:
    Sonnet executor via kit (wA:pX), commit 28e680c, integrated in fd283b0. Curator, Artifacts and Progress read whoever is in the leader's pane now (one agent get, no stored session, no relink); with no agent the panels say so and keep running; `watchdog artifacts` works for a pane in Python and Rust. Integration checks at fd283b0 in an isolated PID namespace: rust/check.sh OK (parity 188/188, pane-link 11/11, pane-follow 12/12, both modes); Python suites 982 per mode OK. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #71.
- [x] 2026-12-01 T45 (#70) Tasks is linked to the leader's pane
  ID: f860bc89-823e-4d1d-844e-f0cc927d99ab
  Resumo:
    The link stores the project and the leader's pane ID and survives a cleared session, a reopened conversation and a harness swap; "Trocar líder" replaces the Religar button.
  Origem: pedido-humano
  Referência: spec #66 and issue #70 (docs/issues/70-t45-vinculo-pelo-pane-tasks.md)
  Execução:
    Sonnet executor via kit (wA:pW), commit 06d507d, integrated in ff7f9e6. The link stores the project and the leader's pane ID; a cleared session, reopened conversation or harness swap keep Tasks linked; a send is refused only when the pane is gone or hosts neither Claude nor Codex; "Trocar líder" replaces the Religar button (`watchdog religar` still works); `watchdog` inside an agent pane links to it. Python and Rust (identidade link.rs). Integration checks at ff7f9e6 in an isolated PID namespace: rust/check.sh OK (parity 187/187 and pane-link 11/11, both modes); Python suites 969 per mode OK. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #70.
- [x] 2026-12-01 T44 (#69) A held delivery tells Vini, never the pane
  ID: 61054c1f-f976-4ffb-a9c5-f1598ed6d3cd
  Resumo:
    A delivery waiting or held for two minutes shows in Tasks and Progress and sends one desktop notification; no queue notice is typed into a pane; Vini can discard it. Covers bug #32, criterion 3.
  Origem: pedido-humano
  Referência: spec #66 and issue #69 (docs/issues/69-t44-entrega-parada-avisa-vini.md)
  Execução:
    Sonnet executor via kit (wA:pV), commit 5224455, integrated in eecf5d6. A delivery waiting or held for two minutes is listed in Tasks and Progress with its pane, text start and what releases it; one desktop notification per delivery (notify-send); nothing typed into a pane; discard with x in Tasks or `watchdog pane discard`. Python and Rust (entrega held.rs). Integration checks at eecf5d6 in an isolated PID namespace: rust/check.sh OK (parity 187/187 both modes); Python suites 960 per mode OK. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #69.
- [x] 2026-11-30 T43 (#68) Deliver by asking only whether the composer is empty
  ID: 1282a2ad-5d79-4c16-9a65-fe3ed4c29f2a
  Resumo:
    Every send waits for an empty composer, pastes, presses Enter and is consumed when the composer is empty again; no text comparison and no uncertain state. Python and Rust change together. Covers bug #32, criteria 1 and 2.
  Origem: pedido-humano
  Referência: spec #66 and issue #68 (docs/issues/68-t43-entrega-compositor-vazio.md)
  Execução:
    Sonnet executor via kit (wA:pT), commits d7aada9 and cc32104, integrated in 9f259d7 and 5e4612f. The Entrega asks only whether the composer is empty (new composer module: empty, busy or unknown), pastes, waits 300 ms, presses Enter, and holds the text after the retries; old uncertain/stalled records are archived. Integration checks at 5e4612f in an isolated PID namespace: rust/check.sh OK (parity 167/167 both modes); Python suites 942 per mode OK except the PID-namespace-only process-ancestry test and one pty Progress test that passed 3/3 alone. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #68.
- [x] 2026-11-30 T42 (#67) Capture real Claude and Codex composer screens and settle the send sequence
  ID: 7edf106a-557d-4436-ba15-dfd11367ce04
  Resumo:
    In disposable panes, record what the Claude and Codex composers show and how they react to paste and Enter, as fixtures for the Herdr double and a findings note that fixes the send sequence for T43.
  Origem: pedido-humano
  Referência: spec #66 and issue #67 (docs/issues/67-t42-capturas-compositor-claude-codex.md)
  Execução:
    Ready for dispatch from Tasks. First ticket of spec #66; it never types into an existing pane.
    Sonnet executor via kit (wA:pQ; a first Codex executor was stopped at 4% weekly quota, its partial captures reused), commit d2eb82a, integrated in 83b0511. Fixtures in tests/fixtures/composer/, note docs/composer-captures.md with the send sequence for T43. Integration checks in an isolated PID namespace: parity 191/191 Python; Python suites 982 per mode OK except the PID-namespace-only process-ancestry test; cargo test has the known ETXTBSY race in entrega/tests/send.rs (pre-existing since T30). Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #67.
- [x] 2026-11-30 T36 (#60) Serve the launcher, `layout N` and the picker from Rust
  ID: d657c7ef-5b3a-4193-8b4b-1c37012da59f
  Resumo:
    Port `watchdog` with no arguments, `layout N`, `pick` and `panel` with a ratatui/crossterm picker and the four layout presets, reusing terminals instead of recreating them.
  Origem: pedido-humano
  Referência: spec #49 and issue #60 (docs/issues/60-t36-lancador-layouts-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor via kit (wA:pC), commit 3a7c99a, integrated into drawers in f028906. Rust serves the launcher, layout N and the picker; preset 4 is now Conversation + Tasks + Progress (alias conversation-tasks-progress, replaces Slim column + tab; Vini decided on 2026-11-30); artifacts and files are neither created nor touched by it. Integration checks at f028906 in an isolated PID namespace: rust/check.sh OK (parity 191/191 both modes); Python suites 977 tests per mode OK except the PID-namespace-only process-ancestry test. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #60.
- [x] 2026-11-30 T31 (#55) Serve `watchdog pane` recovery commands from Rust
  ID: 57ae6ce2-8bd1-4193-a026-7d0bc9ab4379
  Resumo:
    Serve `pane resume`, `watch`, `reconcile`, `queue-snapshot`, `resolve-queue` and `recover-notice` from Rust over the delivery records written by either implementation, so the leader can unstick a queue the same way as today.
  Origem: pedido-humano
  Referência: spec #49 and issue #55 (docs/issues/55-t31-pane-recuperacao-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor opened by `watchdog kit abrir` (pane wA:p7), commit 40da928, integrated into drawers in 1b51a7c. Rust serves pane resume|watch|reconcile|queue-snapshot|resolve-queue|recover-notice; Python and Rust records interoperate. Integration checks at de58c6e in an isolated PID namespace: rust/check.sh OK (parity 173/173 both modes); Python suites 956 tests per mode OK except test_mission_provider process-ancestry, which fails only inside the PID namespace and passes outside in both modes. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #55.
- [x] 2026-11-30 T32 (#56) Serve `kit abrir`, `listar`, `checar` and `encerrar` from Rust
  ID: c40da07f-8689-4938-9fa0-5cc5643da555
  Resumo:
    Port the executor side of the leader kit into the Despacho: create the worktree and branch from the integration branch, open the executor pane in the wave tab, deliver the contract (own pane and leader pane) through the Entrega, retain it under the run folder, and keep `.watchdog/executors.json` version 1 unchanged.
  Origem: pedido-humano
  Referência: spec #49 and issue #56 (docs/issues/56-t32-kit-abrir-listar-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor via kit (wA:p8), commit ceae9d0, integrated in 75b4fa5 (union conflicts resolved by the leader). Rust serves kit abrir|listar|checar|encerrar; Base gains git and notify-send. Integration checks at de58c6e in an isolated PID namespace: rust/check.sh OK (parity 173/173 both modes); Python suites 956 tests per mode OK except test_mission_provider process-ancestry, which fails only inside the PID namespace and passes outside in both modes. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #56.
- [x] 2026-11-30 T34 (#58) Serve `watchdog religar` from Rust (Identity proves, Despacho sends)
  ID: 6d32f48b-8f91-41ee-8cc3-5a8c86d4d73e
  Resumo:
    Port the Religar end to end with the new split: Identity persists the request and returns the command text, the Despacho sends it through the Entrega, and Identity confirms only when the marker comes back.
  Origem: pedido-humano
  Referência: spec #49 and issue #58 (docs/issues/58-t34-religar-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor via kit (wA:pA), commit 12383a4, integrated in de58c6e. Rust serves religar: Identidade proves, Despacho sends through the Entrega. Leader merged the never-does test so the Despacho may call the kit Herdr verbs (pane get|list|split, tab create). Integration checks at de58c6e in an isolated PID namespace: rust/check.sh OK (parity 173/173 both modes); Python suites 956 tests per mode OK except test_mission_provider process-ancestry, which fails only inside the PID namespace and passes outside in both modes. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #58.
- [x] 2026-11-30 T35 (#59) Serve `watchdog artifacts` from Rust (Curator drawer)
  ID: b6f4b217-2ad1-41cc-84a5-26b62e6ce649
  Resumo:
    Port the artifact listing into the Curator: it receives the conversation already verified by Identity and returns the files created by successful tools in that conversation.
  Origem: pedido-humano
  Referência: spec #49 and issue #59 (docs/issues/59-t35-artifacts-curador-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet executor via kit (wA:pB), commit dea4939, integrated in 98c6ebd. Rust serves artifacts: the Curator receives the conversation proved by the Identidade. Integration checks at de58c6e in an isolated PID namespace: rust/check.sh OK (parity 173/173 both modes); Python suites 956 tests per mode OK except test_mission_provider process-ancestry, which fails only inside the PID namespace and passes outside in both modes. Issue still open: closing waits for Vini.
  Aceite:
    The criteria of issue #59.
- [x] 2026-11-30 T30 (#54) Serve `watchdog aviso` from Rust, with the full pane delivery and lock interop
  ID: 53ef05ec-a2e0-4abb-884c-6fe1790ba88a
  Resumo:
    Tracer bullet through Base, Entrega and Despacho.
  Origem: pedido-humano
  Referência: spec #49 and issue #54 (docs/issues/54-t30-aviso-entrega-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet subagent in .worktrees/T30, commit 45c9d3f, integrated into drawers in 5d603c5. Rust serves aviso pronto|BLOQUEIO with the full Entrega state machine (lock, empty-composer wait, paste, verify, Enter, consumption; uncertain/queued/stalled records; exit 2 after 30 s with background wait) and the executor-registry mark in Despacho; Python<->Rust pane lock interop tested. rust/check.sh OK (parity 89/89 both modes); Python suites 872 tests: FULL_CONTROLS OK, default mode 1 failure under load (AvisoParityTests human-draft timing) that passed 5/5 when rerun alone. Issue #54 still open: closing waits for Vini.
  Aceite:
    The criteria of issue #54.
- [x] 2026-11-30 T29 (#53) Serve `watchdog list` and `status` from Rust (Base Herdr, Identity drawer)
  ID: 7b4c4a89-dbb1-49a4-a1b7-fb8da19a577c
  Resumo:
    Port the Herdr part of the Base and the Identity drawer far enough to serve `watchdog list` and `watchdog status`: candidate conversations, the verified conversation (account, session, pane) proven from pane, terminal, harness and native session, using Left Undone's identity engine read-only.
  Origem: pedido-humano
  Referência: spec #49 and issue #53 (docs/issues/53-t29-list-status-identidade-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet subagent in .worktrees/T29, commit 533d122, integrated into drawers in e038bbf (one conflict in the SERVED list, resolved by the leader). Rust serves list and status; no Left Undone, outside Herdr, interactive choice and argparse-only args stay forwarded to Python. Risk for T41: SQLite via system libsqlite3 FFI. Session and leader_link not ported yet. rust/check.sh OK (parity 72/72 both modes); Python suites 855 tests per mode OK. Issue #53 still open: closing waits for Vini.
  Aceite:
    The criteria of issue #53.
- [x] 2026-11-30 T28 (#52) Serve `project-instructions` and `project-plan` from Rust
  ID: fa1b416f-e29f-4db0-9ec2-6603106ed685
  Resumo:
    Move the managed-instructions preview/check/apply and the JSON plan reader into the TODO drawer in Rust, sharing the snapshot/hash rule of the TODO.
  Origem: pedido-humano
  Referência: spec #49 and issue #52 (docs/issues/52-t28-project-instructions-plan-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet subagent in .worktrees/T28, commit c7c42ea, integrated into drawers in e6da492. Rust serves project-instructions and project-plan; help, usage errors and abbreviations stay forwarded to Python. rust/check.sh OK; Python suites 855 tests per mode OK after T29. Issue #52 still open: closing waits for Vini.
  Aceite:
    The criteria of issue #52.
- [x] 2026-11-30 T27 (#51) Serve `watchdog todo` from Rust (Base disk, TODO drawer)
  ID: 91a29ac2-9f3a-47b4-8264-a8cbe89143bd
  Resumo:
    Port the TODO drawer and the disk part of the Base so `watchdog todo` (read, validate, migration preview, render and apply) is served by Rust.
  Origem: pedido-humano
  Referência: spec #49 and issue #51 (docs/issues/51-t27-todo-em-rust.md); architecture in DRAWERS.md
  Execução:
    Sonnet subagent in .worktrees/T27, commit 215685c, integrated into drawers in e628f57. Rust serves todo validate/render; todo preview/apply stay forwarded to Python (they read the generation-1 run store). rust/check.sh OK (parity 24/24 both modes); Python suites 807 tests per mode OK. Issue #51 still open: closing waits for Vini.
  Aceite:
    The criteria of issue #51.
- [x] 2026-11-30 T26 (#50) Rust skeleton: forwarding binary, Herdr double, parity suite, architecture test
  ID: 57cb6f6f-fe1b-46c3-80c0-c61bb97459ea
  Resumo:
    Create the Cargo workspace with one crate per drawer (base, todo, identidade, entrega, despacho, curador, ui) plus the `watchdog` binary.
  Origem: pedido-humano
  Referência: spec #49 and issue #50 (docs/issues/50-t26-esqueleto-rust-encaminha-python.md); architecture in DRAWERS.md
  Execução:
    Sonnet subagent in .worktrees/T26 (branch watchdog/T26), commit 4a61dbc, integrated into drawers in f907fa5. rust/check.sh OK (parity 9/9 with Python and Rust); Python suites 792 tests per mode OK. Issue #50 still open: closing on GitHub waits for Vini.
  Aceite:
    The criteria of issue #50.
- [x] 2026-11-27 [Feature] Kit abre executor Claude ou Codex
  ID: ec768bf3-4e5d-419c-895a-e897549a60bb
  Resumo:
    `watchdog kit abrir` aceita --harness claude|codex e --modelo; padrão pela linha opcional "Harness dos executores" do Dispatch, senão codex.
  Origem: pedido-humano
  Referência: docs/dispatch.md (CLI do kit do líder)
  Execução:
    Feito direto pelo líder Claude (w0:p1) na worktree kit-harness, commit b2e0ad9, integrado em 02de226. Exemplos do dispatch sem w11. Testes: 777 por modo, 7 ignorados. Teste real pendente: abrir T24 com Haiku.
  Aceite:
    Com --harness claude --modelo claude-haiku-5-5, o kit inicia Claude Haiku no pane, confirma o harness e o contrato informa o par; Codex continua o padrão.
- [x] 2026-11-26 T20 (#42) Preparar projeto novo com a regra e o gatilho do TODO
  ID: e6ae5354-2679-462f-94b0-0983ece6b9dc
  Resumo:
    Preparar projeto novo com a regra e o gatilho do TODO.
  Origem: pedido-humano
  Referência: docs/pesquisa-regra-do-todo-2026-11-26.md e issue #42 (docs/issues/42-preparar-projeto-com-regra-todo.md)
  Execução:
    Bloqueado por: T16 (#38), T17 (#39).
    Concluído: executor Codex w11:p18 (commit 7f6dd8c), integrado em 93e7238. watchdog project-instructions preview/apply passa a instalar o ponteiro ### TODO, docs/agents/todo.md e o gatilho no issue-tracker.md, com aviso se o tracker faltar. Testes: 772 por modo, 7 ignorados.
  Aceite:
    Num projeto sem esses arquivos, a preparação cria só o que falta, com prévia e confirmação.
    Arquivos existentes nunca são sobrescritos. Seção ausente é acrescentada.
    Sem `docs/agents/issue-tracker.md`, a preparação avisa para rodar `/setup-matt-pocock-skills` e não inventa o arquivo.
    Testes isolados cobrem criação, preservação e aviso.
- [x] 2026-11-26 T16 (#38) Regra do TODO: um item por ticket, criado no /to-tickets
  ID: 1bf9aa52-7c42-413f-81c4-ec054474ed41
  Resumo:
    Regra do TODO: um item por ticket, criado no /to-tickets.
  Origem: pedido-humano
  Referência: docs/pesquisa-regra-do-todo-2026-11-26.md e issue #38 (docs/issues/38-regra-todo-um-item-por-ticket.md)
  Execução:
    Liberado.
    Concluído: docs/agents/todo.md reescrito (um item por ticket, seção Como escrever cada tipo) e modelos docs/templates/agents-todo.md e todo.md; preâmbulo do TODO virou uma linha.
  Aceite:
    `docs/agents/todo.md` diz: um item por ticket com título `Tn (#issue) título`, `Referência:` com a spec e a issue, e dependências em `Execução: Bloqueado por: Tn (#issue).`
    Os tipos `[Bug #n]`, `[Feature]` e `[Verificação]` continuam valendo para o que não é ticket. O prefixo `[Spec #n]` deixa de existir como item.
    `docs/templates/agents-todo.md` e `docs/templates/todo.md` seguem a mesma regra. O preâmbulo do `TODO.md` vira uma linha que aponta para `docs/agents/todo.md`.
    `watchdog todo validate --repo .` passa.
- [x] 2026-11-26 T17 (#39) Gatilho do TODO no docs/agents/issue-tracker.md
  ID: c0e90ca1-adbe-4bfd-ada9-1ab2c131510e
  Resumo:
    Gatilho do TODO no docs/agents/issue-tracker.md.
  Origem: pedido-humano
  Referência: docs/pesquisa-regra-do-todo-2026-11-26.md e issue #39 (docs/issues/39-gatilho-todo-no-issue-tracker.md)
  Execução:
    Bloqueado por: T16 (#38).
    Concluído: Gatilho na seção 'publish to the issue tracker' de docs/agents/issue-tracker.md; modelo em docs/templates/issue-tracker-todo.md; nenhuma skill editada.
  Aceite:
    `docs/agents/issue-tracker.md` deste repositório manda, depois de publicar os tickets, criar ou atualizar o `TODO.md` conforme `docs/agents/todo.md`: um item por ticket, na ordem das dependências.
    Um modelo dessa seção fica em `docs/templates/`, para copiar em projetos preparados para o Watchdog.
    Nenhum arquivo em `~/.agents/skills` é editado.
- [x] 2026-11-26 T18 (#40) Converter as specs #24 e #25 do TODO nos tickets #26, #27 e #28
  ID: 3abbcc32-cb2f-4282-ab9f-8424e89a7327
  Resumo:
    Converter as specs #24 e #25 do TODO nos tickets #26, #27 e #28.
  Origem: pedido-humano
  Referência: docs/pesquisa-regra-do-todo-2026-11-26.md e issue #40 (docs/issues/40-converter-specs-24-25-em-tickets.md)
  Execução:
    Bloqueado por: T16 (#38).
    Concluído: [Spec #25] virou T21 (#26) e T22 (#27, Bloqueado por T21); [Spec #24] virou T23 (#28). classify() confirma T22 esperando T21.
  Aceite:
    `[Spec #25] Trocar a pasta dos painéis` vira os itens dos tickets #26 e #27, com o #27 `Bloqueado por: #26` no formato aceito.
    `[Spec #24] Botões de skill` vira o item do ticket #28.
    Os IDs dos itens antigos não são reaproveitados. `watchdog todo validate --repo .` passa e o Tasks mostra os itens.
- [x] 2026-11-26 T19 (#41) Atualizar o diagrama regra-todo para o gatilho no /to-tickets
  ID: 364c9718-c8fa-4366-86b5-d2a5ff670384
  Resumo:
    Atualizar o diagrama regra-todo para o gatilho no /to-tickets.
  Origem: pedido-humano
  Referência: docs/pesquisa-regra-do-todo-2026-11-26.md e issue #41 (docs/issues/41-diagrama-regra-todo-to-tickets.md)
  Execução:
    Bloqueado por: T16 (#38), T17 (#39).
    Concluído: workflow/archify/regra-todo.html refeito: TODO nasce no /to-tickets pelo issue-tracker.md; finalize do Archify passou nas quatro verificações.
  Aceite:
    O TODO sai de `/to-spec` e passa a nascer em `/to-tickets`, pelo gatilho em `docs/agents/issue-tracker.md`.
    O diagrama mostra `docs/agents/todo.md` como regra, os modelos em `docs/templates` e o global só com o git-todo e a linha de ponteiro.
    O `finalize` do Archify passa em todas as verificações.
- [x] 2026-11-26 [Feature] Regra do TODO por projeto em docs/agents/todo.md
  ID: 8492d3f9-f93b-4f10-a327-2ad23727b08d
  Resumo:
    Tipos, formato watchdog_todo, quem cria o TODO em cada etapa (grill, to-spec, to-tickets) e arquivos obrigatórios passam a viver no projeto; o global ficou só com o git-todo e uma linha que aponta para docs/agents/todo.md.
  Origem: pedido-humano
  Referência: docs/agents/todo.md; modelos docs/templates/agents-todo.md e docs/templates/todo.md; diagrama workflow/archify/regra-todo.html
  Execução:
    Globais conferidos por diff (cópias em .watchdog/run/2026-11-26/globais-antes/). oracle, left-undone-herdr e omarchy-bar-groups não têm docs/agents/todo.md e seguem só o git-todo.
  Aceite:
    Projeto sem docs/agents/todo.md segue a regra git-todo de antes; este projeto segue docs/agents/todo.md.
- [x] 2026-11-26 T14 (#15) Aceite manual
  ID: 82e42465-81ee-4d70-9f7b-72f856cf71b9
  Resumo:
    o Vini testa /clear no Claude e no Codex, handoff Claude e Codex, uma rodada real A/B/C e o code review com as abas.
  Origem: pedido-humano
  Referência: spec #1 e issue #15 (docs/issues/)
  Execução:
    Aceite humano iniciado. As 13 dependências técnicas da #15 estão fechadas. A revisão R1 abriu dois revisores na aba Code Review e a correção na aba seguinte (R1-Correcao-fechamento.md).
    No Codex, o /clear deixou a sessão antiga no painel. A recuperação manual por CLI foi registrada às 17h15. Às 18h43 o Religar pela skill confirmou a nova conversa no mesmo pane. Conferidos os 15 integrantes na mesma ordem, base, modos e meta. O Progress mostra 14 de 15; no histórico da conversa de destino só entraram a invocação e a definição da skill durante a tentativa. Evidências em .watchdog/run/2026-11-25/T14-retomada-aceite-real.json.
    Próxima etapa com Vini: em uma sessão de aceite do Claude vinculada ao Tasks, observar o painel antes e depois de /clear. Ainda faltam a troca Claude ↔ Codex pelos dois prefixos e a rodada real A/B/C. O resultado negativo do acompanhamento automático no Codex continua registrado.
    Preparação em 26/11: estado da aba e do grupo guardado em .watchdog/run/2026-11-26/T14-antes-de-vincular-Claude-163725.json.
    Aceite em 26/11 no projeto descartável test-watchdog-erase (w14): /clear no Claude manteve o painel e seguiu sozinho de 293f2207 para 15dbea79; rodada A/B/C terminou 3 de 3 (T1 ed1c5b7, T2 7a4e29b, T3 353c810, 12 testes OK) com T2 esperando T1 e T3 aguardando a decisão do Vini. Direções Claude ↔ Codex confirmadas pelo Vini. Achados viraram as issues #29 a #35. Evidências em .watchdog/run/2026-11-26/T14-w14-*.json.
  Aceite:
    /clear no Claude e no Codex mantém o painel. Handoff Claude para Codex com Religar mostra $; Codex para Claude volta a /. Rodada real com A livre, B dependente de A e C dependente do Vini termina com o aviso certo. O code review abre as duas abas e a correção em aba nova.

- [x] Validar as sugestões do curador
  ID: a7b83b35-b133-451a-bbd7-85c7477bd849
  Resumo:
    Avaliar propostas reais de conclusão e bloqueio, mantendo a confirmação do usuário.
  Origem: legado-nao-confirmado
  Execução:
    Em 25/11, conferidas as duas citações da revisão 5577d0ee6db9 no turno Codex 01a1efe4-3d4a-7970-afc1-ca91953fac92. O curador propôs concluir e bloquear a mesma tarefa. Ao reavaliar a resposta completa, o validador reteve ambas. Na revisão 2b1131967a14, turno 01a20909-cf6, também reteve um bloqueio com contexto contraditório. Nenhuma proposta foi aplicada. Os 36 testes de curadoria passaram, incluindo confirmação e revalidação.
  Aceite:
    Demonstrar com evidência verificável o resultado já solicitado: avaliar propostas de conclusão e bloqueio em conversas reais, mantendo obrigatória a confirmação do usuário.
- [x] Registrar pedidos durante a conversa
  ID: 4f9fae9f-54e0-49c4-9700-8f2e90929246
  Resumo:
    manter os pedidos claros do usuário no arquivo do projeto enquanto a conversa acontece, sem esperar um commit.
  Origem: legado-nao-confirmado
  Execução:
    Resumo: manter os pedidos claros do usuário no arquivo do projeto enquanto a conversa acontece, sem esperar um commit.
    O líder registra os pedidos claros antes de commit; ideias dos agentes ficam identificadas separadamente como sugestões, sem virarem pedidos aprovados automaticamente.
    Ler o mesmo TODO.md, sem uma segunda lista de tarefas; detectar alterações e conflitos antes de aplicar atualizações. Regras gerais pertencem ao AGENTS.md e instruções específicas ficam na tarefa.
    Aceite: líder e painel compartilham a mesma fonte, com conflitos visíveis e sugestões distinguíveis de pedidos.
    Verificação: O pedido Trocar pasta foi registrado durante a conversa como pedido-humano no TODO lido pelo Tasks. tests/test_todo_format.py cobre sugestao-agente e recusa de edição obsoleta.
  Aceite:
    líder e painel compartilham a mesma fonte, com conflitos visíveis e sugestões distinguíveis de pedidos.
- [x] Ler planos do projeto
  ID: e3d9935a-b4c3-4256-b3a5-f0fa08dffe24
  Resumo:
    transformar um plano explícito do projeto em instruções delimitadas para as tarefas, sem reler o histórico inteiro das conversas.
  Origem: legado-nao-confirmado
  Execução:
    Resumo: transformar um plano explícito do projeto em instruções delimitadas para as tarefas, sem reler o histórico inteiro das conversas.
    Verificação: docs/project-plans.md e tests/test_project_plans.py. O leitor gera contratos a partir do plano explícito e verifica IDs, escopo e mudanças de conteúdo.
  Aceite:
    Demonstrar com evidência verificável o resultado já solicitado: transformar um plano explícito do projeto em instruções delimitadas para as tarefas, sem reler o histórico inteiro das conversas.
- [x] Descobrir arquivos criados pela IA
  ID: bad09fc3-a213-4fa6-9877-a33a7cf65aa4
  Resumo:
    descobrir e resumir automaticamente arquivos criados ou alterados pela IA, preservando o vínculo funcional com Yazi.
  Origem: legado-nao-confirmado
  Execução:
    Resumo: descobrir e resumir automaticamente arquivos criados ou alterados pela IA, preservando o vínculo funcional com Yazi.
    Verificação: docs/artifact-discovery.md, tests/test_artifacts.py e tests/test_artifacts_yazi.py. Conferidas a descoberta por conversa e a abertura do arquivo no Yazi por teclado e mouse.
  Aceite:
    Demonstrar com evidência verificável o resultado já solicitado: descobrir e resumir automaticamente arquivos criados ou alterados pela IA, preservando o vínculo funcional com Yazi.
- [x] Preservar o progresso do projeto
  ID: 7b33fb64-2f30-4140-b9bb-e09d5095011b
  Resumo:
    manter um histórico durável de conclusões para acompanhar o progresso entre edições do TODO.
  Origem: legado-nao-confirmado
  Execução:
    Resumo: manter um histórico durável de conclusões para acompanhar o progresso entre edições do TODO.
    Verificação: docs/project-progress-history.md e tests/test_project_history.py. O histórico registra transições por UUID e recupera gravações interrompidas.
  Aceite:
    Demonstrar com evidência verificável o resultado já solicitado: manter um histórico durável de conclusões para acompanhar o progresso entre edições do TODO.
- [x] Testar uma execução real completa
  ID: b6cb93d7-46ca-4f00-8d4d-ce3ac0dce6fe
  Resumo:
    confirmar uma tarefa real no novo fluxo Orchestrate e acompanhar seu progresso de ponta a ponta.
  Origem: legado-nao-confirmado
  Execução:
    Resumo: confirmar uma tarefa real no novo fluxo Orchestrate e acompanhar seu progresso de ponta a ponta.
    Verificar em Progresso as etapas Preparando → Executando → Verificando → Aguardando aprovação.
    Verificação: Run cb0a2492-8455-45ed-ba2b-1b3b39638fdb. O verificador encontrou as quatro etapas em ordem, com QA do candidato ae529e2 e integração confirmada.
  Aceite:
    Demonstrar com evidência verificável o resultado já solicitado: confirmar uma tarefa real no novo fluxo Orchestrate e acompanhar seu progresso de ponta a ponta.
- [x] 2026-11-25 T15 (#16) Fila travada no pane do líder
  ID: 184d02f0-64ad-48c1-9af4-c75d8fd5d1d2
  Resumo:
    Detectar dois minutos sem progresso, preservar a entrega e avisar o líder pelo pane.
  Origem: pedido-humano
  Referência: Spec #1 e issue #16 (docs/issues/16-t15-fila-travada.md).
  Execução:
    Implementar em worktree própria na integração após a correção da revisão R1.
  Aceite:
    Aviso único, cópia preservada, fila retomada e estado visível no Tasks. Ver critérios e seção aprovada na issue.
- [x] 2026-11-25 T13 (#14) Pergunta pendente e meta encerrada
  ID: 595712f8-ab5f-4540-b943-940648397038
  Resumo:
    faixa de pergunta de X aguarda você, faixa fixa de fim com resumo e notificação no desktop nos dois casos.
  Origem: pedido-humano
  Referência: spec #1 e issue #14 (docs/issues/)
  Execução:
    Bloqueado por: T6 (#7), T11 (#12).
  Aceite:
    Pergunta para o Vini mostra a faixa e dispara a notificação. Meta encerrada mostra a faixa fixa até o próximo despacho e dispara a notificação. O aviso final do líder segue o formato concluídas com evidência e bloqueadas com motivo e próximo passo.
- [x] 2026-11-25 T6 (#7) Trava por pane e aviso do executor
  ID: bc16b8da-9694-472d-8f6d-1d7ffb994683
  Resumo:
    toda escrita no pane do líder passa por uma trava; comando de aviso pronto/BLOQUEIO para executores.
  Origem: pedido-humano
  Referência: spec #1 e issue #7 (docs/issues/)
  Execução:
    Bloqueado por: T1 (#2).
  Aceite:
    Dois avisos simultâneos chegam como duas mensagens inteiras. Um texto do Tasks e um aviso simultâneos não se misturam. O comando de aviso aceita pronto (commit, testes, resumo) e BLOQUEIO (dúvida). O padrão do dispatch passa a usar esse comando no contrato. Testes no ponto de teste B com Herdr falso cobrem os cenários.
- [x] 2026-11-25 T12 (#13) Code review em duas abas
  ID: fdc62343-7c2f-4cfc-99de-347a7cf816e5
  Resumo:
    botão code-review com a base do grupo; aba Code Review com Standards e Spec pelo kit; lado a lado; correção em aba nova após o ok.
  Origem: pedido-humano
  Referência: spec #1 e issue #13 (docs/issues/)
  Execução:
    Bloqueado por: T7 (#8), T8 (#9).
  Aceite:
    O botão sai com a base do grupo e a branch de integração, editáveis. O padrão traz os contratos-modelo de Standards e Spec. Os relatórios ficam na pasta de execução do projeto. A correção abre numa aba nova só depois do ok.
- [x] 2026-11-25 T11 (#12) Seção AGENTES no Progress
  ID: 8d30059f-5d67-4f25-81ed-c09fd01c5eb3
  Resumo:
    sempre visível, sem botão: líder e executores com estado, contexto ao vivo e checagem inicial; tarefas que esperam ou dependem do Vini.
  Origem: pedido-humano
  Referência: spec #1 e issue #12 (docs/issues/)
  Execução:
    Bloqueado por: T8 (#9).
  Aceite:
    O líder e cada executor registrado aparecem com pane, estado e contexto ao vivo. A checagem inicial aparece na linha do executor. Tarefas que esperam outra ou dependem do Vini aparecem sem pane. A seção não tem botão e não envia nada.
- [x] 2026-11-25 T10 (#11) Vínculo que acompanha o líder
  ID: 7fc2a094-f6c5-4838-b6f3-2f144bae2dd0
  Resumo:
    /clear no mesmo pane segue sem aviso; troca de harness troca os botões e avisa; tecla Religar; reenviar a meta depois do /clear.
  Origem: pedido-humano
  Referência: spec #1 e issue #11 (docs/issues/)
  Execução:
    Bloqueado por: T7 (#8).
  Aceite:
    /clear no Claude mantém o vínculo sem aviso. /clear no Codex mantém o vínculo sem aviso. Troca de harness troca os prefixos e mostra o aviso. Religar liga o painel ao pane escolhido. Outro pane ou sessão antiga ainda viva não é seguido sozinho. Reenviar a meta digita a meta do grupo atual.
- [x] 2026-11-25 T8 (#9) Kit do líder: abrir executor e fechar tarefa
  ID: b50f11f9-edf0-4402-9061-33885c8e1436
  Resumo:
    abrir executor em worktree e aba da leva, rodapé comum do contrato, pasta de execução no projeto, fechar issue com cópia local.
  Origem: pedido-humano
  Referência: spec #1 e issue #9 (docs/issues/)
  Execução:
    Bloqueado por: T6 (#7).
  Aceite:
    Abrir executor cria a worktree e a branch a partir da integração e o pane na aba da leva. Tarefas liberadas depois entram na aba da leva de que dependiam, enquanto houver espaço. O executor aberto fica registrado para o painel, com tarefa e pane. Modelo e esforço vêm da seção Dispatch do projeto. Fechar tarefa comenta e fecha a issue e atualiza a cópia local. O padrão do dispatch passa a citar o kit, a checagem aos 2, 3 e 4 minutos e o merge da integração antes do aviso. Testes no ponto de teste B cobrem abrir e fechar.
- [x] 2026-11-25 T5 (#6) Implementar aqui
  ID: 0270c2fe-4bf9-4c92-b1ff-06cde89a21b6
  Resumo:
    segundo modo de despacho, em que o próprio líder implementa numa worktree própria e faz merge na integração.
  Origem: pedido-humano
  Referência: spec #1 e issue #6 (docs/issues/)
  Execução:
    Bloqueado por: T1 (#2).
  Aceite:
    A prévia mostra qual modo foi escolhido. Implementar aqui digita a meta com o texto de implementar nesta sessão. O padrão do dispatch descreve o modo Implementar aqui e o uso de worktree pelo líder. O grupo soma igual ao Despachar.
- [x] 2026-11-25 T9 (#10) Skill e botão merge-danger
  ID: 28d47bb7-865e-44f9-9c45-ce72d2baa1c1
  Resumo:
    skill nova que classifica porta e raio da integração e devolve integra, revisar ou não integrar; botão na faixa.
  Origem: pedido-humano
  Referência: spec #1 e issue #10 (docs/issues/)
  Execução:
    Bloqueado por: T7 (#8).
  Aceite:
    A skill fica instalada para Claude e Codex. O botão aparece na faixa com o prefixo do harness. A resposta lista porta, raio e decisão por parte. Itens da lista de "sempre mão única" do projeto saem sempre como porta única.
- [x] 2026-11-25 T3 (#4) Despacho com meta ativa e zerar o grupo
  ID: 052f8c88-b706-4299-8624-9ce1ac07ffff
  Resumo:
    com meta ativa, enviar só "Grupo atualizado: +…"; zerar sozinho quando tudo está concluído e chega novo despacho; tecla para zerar à mão.
  Origem: pedido-humano
  Referência: spec #1 e issue #4 (docs/issues/)
  Execução:
    Bloqueado por: T1 (#2).
  Aceite:
    Com meta ativa, despachar D, E e F digita só "Grupo atualizado: +D, +E, +F" e o grupo passa de 3 para 6. Com todo o grupo concluído, o próximo despacho começa um grupo novo e uma base nova. Com tarefa aberta no grupo, o próximo despacho soma. Zerar à mão esvazia o grupo e a próxima prévia volta a ser a meta. A prévia mostra qual dos dois textos será enviado.
- [x] 2026-11-25 T7 (#8) Faixa de skills do Matt
  ID: 43ab9d91-244f-45d3-8185-29c844e2de7c
  Resumo:
    botões só das skills instaladas para o harness do líder, com / no Claude e $ no Codex, prévia editável e aviso de tracker sem cópia local.
  Origem: pedido-humano
  Referência: spec #1 e issue #8 (docs/issues/)
  Execução:
    Bloqueado por: T1 (#2).
  Aceite:
    Líder Claude mostra /to-spec e líder Codex mostra $to-spec. Skill não instalada para aquele harness não aparece. O texto pode ser editado antes do Enter. to-tickets vem com a referência da spec quando o painel a encontra. Tracker sem a seção de cópia local mostra o aviso.
- [x] 2026-11-25 T4 (#5) Prévia que classifica a seleção
  ID: ab2a4cc9-bd50-4311-8733-942263533c3a
  Resumo:
    classificar cada tarefa (livre, espera outra, espera fora da seleção, depende do Vini); bloquear quando nada pode começar; avisar projeto sem Dispatch ou sem import no CLAUDE.md.
  Origem: pedido-humano
  Referência: spec #1 e issue #5 (docs/issues/)
  Execução:
    Bloqueado por: T1 (#2).
  Aceite:
    A prévia mostra a classificação de cada tarefa selecionada. Sem nenhuma tarefa livre, nada é enviado até o Vini escolher incluir, cancelar ou mandar assim mesmo. Incluir a dependência acrescenta a tarefa bloqueadora à seleção. Projeto sem seção Dispatch ou sem import no CLAUDE.md mostra um aviso, sem impedir o envio.
- [x] 2026-11-25 T1 (#2) Despachar a seleção com a meta do grupo
  ID: 69bef575-046d-43ab-99de-89c91bea4782
  Resumo:
    primeira versão ponta a ponta: Despachar com prévia digita a meta curta que aponta para o grupo; o grupo soma e deduplica; anota a base da integração; o g sai.
  Origem: pedido-humano
  Referência: spec #1 e issue #2 (docs/issues/)
  Execução:
    Sem bloqueio; pode começar.
  Aceite:
    Despachar A, B e C sem meta ativa digita a meta curta no pane do líder, com Enter, e o grupo do Progress mostra 0 de 3. Despachar soma ao grupo existente e uma tarefa já presente não conta duas vezes. No primeiro despacho de um grupo, a ponta da branch de integração do projeto fica anotada como base. A meta cita pelo nome o padrão do dispatch e a seção Dispatch do AGENTS.md. O padrão do dispatch existe com as regras acordadas na spec (executor por tarefa, worktree, aviso, espera sem polling, checagem de spec, integração só no checkout principal, aviso final). A ação antiga de gravar o grupo à mão não existe mais. Testes no ponto de teste A cobrem os cenários acima.
- [x] 2026-11-25 T2 (#3) Nomes Review Curator e Verify Leader
  ID: 87c5ccbf-3c5d-47e7-9ff7-2d253c321d9e
  Resumo:
    renomear Review para Review Curator e Verificar para Verify Leader no Tasks, no README e nos testes.
  Origem: pedido-humano
  Referência: spec #1 e issue #3 (docs/issues/)
  Execução:
    Sem bloqueio; pode começar.
  Aceite:
    O Tasks mostra Review Curator e Verify Leader nos botões, dicas e prévias. O README usa os nomes novos. Os testes do Tasks passam nos dois modos de controles.
- [x] 2026-11-25 Brainstorm do Watchdog como painel do long run, setup das skills do Matt, spec #1 e tickets T1–T14 publicados
  ID: f14cf1e7-f4e0-42dc-9482-22f8a43b93b9
  Resumo:
    decisões D1–D23 sintetizadas na spec #1; T1–T14 como sub-issues com bloqueio nativo e cópia em docs/issues/; GLOSSARY.md, AGENTS.md e CLAUDE.md criados.
  Origem: pedido-humano
  Execução:
    Spec #1 e issues #2–#15 em viniabdalla/herdr-watchdog.
  Aceite:
    Spec e tickets visíveis no GitHub e no Tasks; grupo T1–T14 no Progress.
- [x] Melhorar o painel de agentes
  ID: 5daa552a-b547-441a-b2f2-12976b061e72
  Resumo:
    mostrar agentes verificados do projeto, histórico cronológico de tarefas e contexto restante quando disponível.
  Origem: pedido-humano
  Execução:
    Resumo: mostrar agentes verificados do projeto, histórico cronológico de tarefas e contexto restante quando disponível.
    Gossip congelado: não adicionar canais ou novas integrações. Exibir o painel Herdr verificado de cada agente e sua tarefa mais recente em português simples, com suporte posterior a inglês.
    Indicar indisponibilidade quando não houver telemetria real de contexto. Manter Arquivos ao lado, destacar arquivos vinculados às tarefas e preservar a conexão com Yazi.
    Aceite adicional: para duas sessões do mesmo projeto, mostrar uma linha por agente, com papel, diretório de trabalho e endereço Herdr (workspace e painel) verificados por sessão.
  Aceite:
    Com duas sessões no mesmo projeto, identificar cada agente pelo papel, diretório e painel Herdr. Conferir o histórico de tarefas e a disponibilidade da leitura de contexto por sessão.
- [x] Simplificar a lista de tarefas
  ID: 944eefe8-edd3-41fa-b35f-e748d3c91681
  Resumo:
    mostrar somente o título na lista e abrir, pela setinha, apenas um resumo simples do que será feito e da situação atual.
  Origem: legado-nao-confirmado
  Execução:
    Resumo: mostrar somente o título na lista e abrir, pela setinha, apenas um resumo simples do que será feito e da situação atual.
    Não repetir o nome do projeto dentro dele. Manter instruções técnicas disponíveis no envio ao executor, fora da visualização simples; depende do formato único de tarefas.
    Aceite: a expansão não expõe o bloco técnico; uma tarefa em andamento só indica agente executando quando houver evidência ao vivo.
    Entrega verificada em 2026-11-18: lista com títulos e setinha; clique/Enter e setas expandem/recolhem Resumo e Situação. Checkbox seleciona separadamente. Instruções técnicas continuam completas no envio. Testes de mouse e teclado em PTY, painel estreito e proteção de execução por UUID. Suíte: 355 testes sem falhas, 7 opt-in ignorados. Painéis Tarefas e Progresso recarregados nos terminais existentes e conferidos ao vivo; formato v1 adotado neste projeto com histórico preservado.
  Aceite:
    a expansão não expõe o bloco técnico; uma tarefa em andamento só indica agente executando quando houver evidência ao vivo.
<!-- watchdog-history:begin -->
- [x] 2026-11-18 Padronizar o arquivo de tarefas
  Resumo: reunir em um único TODO.md por projeto tudo o que a pessoa precisa entender e o executor precisa receber, sem perder o histórico.
  Definir ID estável, título humano curto, resumo do que será feito e seu benefício, estado e instruções técnicas com critérios de aceite no mesmo arquivo.
  Implementar leitura determinística por código e validação de esquema. Planejar compatibilidade e migração dos arquivos atuais, preservando histórico e tratando mudanças de identidade explicitamente, sem invalidar execuções silenciosamente.
  Aceite: títulos e detalhes podem mudar sem perder a identidade estável; arquivos antigos e execuções existentes têm tratamento explícito. A sintaxe atual continua valendo até essa implementação.
  Entrega validada em 2026-11-18: formato versionado com UUID fixo, campos separados e validação determinística; contratos novos por identidade estável com revisão explícita de conteúdo alterado; compatibilidade com contratos antigos; comandos todo validate/preview/render/apply, migração com backup, histórico literal e bloqueio por execução afetada, e troca explícita de identidade com registro.
  Verificação: suíte de 347 testes sem falhas, 7 opt-in ignorados; testes de integração em Git temporário e revisão pelo líder. O TODO real permanece no formato antigo; a conversão exige prévia revisada. Interface simples, tradução e registro automático de pedidos continuam em suas tarefas próprias.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-18 Painéis voltam após reinício do Herdr: `watchdog` reconhece os painéis restaurados (IDs de terminal novos) e religa Artifacts e Files; Clean sessions concluído vira uma linha que some em 10 min.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-18 Líder junta o trabalho sozinho: quando o QA aprova, o líder recebe o comando de aprovação, e aprovar junta o trabalho aprovado na branch do projeto (fast-forward ou merge) e envia para o origin; conflito desfaz tudo e diz para pedir ao worker um rebase. O usuário não precisa mais olhar branches. 316 testes passaram.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-18 Limpeza de sessões sem travas: arquivos fora da lista não travam mais (ficam intactos, sem commit, e aparecem na tela); o formulário já lista os arquivos pendentes; `c` sobre uma operação parada oferece repetir (y, sem refazer passos já feitos) ou fechar (x, mantendo a evidência); painéis reabertos pelo Herdr após reinício são reconhecidos na transferência. Validado ao vivo: operação f6e2e141 transferiu a liderança para wD:p1P. 312 testes passaram.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-17 Correções do fluxo: Orchestrate mostra alterações pendentes e salva um commit local de controle antes da solicitação; execuções esquecidas são marcadas como paradas (Stalled) e encerradas em Progresso (x) ou automaticamente quando aceitas no TODO; ideias e reordenação do TODO não bloqueiam mais o lançamento; estados de execução Preparando/Executando/Verificando/Aguardando/Precisa de decisão (Preparing/Running/Verifying/Waiting/Needs decision); relatórios atrasados ou substituídos permanecem no histórico; o painel fechado do líder volta a ser acompanhado após `codex resume`. 306 testes passaram.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-17 Ponto de controle do Orchestrate: mostrar alterações e novos arquivos do projeto na confirmação e salvar um commit local autorizado antes do lançamento, sem push automático.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-17 Correção ao vivo da limpeza de sessões: sucessor iniciado com `--yolo`; a operação f486dba6-d4aa-4c76-8de6-825fd47737ef concluiu o recebimento automático pelo sucessor com aceitação no ai-memory pelo ID exato, liberação explícita do antecessor e transferência do vínculo do Watchdog para a sessão 01a1ec04-f266-74c1-a435-78501c4286a7 no ponto de controle 1e9b0110701cc277b9c0bde46fcff1dfbf8dc30d. Todos os 50 testes direcionados passaram na verificação. Tentativas bloqueadas anteriores, incluindo a rejeição de aprovação f356165e e a aceitação bem-sucedida posterior, permanecem preservadas como evidência histórica.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-17 Fluxo de limpeza de sessões: automatizar a divisão verificada no Herdr, a inicialização de um novo líder, a entrega delimitada de contexto e o recebimento explícito no backend de passagem de contexto; expor uma ação clara na interface. Reutilizar o procedimento observado ao vivo, preservar os limites entre os modos nativo e legado e manter os agentes atuais intactos. A passagem de contexto apenas pela camada de comandos não conclui esta tarefa.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-17 Escopo da execução: validar somente as tarefas selecionadas para uma execução, evitando que edições não relacionadas do TODO bloqueiem o trabalho ativo; preservar as verificações de identidade, Git e QA da versão candidata exata.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-17 Camada de comandos para passagem de liderança: exportação delimitada, prévia e adoção nativas explícitas e proteções de finalidade da sessão limpa; P1 corrigido e aprovado de forma independente em 0e7125f. Suíte da máquina: 222 testes, sem falhas, 7 ignorados. Execuções reais no Gossip legado continuam restritas à exportação; isso não conclui o fluxo da interface.
<!-- watchdog-history:end -->
<!-- watchdog-history:begin -->
- [x] 2026-11-17 Transporte nativo: entrega na caixa de entrada do Codex para a conversa exata, relatórios locais duráveis, proteção contra duplicatas e verificações de recuperação; aprovado de forma independente em 2cf8d68 com uma prova real de entrega e relatório.
<!-- watchdog-history:end -->
<!-- watchdog-migration: {"ids": {"00eb1de35a1fcf96ba66903b7c2c6b2c697960ef9c55aa5cd9104961bf157203": "4f9fae9f-54e0-49c4-9700-8f2e90929246", "023155d8d2dcd83c61f20780b53b75cf0f3c04ca849177bf311dd3fda51b22de": "a7b83b35-b133-451a-bbd7-85c7477bd849", "05f311a3d386e819aa23f4007986db61b5f2c6a8c0e22725b98bd920f70f37bb": "ba3b21fa-c410-4952-8fe8-222a5bc6f9de", "0c691b1f22e9965e397819828b592d0c6328eae668a05d9309213878e4b3581b": "9f4cdfb9-3b30-4d69-a178-aa3ff61301a6", "1417483645f63b7001939bb37a557f3d41fad9e9306a0ca3632979ad2f662f1a": "944eefe8-edd3-41fa-b35f-e748d3c91681", "49fe617b823b415094f7eb794334249316c8c6ef64e3c4a3f9216df359caa194": "e3f85c0d-2191-449c-a650-95e52a95c3e2", "51d9accd180b87bf76f9b1c704bdc5189c5e41bdcb2a01ae82db15b6e6a210e6": "bad09fc3-a213-4fa6-9877-a33a7cf65aa4", "556d274e78555a5b8dc61947d2c529e09e6b8204f98f0bb41edbbabfa2d72612": "7b33fb64-2f30-4140-b9bb-e09d5095011b", "66f82084ab40c4c5917f1005f62d039b01ddc96f75dc5f34d8cdad85bfb5f3b3": "b6cb93d7-46ca-4f00-8d4d-ce3ac0dce6fe", "71c1026b3f651ebe86e004425c3e33c84341a4d0ab82f2122ae026da94b4d98f": "cfd2e586-f9a2-413f-b9cc-5598ef64970d", "7253bfbdd6948564b09e933528b41fe3ad8800965649d9ed048d298570683593": "56b84864-b28d-4a82-b341-84b8d3545e3e", "7a2b326088b99377fe188f731d14a825d4640ac16a0c41dc92c56e960e1a6dea": "5daa552a-b547-441a-b2f2-12976b061e72", "861b1d2f695313a6353823e5f8b17da9d07d04562d24c0b6add0e81991e3dcb4": "e3d9935a-b4c3-4256-b3a5-f0fa08dffe24"}, "kind": "legacy", "source_digest": "4e64080060c73cee838740ab2d6995f6a1b00ca37e1efca967362834b5124c90", "version": 1} -->
