---
number: 66
title: "Spec: Despacho sem bloqueio: envio pelo compositor vazio e vínculo pelo pane"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/66
blocked_by: []
updated: 2026-11-30
---

## Problem Statement

O Vini usa os botões do Tasks para levar uma seleção ao líder. Com um líder Claude, o despacho trava com frequência, e ele fica sem saber se a mensagem chegou.

O que acontece hoje, visto em quatro panes de líder entre 25 e 30 de novembro de 2026, todos Claude e todos com o mesmo erro (`Confirmação ausente após colar; reconciliação explícita necessária`):

- O Watchdog cola o texto no compositor do líder e depois lê a tela, exigindo encontrar o texto idêntico antes de dar Enter.
- A leitura não bateu por quatro motivos diferentes: um texto longo quebrado em várias linhas, um espaço especial depois do marcador do prompt, uma colagem longa que o Claude mostra como `[Pasted text #N]`, e um comando de barra que foi lido como compositor vazio.
- Quando a leitura não bate, o Watchdog não dá Enter, marca a entrega como incerta e congela a fila daquele pane até uma reconciliação manual.
- O aviso "Fila travada" é digitado no mesmo pane, cujo compositor está ocupado pelo texto parado, então o aviso também não chega.
- Se o Vini aperta Enter à mão, o líder começa a trabalhar, mas o grupo fica sem a meta registrada (bug #32).

O segundo problema é o vínculo. Hoje o Tasks se liga a uma conversa provada por seis dados (harness, conta, sessão, pane, terminal e processo) e reconfere tudo a cada envio. Quando a sessão é limpa, reaberta ou trocada, aparecem erros como "Conversation binding changed", "Conversation identity is unavailable; use Religar" e "O líder mudou", e o Vini precisa religar antes de seguir. O GLOSSARY já define Vínculo como "a ligação entre um painel e o pane do líder"; o código exige muito mais do que isso.

O Vini descreveu o que espera: ao clicar e confirmar, o texto vai para o pane do líder, o Enter é dado e a mensagem entra na fila do líder. Nada além disso deve impedir o despacho.

## Solution

**O envio faz ao compositor uma única pergunta de sim ou não: "está vazio?".** O Watchdog nunca mais compara o texto da tela com o texto enviado.

1. Antes de colar, espera o compositor do líder ficar vazio. Isso protege um rascunho que o Vini esteja digitando e vale também com o líder ocupado. Enquanto espera, o Tasks mostra que aguarda o compositor: é espera, não bloqueio.
2. Cola o texto e dá Enter, sem ler o que apareceu.
3. A entrega está consumida quando o compositor volta a ficar vazio. Se ainda há algo, dá Enter de novo, um número pequeno de vezes.
4. Se o texto continuar no compositor, a entrega fica **parada**: o Tasks e o Progress mostram isso, o Vini recebe uma notificação no desktop, e nada é digitado no pane. Quando o compositor esvaziar, por ação do Vini ou do líder, a entrega fecha sozinha como consumida e a meta é registrada no grupo.

Com isso deixam de existir a entrega incerta, a reconciliação manual e o aviso "Fila travada" digitado no pane. A fila de cada pane continua em ordem pela regra do passo 1: nada é colado em cima de texto que ainda está no compositor.

**O vínculo passa a ser o pane.** Quem estiver rodando no pane do líder é o líder. Se o Vini limpar a sessão, reabrir a conversa ou trocar Claude por Codex naquele pane, o Tasks continua ligado sem pedir nada. Trocar de líder é escolher outro pane. Os painéis que precisam do transcript (curador, Artifacts, Progress) perguntam qual conversa está no pane no momento de ler.

Não muda: a prévia com o texto exato e o pane do líder antes de enviar, a confirmação do Vini, a trava por pane, o registro do grupo e da meta, os textos entregues ao líder e aos executores, e os comandos do kit do líder.

Por fim, a spec prepara o rack para os painéis em Rust: o vocabulário do Herdr passa a morar numa gaveta só e cada gaveta declara os próprios subcomandos, para que os tickets T37 a T40 (#61 a #64) portem o comportamento novo, não o antigo.

## User Stories

1. Como Vini, quero que confirmar a prévia do Despachar (p) cole a meta no pane do líder e dê Enter, para que o despacho comece sem eu conferir nada no pane.
2. Como Vini, quero que um texto longo, quebrado em várias linhas no compositor do Claude, seja enviado, para que a meta de um grupo grande não trave.
3. Como Vini, quero que uma colagem que o Claude mostra como `[Pasted text #N]` seja enviada, para que o tamanho do texto não decida se o despacho funciona.
4. Como Vini, quero que os botões de skill (`/to-tickets`, `/grill-with-docs` e os demais) enviem o comando ao líder Claude, para que um comando curto não trave.
5. Como Vini, quero que o despacho a um líder ocupado entre na fila do próprio Claude ou Codex, para que eu não precise esperar o líder ficar livre.
6. Como Vini, quero que um rascunho que estou digitando no pane do líder nunca receba texto colado em cima, para que eu não perca nem misture o que escrevi.
7. Como Vini, quero ver no Tasks "aguardando o compositor do líder" enquanto houver rascunho lá, para que eu saiba que é espera e o que a libera.
8. Como Vini, quero que uma entrega cujo texto ficou no compositor apareça como "parada", com o pane e o começo do texto, para que eu saiba onde apertar Enter.
9. Como Vini, quero uma notificação no desktop quando uma entrega fica parada, para que eu saiba mesmo sem olhar o Tasks.
10. Como Vini, quero que uma entrega parada feche sozinha quando o compositor esvaziar, para que eu não precise rodar nenhum comando depois de apertar Enter.
11. Como Vini, quero que a meta seja registrada no grupo quando a entrega fecha, inclusive depois de eu apertar Enter à mão, para que o Progress meça o grupo certo.
12. Como Vini, quero que nenhum aviso sobre a fila seja digitado no pane do líder, para que o compositor não receba mais texto quando já está ocupado.
13. Como Vini, quero descartar pelo Tasks uma entrega que ainda espera ou está parada, para que eu desista de um envio sem tocar no pane.
14. Como Vini, quero que as entregas a um mesmo pane saiam na ordem em que foram pedidas, para que um aviso antigo não passe na frente de um novo.
15. Como Vini, quero que a prévia continue mostrando o texto exato e o pane do líder antes de enviar, para que eu saiba o que vai acontecer.
16. Como Vini, quero que cancelar a prévia não envie nada e não mude o grupo, para que explorar continue sem risco.
17. Como Vini, quero que o Tasks continue ligado ao mesmo pane depois de um `/clear` no líder, para que eu não precise religar.
18. Como Vini, quero que o Tasks continue ligado depois de eu fechar e reabrir a conversa no mesmo pane, para que retomar uma sessão não quebre o painel.
19. Como Vini, quero que o Tasks continue ligado se eu trocar Claude por Codex no mesmo pane, para que a escolha do harness não seja parte do vínculo.
20. Como Vini, quero trocar de líder escolhendo outro pane numa lista de panes com agente, para que mudar de líder seja uma escolha e não um procedimento.
21. Como Vini, quero que o Tasks mostre o pane do líder e o harness que está nele, para que eu veja com quem o painel fala.
22. Como Vini, quero que o envio só seja recusado quando o pane não existe mais ou não tem Claude nem Codex rodando, com uma frase que diga isso, para que toda recusa tenha um motivo que eu entendo.
23. Como Vini, quero que o curador leia a conversa que está no pane agora, para que depois de um `/clear` ele siga a sessão nova.
24. Como Vini, quero que o curador mostre "aguardando a primeira resposta" numa sessão nova, para que um estado passageiro não apareça como falha (bug #33).
25. Como Vini, quero que o Artifacts liste os arquivos da conversa que está no pane agora, para que a lista acompanhe o líder.
26. Como Vini, quero que o Progress mostre o uso e o estado do agente que está no pane agora, para que o painel não fique preso a uma sessão que acabou.
27. Como Vini, quero abrir o `watchdog` de dentro do pane do líder e ter esse pane como vínculo sem escolher nada, para que abrir os painéis seja um passo só.
28. Como Vini, quero que `watchdog --pane ID` continue escolhendo o líder explicitamente, para que eu possa abrir os painéis de outro lugar.
29. Como Vini, quero que os quatro panes travados hoje sejam liberados na migração, sem reenviar nada, para que eu comece limpo.
30. Como Vini, quero que a instalação que eu uso todo dia receba esse comportamento, para que o conserto não fique só na branch de integração.
31. Como executor, quero que `watchdog aviso … pronto|BLOQUEIO` cole meu aviso e dê Enter no pane do líder com a mesma regra, para que meu aviso chegue mesmo com o líder ocupado.
32. Como executor, quero que um aviso que não pôde sair em 30 segundos continue saindo com código 2 e seguindo em segundo plano, para que eu não precise reenviar.
33. Como executor, quero que meu aviso nunca seja enviado duas vezes, para que o líder não receba cópias.
34. Como líder, quero que um aviso de executor nunca chegue colado em outro texto, para que cada linha de aviso seja uma mensagem inteira.
35. Como líder, quero ver com `watchdog pane queue-snapshot` o que espera no meu pane, para que eu entenda a fila sem alterá-la.
36. Como líder, quero que `kit abrir` entregue o contrato ao executor novo pela mesma regra do compositor, para que a primeira mensagem do executor não trave.
37. Como líder, quero que as travas por pane continuem valendo entre Python e Rust, para que um aviso do Rust e um despacho do Python nunca colem ao mesmo tempo.
38. Como líder, quero que os comandos e os textos do `docs/dispatch.md` que não tratam de reconciliação continuem iguais, para que minhas instruções atuais sigam válidas.
39. Como agente que mantém o Watchdog, quero que o que cada harness mostra no compositor more num lugar só, com a resposta "vazio", "ocupado" ou "não sei", para que uma mudança de tela do Claude ou do Codex abra um arquivo.
40. Como agente que mantém o Watchdog, quero que "não sei" conte como ocupado antes de colar, para que uma tela desconhecida (diálogo de permissão, tela de confiança, pane curto demais) nunca receba texto.
41. Como agente que mantém o Watchdog, quero que a Entrega não exponha colar, teclar e ler o compositor para outras gavetas, para que a regra do envio exista num lugar só.
42. Como agente que mantém o Watchdog, quero que só a Base escreva a lista de argumentos do Herdr, para que uma mudança na CLI do Herdr abra uma gaveta.
43. Como agente que mantém o Watchdog, quero que cada gaveta declare os subcomandos que atende, para que portar um subcomando não edite uma lista central disputada por vários executores.
44. Como agente que mantém o Watchdog, quero que as gavetas respondam "não atendo" em vez de "encaminhe ao Python", para que só a porta de entrada saiba que existe um Python.
45. Como agente que mantém o Watchdog, quero que o `DRAWERS.md` descreva o rack depois dessas mudanças e que o The Drawer liste só o que falta de verdade, para que a lista de adequação volte a servir de guia.
46. Como agente que porta os painéis (T37 a T40), quero portar o envio e o vínculo já no desenho novo, para que eu não escreva em Rust o que vai ser apagado.

## Implementation Decisions

- **Esta spec substitui partes da spec #49.** Deixam de valer as histórias 22, 24, 26, 27 e 28 da #49 e as decisões dela sobre a máquina de estados da Entrega e sobre a prova do vínculo. Tudo o mais da #49 continua valendo, inclusive a convivência Python e Rust e a suíte de paridade.
- **Python e Rust mudam juntos.** A Entrega existe nos dois; cada ticket que muda comportamento muda os dois lados e a suíte de paridade no mesmo trabalho. O Tasks, o Progress e o Artifacts continuam em Python até T37 a T40.
- **Entrega: uma pergunta ao compositor.** A gaveta pergunta "o compositor deste pane está vazio?" e recebe `vazio`, `ocupado` ou `não sei`. `não sei` vale como `ocupado`. Nenhum caminho compara o texto da tela com o texto enviado.
- **Sequência do envio**: trava do pane → o pane existe e tem Claude ou Codex → espera `vazio` → cola → pausa curta → Enter → consumida quando `vazio` de novo → senão repete o Enter um número pequeno de vezes → senão fica parada. A pausa, o número de repetições e a escolha entre "texto e Enter numa chamada só do Herdr" e "colar, pausar, Enter" saem do ticket de pesquisa em panes reais. Ponto de partida: até três Enter, com um segundo entre eles.
- **Estados de uma entrega**: aguardando o compositor, enviada, parada, consumida, descartada e falhou (o pane sumiu ou ficou sem agente). Não existe estado incerto. Parada e aguardando não são erro: o vigia em segundo plano continua olhando e fecha a entrega quando o compositor esvazia.
- **Limite conhecido e aceito**: compositor vazio depois da nossa cola conta como consumida. Se uma pessoa apagar o texto à mão em vez de enviar, o Watchdog trata como consumida. Entre a cola e o Enter, teclas digitadas por uma pessoa naquele instante vão junto.
- **Regra de tecla por harness não muda**: o Tab no lugar do segundo Enter continua valendo só para aviso simples a um Codex ocupado, nunca para `/…` ou `$…`. O ticket de pesquisa confirma se a regra ainda é necessária.
- **Espera de 30 segundos não muda**: quem chama pela linha de comando recebe código 2 e a entrega segue em segundo plano.
- **Entrega parada avisa o Vini, não o pane.** Depois de dois minutos aguardando ou parada, a entrega aparece no Tasks e no Progress e dispara uma notificação de desktop, uma vez. O aviso "Fila travada" digitado no pane deixa de existir.
- **Descartar**: o Tasks ganha a ação de descartar uma entrega que aguarda ou está parada, e a linha de comando ganha o equivalente. Descartar remove o registro e não toca no pane.
- **Comandos de recuperação**: `watchdog pane resume`, `watch` e `queue-snapshot` continuam. `reconcile`, `resolve-queue` e `recover-notice` saem, junto com os trechos do `docs/dispatch.md` que os citam, porque o estado que eles tratavam deixa de existir.
- **Registros antigos**: na primeira execução depois da mudança, entregas incertas ou travadas de versões anteriores são arquivadas numa pasta própria do estado, sem reenvio e sem digitar em nenhum pane.
- **Trava por pane não muda**: mesmo arquivo e mesma semântica, interoperável entre Python e Rust.
- **Vínculo pelo pane.** O vínculo guarda o projeto e o ID do pane do líder. O ID de pane do Herdr é estável: não é reaproveitado depois de fechado e só muda quando o pane vai para outro workspace, caso em que o vínculo precisa ser refeito, como o GLOSSARY já diz. Os painéis abertos juntos compartilham o mesmo vínculo.
- **Identidade responde "quem está neste pane agora?"**: harness, conta, sessão e transcript, ou "nenhum agente". É uma consulta feita na hora de ler, não uma prova guardada. Curador, Artifacts e Progress usam essa consulta a cada leitura e seguem a conversa que estiver lá.
- **Recusas de envio**: só duas, com frase clara: o pane não existe mais, ou não há Claude nem Codex nele. Não há conferência de sessão, conta, processo ou pasta como condição de envio; a prévia mostra o pane, o harness e a pasta atual para o Vini decidir.
- **Trocar líder**: o botão Religar do Tasks dá lugar a "Trocar líder", que lista os panes com agente no workspace e grava o escolhido. O `watchdog` aberto de dentro de um pane com agente usa esse pane; `--pane ID` continua escolhendo; `--session` continua aceito e deixa de ser exigido.
- **Religar fica fora do caminho normal, sem ser apagado.** O comando `watchdog religar` e o que ele usa continuam como estão. Nenhum painel depende dele. Remover o Religar é decisão do Vini, registrada como item próprio no TODO.
- **Transferência e posse do vínculo**: os estados "released", "transferring" e os redirecionamentos entre arquivos de vínculo deixam de ser usados no caminho normal. O que só serve a Clean sessions continua na gaveta Congelada.
- **`watchdog list` e `watchdog status` não mudam** de saída nesta spec.
- **Curador em estado passageiro**: sessão nova sem resposta concluída mostra espera; mudança do TODO durante a revisão gera nova tentativa; falha real continua aparecendo como falha (bug #33).
- **Um lugar para o que o harness mostra**: a leitura do compositor de Claude e de Codex fica num módulo só, dentro da Entrega, com a frente de três respostas. Uma gaveta Harness separada não é criada nesta spec.
- **Entrega fecha a frente**: colar, teclar e ler o compositor deixam de ser públicos. O envio do Religar no Despacho passa a usar a porta de envio da Entrega ou fica como está até a decisão sobre o Religar, mas nenhum código novo usa os passos soltos.
- **Herdr com operações com nome** (preparação para os painéis): a Base oferece operações como ler pane, listar panes, agente do pane, colar, teclar, dividir, mover e criar aba. A chamada genérica com lista de argumentos deixa de ser pública. É o desenho que o `DRAWERS.md` já tinha escolhido para a Base.
- **Roteamento por gaveta** (preparação para os painéis): cada gaveta declara as palavras que atende e responde "atendi" ou "não atendo". A lista central de subcomandos servidos e os vários tipos de resposta com "encaminhar" dão lugar a uma tabela montada no binário, que é o único lugar que conhece o Python.
- **`DRAWERS.md` e The Drawer**: as fichas da Entrega, da Identidade, do Despacho e da Base são atualizadas para o comportamento novo, inclusive as listas "Nunca faz" e os testes A/B. As gavetas Congelada e Fora ganham o campo `Usa` real e os testes são mapeados às gavetas donas, para a lista de adequação mostrar só o que falta de verdade.
- **Ordem**: pesquisa em panes reais → envio pelo compositor vazio → (aviso de parada ao Vini, vínculo pelo pane) → limpeza e `DRAWERS.md` → (operações com nome do Herdr, roteamento por gaveta) → T37 a T40. T33 (#57) e T41 (#65) não dependem desta spec.
- **Instalação**: o plugin e o launcher instalados passam a rodar um checkout com este comportamento. Levar a integração para a branch principal é porta única e depende do Vini.

## Testing Decisions

- **Uma costura só, a da spec #49**: o executável `watchdog` como caixa preta, com o dublê do Herdr no lugar do Herdr real. Nenhum teste chama função interna de uma gaveta. Os painéis são testados num pty contra o mesmo dublê.
- **Bom teste**: confere o que o comando imprime, o código de saída, o que fica no estado em disco e as chamadas que o dublê registrou (colar, teclar, ler). Nunca confere detalhe de implementação.
- **O dublê ganha telas de compositor reais.** O ticket de pesquisa captura, em panes reais de Claude e de Codex, as telas que hoje travam e as que funcionam: vazio, rascunho de pessoa, texto longo quebrado, `[Pasted text #N]`, comando de barra com menu aberto, diálogo de permissão, tela de confiança e pane curto. Essas capturas viram fixtures, como as capturas de 30 de novembro que já existem.
- **Casos que os testes do envio precisam cobrir**: cada uma das quatro telas que travaram termina em consumida; com rascunho de pessoa, nada é colado até esvaziar; tela desconhecida não recebe cola; texto que continua no compositor vira parada e fecha como consumida quando esvazia; nenhuma entrega é colada duas vezes; nenhum aviso de fila é digitado em pane; a meta é gravada no grupo quando uma entrega parada fecha; duas entregas ao mesmo pane saem em ordem.
- **Casos do vínculo**: o painel continua ligado depois que o dublê troca a sessão do pane, troca o harness e reabre a conversa; o envio é recusado só com pane inexistente ou sem agente; curador, Artifacts e Progress leem a conversa atual do pane.
- **Paridade**: os mesmos testes rodam com `WATCHDOG_BIN` apontando para o Python e para o binário Rust, com as mesmas saídas, códigos, arquivos de estado e chamadas ao dublê.
- **Arquitetura**: o teste do grafo de crates continua passando. Dois testes novos: nenhuma lista de argumentos do Herdr fora da Base, e nenhuma gaveta além do binário menciona o encaminhamento ao Python.
- **Interop de travas**: o teste existente continua passando sem mudança.
- **Suítes obrigatórias**: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` e `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`, mais o script de verificação do workspace Rust.
- **Prior art**: a suíte de paridade, os testes de entrega e de aviso contra o dublê do Herdr, as fixtures de compositor do Claude e o teste do Tasks por pty.

## Out of Scope

- Remover o Religar. Fica fora do caminho normal; a remoção é decisão do Vini.
- Criar a gaveta Harness como crate separada, e as demais divisões de gaveta propostas pelo curador do The Drawer (Estado, Sistema, Paridade Python, Instruções do projeto).
- Confirmar o consumo pelo transcript da sessão.
- Reconhecer e aceitar a tela de confiança do Codex no `kit abrir` (bug #34). Aqui ela só deixa de receber texto colado.
- O Progress mostrar executor ativo como Bloqueado com JSON cru (bug #35).
- Mudar a saída de `watchdog list` e `watchdog status`.
- Mudar os textos entregues ao líder e aos executores, o registro de executores e o formato do TODO.md.
- Refatorar o Tasks em Python além do necessário para o vínculo e para mostrar a entrega parada; a divisão em três telas continua em T38 e T39.
- Mission Control geração 1, Auditoria, Clean sessions e painel Agents.
- Push, deploy e merge para a branch principal, que continuam sendo porta única do Vini.

## Further Notes

- Evidência do problema: os registros de entrega dos quatro panes de líder no estado do Watchdog, e as issues #32 e #33.
- A correção do compositor do Claude feita em 30 de novembro (leitura das linhas de continuação e do espaço especial) resolve dois dos quatro casos, mas mantém a comparação de texto. Esta spec remove a comparação.
- Os tickets T37 a T40 (#61 a #64) passam a depender dos tickets desta spec e devem portar o envio e o vínculo como descritos aqui. Os critérios deles que citam "rechecks the session identity", "the Religar button" e "never guesses a session" são reescritos no `/to-tickets`.
- O curador do The Drawer propôs um rack de 16 gavetas em 8 andares. Esta spec adota só duas das mudanças (operações com nome do Herdr e roteamento por gaveta). As outras ficam para depois da limpeza, quando o rack tiver a forma nova.


## Comentários
