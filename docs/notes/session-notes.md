# Session Notes · herdr-watchdog

Legenda: 🟢 feito · 🟡 em andamento · 🔴 precisa de você

## 📒 Ledger
- 🟢 03/12 23:07 · T39 e T40 despachados
- 🟢 03/12 23:30 · ticket T59: líder e executores
  registram cada tarefa no histórico
- 🟢 03/12 23:40 · T39 e T40 integrados
  (Artifacts, plugin e ações do Tasks em Rust)
- 🟢 04/12 00:17 · T41 integrado: Linux e macOS;
  Windows fica para depois
- 🟢 04/12 00:30 · T59 integrado; histórico ligado
- 🟢 04/12 00:58 · bateria completa de testes limpa
- 🟢 04/12 manhã · a main virou o Watchdog
  instalado; painéis dos outros projetos na main
- 🟢 04/12 manhã · Triagem: selo main/dev no
  Tasks e "Sugestões para o Tasks e o Progress"
- 🟢 04/12 tarde · Session Notes criadas; T60:
  o setup cria as notas nos outros projetos
- 🟢 04/12 tarde · /watchdog-cleanup voltou a
  funcionar
- 🟢 04/12 tarde · push da main (257d632)
- 🟢 04/12 noite · T61–T66 prontos na dev: selo
  no Tasks, aviso de Progress fechado, versões dos
  painéis, tecla das notas, tab-cleanup, fim dos
  falsos BLOQUEADOS
- 🟢 07/12 · nomes certos na barra:
  herdr-watchdog e watchdog-dev
- 🟢 07/12 · Tasks daqui consertado
- 🟢 07/12 · 4 tarefas novas: CPU dos painéis
  (T67), entregas só do projeto (T68),
  herdr-master sem líder (T69), Watchdog sem
  Left Undone (T70)
- 🟢 07/12 tarde · leva 1 juntada na dev:
  herdr-master volta a achar o líder (T69),
  painéis param de varrer tudo (T67), Tasks
  mostra só as entregas do projeto (T68)
- 🟢 07/12 tarde · testes quebraram ao juntar;
  uma rodada de correção consertou
- 🟢 07/12 tarde · issues #95 e #96 fechadas
- 🟢 07/12 tarde · T70 juntado: o Watchdog
  reconhece Claude e Codex sem o Left Undone
- 🟢 07/12 tarde · painéis leves: o aviso
  "Progress fechado" agora é por evento
  (sua decisão). Os 6 painéis somavam 1,05
  núcleo; agora 0,09. Issue #94 fechada
- 🟢 07/12 noite · leva 1 e T70 prontos na
  dev, todos os testes passando
- 🟢 07/12 noite · main atualizada e enviada
  (nas e GitHub), issues #94 a #97 fechadas
- 🟢 08/12 · T71: o setup agora escreve a
  regra de delegação (no Herdr só pelo kit;
  fora dele, subagentes; ticket simples o
  líder faz). Aplicado no homologacoes
- 🟢 07/12 tarde · pedido do Reorganize
  anotado na Triagem

## ▶ Próximo run do líder
Leva 1, as três juntas:
- T69 · herdr-master volta a achar o líder
- T67 · painéis param de gastar CPU
- T68 · Tasks mostra só as entregas do projeto
Depois, sozinha:
- T70 · Watchdog sem Left Undone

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

Durante as duas levas, a cada 10 min e depois de cada build Rust ou suíte de testes,
confira a carga da CPU (`uptime`, `ps -eo pid,etime,pcpu,args --sort=-pcpu | head`).
Encerre, pelo PID e nunca com pkill por padrão, só o que sobrou de testes desta
leva: processos de teste, painéis falsos, `cargo`/`rustc` órfãos e herdr de teste
sem pai. Não pare executores vivos, painéis reais nem conversas. Se a carga
seguir alta sem dono claro, pare e avise o Vini. Rode builds e suítes um de cada
vez, sob o `flock` do AGENTS.md.

Fica de fora: o bug do versions update-test e o Tasks em Rust (Triagem).
Não mexa no Left Undone nem no mod do Claude.
```

## 🔴 Precisa de você
1. 🔴 Apertar Enter no líder do
   tropico-homologacoes: 8 avisos parados.
2. 🟢 Colar o prompt acima numa sessão nova
   do líder.
3. 🟢 Dar ok para juntar na main e enviar,
   quando a leva terminar.
4. 🟢 Deixar o líder reiniciar os 6 painéis
   (wA, w3, w13) para medir a CPU do T67.
