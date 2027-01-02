# Plano do OpenDive

Onde o projeto está e o que vem depois, em ordem. Cada etapa sai em um PR próprio.

## Pronto na 1.9.0

Trabalhar em segundo plano: a pessoa pede, continua no próprio app, e o OpenDive faz a tarefa no app de trás.

- O mouse, o teclado e o texto copiado continuam com a pessoa. Uma setinha azul do OpenDive mostra onde ele age. Se a janela estiver coberta, a setinha não aparece, e a barra diz em que app ele está.
- "Abra o Safari" e uma busca simples continuam trazendo o app para a frente, porque é isso que a pessoa quer ver.
- No fim, a nota traz um botão para ver o app em que ele mexeu.
- Se o app só aceitar a ação na frente, o OpenDive pergunta antes de usar a tela, e devolve no fim.
- A lista de bloqueio vale para o app em que ele age, e não para o que está na frente. O sim antes de apagar, enviar, pagar e rodar comandos, o botão Parar e a conferência de cada passo são os mesmos.
- Em **Ajustes**, **Geral**, dá para desligar o segundo plano e a setinha.

### Como funciona

Botões, links e menus são acionados pela Acessibilidade do macOS, e as letras vão direto para o app de trás. Tudo com funções públicas do sistema. Alguns apps saltam para a frente quando recebem um comando: o OpenDive devolve a tela na hora, e o que a pessoa digita nesse instante continua indo para o documento dela. Para isso ele olha só para qual app cada tecla vai, durante a tarefa, e não lê nem guarda o que foi digitado.

### Onde funciona

| Em segundo plano | Precisa da tela |
| --- | --- |
| Botões, links, caixas e campos em Safari, Chrome e apps em Electron, a base do Slack e do Notion | Botão direito, arrastar e clicar em lugar sem botão |
| Apps do Mac: Calculadora, Editor de Texto, Notas Autoadesivas, Ajustes do Sistema, janela nova no Finder | Trocar de pasta pela barra lateral do Finder |
| | Apps que desenham a própria tela, como jogos, Blender e a área de desenho do Figma |
| ⌘N, fechar a janela e rolar a página | Salvar, selecionar tudo, imprimir e localizar por atalho: o macOS desliga esses comandos num app que está atrás |
| | Página do Chrome ou app em Electron que ficou totalmente coberto desde que abriu |
| | Copiar e colar, que usam o texto copiado da pessoa: atrás, só quando o pedido é sobre isso |

Provado em um Mac do GitHub em 01/01/2027, com alguém escrevendo no Editor de Texto ao mesmo tempo e respostas prontas no lugar da IA. Safari, Chrome, um app de teste em Electron, Calculadora, Notas Autoadesivas, Ajustes do Sistema e Finder fizeram a tarefa atrás, com o mouse parado, o texto copiado intacto e nenhuma letra perdida. No Mac, a setinha é desenhada pelo próprio sistema: feita por uma página, a primeira aparição dela fazia sumir letras de quem estava digitando. O texto que ele escreve atrás conta como alteração, e o Mac pergunta antes de fechar sem salvar. Só o Finder ainda salta para a frente por 0,1 a 0,2 segundo ao abrir uma janela. O Chrome e os apps em Electron só descrevem a página depois que a janela aparece na tela uma vez, mesmo que só um pedaço, e coberta ela pode mostrar o resultado com atraso: nesse caso o OpenDive não repete o clique e diz que não conseguiu confirmar. Até lá, o OpenDive vê a imagem da janela, mas precisa pedir a tela para clicar. Jogos e apps de desenho não foram testados: o limite vem da forma como eles são feitos.

O ensinar e repetir ainda usa o app na frente.

## Pronto na 1.7.0

Ensinar uma vez e repetir, primeira etapa. A pessoa mostra a tarefa com um item, e o OpenDive repete com os outros. A IA não participa: cada passo procura na tela o que foi mostrado e confere antes e depois.

- **Mostrar:** o OpenDive acompanha cliques, textos copiados com ⌘C e campos preenchidos, só enquanto a demonstração está aberta. Copiar um valor é o que ensina a ler aquele valor.
- **Receita:** os passos aparecem escritos e podem ser mudados ou tirados. Os itens parecidos da lista entram sozinhos. Há limite de itens por vez, um valor acima do qual o item vai para a pessoa olhar, e o modo "Só abrir e ler", ligado quando a demonstração só abriu e leu.
- **Ensaio:** diz o que vai fazer, o que muda no Mac e o que só dá para saber na hora, sem clicar em nada. A repetição só começa com o sim da pessoa, dado para aquele ensaio. Depois de 10 minutos, ou se a receita mudar, é preciso ensaiar de novo.
- **Repetir:** o botão ou link é achado pelo nome, nunca pela posição. Se faltar, se houver dois iguais ou se a página aberta não for a do item, ele para e pergunta: olhar de novo, pular ou parar.
- **Recibo:** o que foi lido em cada item, a linha de onde saiu, a hora de cada passo e o que ficou para a pessoa. Dá para copiar como tabela.

### O que fica guardado

Receitas e recibos ficam em `~/Library/Application Support/opendive/recipes`, em arquivos que só o usuário do Mac abre. Nada disso é enviado. As teclas apertadas não são gravadas, só o texto final do campo. Senhas, números de cartão e chaves de acesso não entram: no lugar fica um passo que é da pessoa. Com um app da lista de bloqueio na frente, nada é gravado.

### O que não dá para simular nem desfazer

- O ensaio não sabe o que há dentro de cada item: isso só aparece quando ele abre.
- Abrir uma página pode ter efeito no site, como marcar uma mensagem como lida. Isso não tem como ser previsto nem desfeito daqui.
- **Desfazer** existe só para texto que o OpenDive escreveu, no mesmo documento e enquanto o texto está lá. Um clique não tem desfazer.
- Pagar, enviar, apagar e parecidos não rodam dentro de uma repetição. Ele para, e a pessoa faz.
- Página que desenha a tela sem texto, como um PDF digitalizado, não pode ser lida nesta etapa.

### Segunda etapa, ainda não feita

- Repetir com horário marcado.
- Receitas que passam dados de um app para outro.

## Pronto na 1.6.6

- Corrigir a cidade ou o dia no meio de uma pergunta sobre o tempo ("Na verdade, é em Guarulhos") abre a busca nova na hora. No teste do Mac, em 01/01/2027, a IA levou 7,9 segundos só para entender a troca. Qualquer outra correção continua indo para ela.

## Pronto na 1.6.5

Veio do teste da 1.7.0 no Mac, em 01/01/2027.

- Os acentos chegam certos ao app. Aberto pelo Finder, o OpenDive copiava o texto com a codificação antiga do Mac.
- Uma resposta longa termina em palavra inteira, com reticências.
- Um clique em Ajustes que já tinha começado vale mesmo que a barra perca o foco.
- Um script sem resposta para em 60 segundos.

## Pronto na 1.6.4

- Aceita pedidos sem nenhuma janela aberta, espera a janela do app antes de consultar a IA e diz por que a voz parou.

## Pronto na 1.6.3

Veio do teste da 1.6.2 no Mac, em 31/12/2026.

- A página é lida assim que tem texto, mesmo quando o navegador responde devagar. Antes, cada olhada achava uma quantidade diferente de texto, e a espera ia até 8 segundos. O Histórico mostra quanto durou.
- "Abra os Ajustes do Sistema e entre em Geral" abre o app na hora. A IA decide só o que vem depois.
- O Jev enxerga as seções da lista lateral dos Ajustes, que são texto e não botões. A nota mostra **Jev** no passo que ele escolheu, e o Histórico diz por que ele não escolheu.
- Um link dos Ajustes do Sistema continua bloqueado, mas a tarefa segue pelos cliques.
- No Histórico, um endereço longo quebra a linha.

## Pronto na 1.6.2

Veio do teste da 1.6.1 no Mac, em 31/12/2026.

- "Feche o documento Sem Título do Editor de Texto sem salvar" roda sem a IA. Antes, dizer o nome do documento mandava o pedido para ela. Só fecha se o documento da frente tiver esse nome. "Sem Título" também vale para "Sem Título 2", e o cartão mostra o nome inteiro.
- Uma página com bastante texto é lida cerca de 1,2 segundo depois de abrir, mesmo que ainda esteja mudando. Antes, a espera podia chegar a 8 segundos.
- A fonte não confunde mais o nome do perfil do Chrome com o do site.
- O Jev pode escolher o próximo botão, com a chave de quem usa. Vem desligado, em **Ajustes**, **IA**. O que ele recebe e quando ele decide está em [ferramentas.md](ferramentas.md).
- O instalador de teste de um PR só sai quando o PR tem a etiqueta `instalador`.

## Pronto na 1.6.1

Veio do teste da 1.6.0 no Mac, em 31/12/2026.

- A barra é um painel flutuante, como o do Spotlight: recebe cliques e o que você digita sem tirar o outro app da frente. Antes, clicar no cartão trazia o OpenDive para a frente, o Organizador Visual guardava a janela do documento, e o seu sim não achava mais o botão.
- Se mesmo assim outro app vier para a frente depois do seu sim, o app do pedido volta uma vez. O documento e o botão continuam sendo conferidos.
- Antes de apertar teclas, o OpenDive espera o macOS confirmar que o teclado voltou para o app.
- O cartão de um atalho que joga fora o que não foi salvo, como ⌘⌫, também avisa que não dá para desfazer.
- A barra sobe até o alto da tela mesmo com as notas abertas para cima. Ela só sai do lugar por causa de uma janela pequena, uma vez por tarefa, e troca de lugar sem deslizar.
- O vidro deixa passar cerca do dobro do fundo. A medida está em `src/styles/bar.css`.
- As tarefas sem IA esperam até 2 segundos pelo app antes de passar para a IA, e "feche sem salvar" vale mesmo depois de outras perguntas.

## Pronto na 1.6.0

O visual Prumo, escolhido entre três desenhos em 31/12/2026: uma barrinha de vidro, com as notas penduradas nela por um fio.

- Parada, a barra tem 206 por 40 pontos. Ela cresce para escrever, com os modos, a IA e os ajustes, e volta a ser pequena quando você vai para outro app.
- Cada pedido vira uma nota de 316 pontos. A mais nova fica aberta, as outras se recolhem em uma linha, e cada uma fecha sozinha no ×. Resposta longa só abre se você quiser.
- **Parar** e o pedido de autorização ficam sempre à vista, fora da lista de notas, que rola.
- Na primeira vez, a barra abre no alto, à direita e abaixo do endereço do navegador. Depois, onde você deixou. As notas abrem para o lado com mais espaço.
- O vidro é do próprio macOS, com uma camada por cima que mantém o texto legível. Sem ele, a barra fica quase opaca.
- A janela não muda mais de tamanho, então nada pula quando uma nota abre. Onde não há nada desenhado, o mouse passa para o app de trás.
- Depois de um atalho, como ⌘N, o app solta o command de verdade. Antes, o Mac continuava achando que ele estava apertado, e o que se digitava em seguida podia se perder.
- O arraste é feito pelo app, e não pelo macOS, que não deixaria levar a barra até o alto da tela com as notas para cima.

## Pronto na 1.5.2

Veio do teste da 1.5.1 no Mac e do relatório que o Skydive fez dela, em 31/12/2026. Cada item do relatório foi conferido no código antes.

**Mais rápido, sem consultar a IA**

- "Abra a Calculadora e calcule 128x47", "abra o Editor de Texto e escreva num documento novo: …" e "feche sem salvar" rodam direto. O resultado é lido na tela antes de ser contado. Se algo sai do esperado, a IA assume dali, sabendo o que já foi feito.
- "Quanto é 128x47?" responde na hora.
- Esses atalhos só valem para frases com um sentido só, e só apertam teclas no app certo. A autorização e a lista de bloqueio são as mesmas.
- Com imagem, a tela é lida uma vez em vez de duas.

**Autorização e correção**

- O cartão diz em qual documento vai clicar e repete a pergunta do macOS. Isso vem da tela, nunca da IA.
- Entre o cartão e o seu sim, se o documento ou o botão mudar, ele não clica e pergunta de novo.
- Uma correção escrita no meio vale antes de qualquer ação, inclusive abrir app ou página. Nada do plano antigo roda depois dela.

**O que aparece na barra**

- Solta em cima do Dock ou fora da tela, a barra volta para a área livre, e nada a tira da mão durante o arraste.
- O andamento diz o que acontece agora ("Lendo a página", "Preparando a resposta") e mostra os segundos quando a espera passa de 4.
- "Editor de Texto" e outros nomes em português abrem na primeira tentativa.
- A fonte da resposta é o site, e não o começo da busca.
- Os três modos mostram o nome o tempo todo.

## Pronto na 1.5.1

Veio do teste da 1.5.0 no Mac, em 31/12/2026.

- Antes de agir, a frase é sempre um plano ("Vou escrever…"). O que foi feito só é contado depois de conferido, também quando a ação espera uma autorização.
- A barra respeita o Dock nos lados da tela, e não só embaixo.
- "E em Guarulhos na segunda?", depois de uma previsão do tempo, abre a busca na hora. Antes, a IA era consultada só para entender a pergunta. Numa simulação com uma IA de 4 s, o primeiro passo caiu de 4,2 s para menos de 0,1 s.
- Outras perguntas curtas que continuam a conversa não leem mais a janela que está na frente.
- Quando a página traz o mesmo dado de várias fontes, a IA deve usar a do topo e dizer qual é.
- Aberto de dentro do instalador, o app avisa e oferece copiar para Aplicativos. A versão antiga vai para o Lixo.
- O instalador mostra o atalho da pasta Aplicativos.

## Pronto na 1.5.0

Veio do teste da 1.4.0 no Mac, em 31/12/2026.

- A barra volta sozinha para a tela quando o monitor em que ela estava some, e nunca guarda uma posição fora da tela.
- Cada clique é conferido. Se nada muda na tela, ele não marca como feito: olha a imagem, tenta outro caminho e, por fim, diz que não conseguiu.
- Botões de janelas comuns são acionados direto pela acessibilidade, mesmo com a barra em cima. Nos outros cliques, a janela certa vem antes para a frente.
- Depois de um sim, a tela é conferida de novo antes da ação.
- A barra sai da frente da janela ou do painel em uso, quando há espaço, e volta no fim.
- Toda tarefa termina com uma frase do resultado.
- Pergunta sobre uma página que acabou de abrir vai para a IA com o texto e a imagem juntos. No teste do Mac, ela lia o texto, pedia a imagem e era consultada de novo.
- A resposta do ChatGPT vale assim que fica pronta, sem esperar o programa fechar, o que levava de 0,3 a 0,6 s.
- Página que nunca termina de carregar é lida quando o texto para de mudar.
- Pelo programa do ChatGPT, a IA não roda mais comandos nem abre arquivos: aqui ela só responde. Antes ela podia ler o disco, sem escrever.
- Se a IA pedir a mesma imagem duas vezes seguidas, a tarefa para e avisa.
- Medido na nuvem, com o programa do ChatGPT de verdade e uma IA simulada que leva 4 s por resposta e pede a imagem quando não recebe: a previsão do tempo caiu de 12,7 s para 7,4 s. Falta medir no Mac, com a assinatura.
- O Codex aberto entre os passos ficou para depois: abrir o programa pesou uns 0,2 s, e o modo que fica aberto não tem opção para ignorar as configurações pessoais.

## Pronto na 1.4.0

Veio da comparação com o Skydive no Mac, em 31/12/2026.

- Não diz que fez algo sem um passo executado. Se a IA afirmar isso, o app manda refazer e, se ela insistir, conta a verdade.
- Resposta fora do formato: tenta de novo sozinho, com o modelo principal. Na segunda vez, aproveita o texto em vez de parar.
- Pergunta termina com a resposta. "Abri a busca" não vale como resposta.
- Previsão do tempo, chuva e cotação abrem a busca na hora, com a data completa, sem gastar uma resposta da IA e sem ler antes a janela da frente.
- O dado pedido aparece em destaque, com a fonte. Os números só vão para o destaque se estiverem na página ou se a IA tiver visto a imagem da tela.
- Abrir um app ou uma página nunca segura a tarefa por mais de 6 segundos.
- O Chrome só descreve a página dois segundos depois do último pedido. O app pedia a cada olhada, e o texto vinha sempre vazio. Agora pede uma vez e espera.
- Modelos recomendados em cada IA, com a comparação em [modelos.md](modelos.md).
- O topo da barra não fica mais cortado enquanto a conversa cresce.

## Pronto na 1.3.2

- Depois de abrir uma página, espera a página nova carregar antes de olhar. Antes ele podia ler a aba antiga.
- Lê o texto da página, e não só os botões, inclusive no Chrome e em outros navegadores da mesma família.
- Não desiste sem olhar a imagem da tela, e responde com o dado que a pessoa pediu.
- Sabe o dia de hoje, para contar "segunda-feira" certo.

## Pronto na 1.3.1

- Quando há várias cópias do programa de uma IA no Mac, o app usa a mais nova, inclusive a que vem no app do ChatGPT ou em um atalho do Terminal. Antes valia a primeira pasta.
- Uma cópia antiga demais para os modelos atuais pede a atualização, com o comando certo em Ajustes, IA.
- O erro aparece em uma frase, com a causa certa, e o texto técnico fica recolhido.

## Pronto na 1.3.0

- Seletor de modelos em Ajustes, IA: a lista vem do programa instalado ou do serviço, tem busca e aceita um nome digitado.
- Cada IA tem um modelo principal e um para os passos simples, que antes ficava escondido.
- Modelos padrão atualizados. Quem usava um padrão antigo passa para o novo, e o que a pessoa escolheu fica.
- Pedidos às APIs no formato que os modelos atuais aceitam.

## Pronto na 1.2.0

- Conversa contínua: ele diz o que está fazendo, aceita correção no meio e lembra o pedido anterior.
- Motor mais rápido: o Claude fica aberto entre os passos, uma resposta pode trazer várias ações, e a tela é lida sem imagem quando os nomes dos botões bastam.
- Pesquisas e páginas comuns abrem sem pedir autorização, por uma ação própria e validada.
- Autorização em um cartão dentro da conversa, com alerta só quando pode não ter volta.
- A barra se arrasta por qualquer área livre e lembra o lugar.
- O histórico guarda quanto cada passo demorou.

## Pronto na 1.1.1

- Barra pequena no lugar do painel de quatro abas, com três modos: Mostrar, Fazer comigo e Fazer sozinho.
- Pedido de autorização com o comando, o script ou o texto exato que vai rodar.
- Perguntas da IA podem ser respondidas na própria barra.
- Revisão de segurança do motor (lista completa no PR).
- Instalador de teste gerado em cada PR, sem publicar versão.

## 1. Provar no Mac

O que o código não prova fora de um Mac: cliques e digitação reais, permissões, Chaves do macOS, atalhos globais, voz e posição da barra. O roteiro está em [testar-no-mac.md](testar-no-mac.md). Já passaram no Mac de uma pessoa: cliques, digitação com acentos, permissões, autorização, correção no meio da tarefa e posição da barra. Faltam a voz, o ensinar e repetir, Claude, Gemini e dois monitores de verdade. Em 01/01/2027 ficou decidido seguir para a etapa 2 com isso pendente.

Pontos a olhar com atenção:

- Clique certo em tela Retina e com dois monitores.
- Barra por cima de apps em tela cheia.
- Tempo de cada passo com a assinatura do Claude e do ChatGPT.

## 2. MCP: outros agentes usando o OpenDive

**Pronto na 1.8.0, menos o botão no orbe.** Falta provar em um Mac de uso diário, com o Claude Code, o Codex e o orbe de verdade.

O OpenDive continua sendo um app separado. O orbe, o Claude Code e o Codex pedem coisas a ele por MCP, e o OpenDive decide o que pode.

### Como funciona

```
orbe ─────────┐
Claude Code ──┼─ stdio ─ opendive-mcp ─ socket local ─ app OpenDive ─ Mac
Codex ────────┘                                        (regras, aprovação, parada)
```

- `opendive-mcp` é um programa pequeno que vai dentro do app. Ele só traduz MCP para o app aberto: não vê a tela, não clica e não guarda chave.
- A conversa com o app usa um socket no próprio Mac, que só o usuário dono consegue abrir. Nada fica exposto na rede.
- Com o app fechado, a ferramenta responde "abra o OpenDive". Ela não abre nem age sozinha.
- Base: SDK oficial em Rust (`rmcp`), transporte stdio.

### Ferramentas

| Ferramenta | O que faz | Muda algo no Mac |
| --- | --- | --- |
| `see_screen` | App da frente e nomes dos botões visíveis. Sem imagem. | Não |
| `show_on_screen` | Marca lugares na tela, como no modo Mostrar. | Não |
| `run_task` | Recebe um objetivo e um modo, e faz a tarefa. | Sim, com as regras abaixo |
| `task_status` | Passo atual, se está esperando a pessoa, resultado. | Não |
| `stop` | Para a tarefa em andamento. | Não |

Não existe ferramenta para aprovar uma ação, mudar a lista de bloqueio, trocar as regras ou ler o histórico. Um agente não consegue se autorizar.

### O que continua só no OpenDive

- **Aprovação.** Aparece na barra do OpenDive, para a pessoa, seja qual for o agente. O agente recebe só "autorizado" ou "não autorizado".
- **Lista de bloqueio.** É conferida antes de olhar e antes de agir. Para um app bloqueado, `see_screen` responde que não pode olhar.
- **Parada de emergência.** ⌘⇧Esc para tudo, inclusive o que veio por MCP. Depois dela, pedidos novos do mesmo agente esperam um sim.
- **Uma tarefa por vez.** Um segundo pedido recebe "ocupado", sem fila escondida.
- **Modo.** Pedido por MCP nunca começa em Fazer sozinho. O pior caso é Fazer comigo.

### Quem está pedindo

A barra mostra "Pedido do Claude Code" na tarefa, na aprovação e no histórico. As telas da 1.1.0 já têm esse lugar.

O nome é declarado pelo próprio programa, então serve de rótulo e não de prova. Por isso, na primeira vez, o OpenDive pergunta se a pessoa quer conectar aquele agente e cria uma chave para ele. Em Ajustes, uma tela Agentes lista e desconecta cada um.

### Como cada um se conecta

Claude Code:

```bash
claude mcp add --transport stdio --scope user opendive -- /Applications/OpenDive.app/Contents/MacOS/opendive-mcp
```

Codex:

```bash
codex mcp add opendive -- /Applications/OpenDive.app/Contents/MacOS/opendive-mcp
```

O Codex desiste de uma ferramenta depois de 60 segundos, e isso não atrapalha: `run_task` responde em até 45, e uma tarefa mais longa continua em `task_status`.

orbe: o endereço do programa já serve onde ele aceitar um servidor MCP. Depois, um botão "Conectar ao OpenDive", e a tarefa em andamento lida de `task_status`. Isso é trabalho no repositório do orbe, em outro PR.

### O que foi decidido ao fazer

- `see_screen` dá só nomes, e `show_on_screen` marca pelo nome: um agente nunca manda coordenadas.
- As perguntas antes de apagar, enviar e rodar comandos ficam ligadas para os agentes, mesmo se a pessoa desligou alguma para si. Em modo Mostrar, eles também só mostram.
- No cartão de um agente, o comando já vem à vista.
- Depois de um não, nenhum programa volta a perguntar por cinco minutos, seja qual for o nome que use.
- A pergunta para conectar não aparece durante uma tarefa: nada do que ela clica pode cair no cartão.
- Um agente só vê e só para as próprias tarefas. Se a tarefa dele termina em uma pergunta, a resposta da pessoa continua a mesma tarefa, com as mesmas regras.
- A IA de dentro do OpenDive não enxerga esta ligação, então ele não chama a si mesmo.
- Quem já roda programas com o usuário da pessoa consegue ler os arquivos dela, inclusive a chave de um agente. A chave serve para conectar e desconectar, e não protege de um programa malicioso no próprio Mac. Por isso as autorizações não dependem dela.

### Passos

Os cinco primeiros estão prontos.

1. O motor recebe quem pediu (`requested_by`) e devolve o resultado para mais de um ouvinte.
2. Socket local, com teste de permissão e de pedido malformado.
3. `opendive-mcp` com `see_screen` e `task_status`, só leitura. Testar com Claude Code e Codex.
4. `show_on_screen`, `run_task` e `stop`, com aprovação na barra.
5. Tela Agentes em Ajustes.
6. Botão no orbe.

### Pronto quando

- Um agente pede para rodar um comando e a aprovação aparece no OpenDive com o nome dele.
- Nenhuma chamada consegue aprovar, mudar regra ou ver app bloqueado, com teste para cada caso.
- ⌘⇧Esc para uma tarefa que veio de fora.

## 3. Distribuir sem aviso do macOS

Hoje o app não tem a assinatura da Apple. O macOS avisa na primeira abertura, e cada versão nova pede as permissões outra vez. São dois problemas, com soluções diferentes:

- **Manter as permissões entre versões.** Basta assinar todas as versões com o mesmo certificado. Um certificado Apple Development, gratuito com um ID Apple no Xcode, serve para isso. Um certificado criado no próprio Mac também deve servir, mas falta provar. O certificado é criado por quem mantém o projeto e, para o GitHub assinar, fica guardado nos segredos do repositório.
- **Abrir sem o aviso de desenvolvedor desconhecido.** Isso exige a conta paga de desenvolvedor da Apple.

Existe um atalho que não vamos usar: assinar sem certificado e dizer ao macOS para confiar só no nome do app. As permissões ficariam, mas qualquer programa com o mesmo nome ganharia a tela e o teclado.

## 4. Melhorias conhecidas

- Gemini pela conta pessoal: o Google trocou o Gemini CLI pelo Antigravity CLI, que ainda não documenta como receber imagem nem como desligar as ferramentas dele.
- ChatGPT na mesma velocidade do Claude: usar o `codex app-server`, que também fica aberto entre os passos. Hoje o Codex ainda abre de novo a cada resposta.
- Medir o Jev em português e no Mac: quantas vezes ele decide, quantas acerta e quanto tempo economiza.
- Falar sem apertar botão e ouvir a resposta.
- Conferir a barra com dois monitores de verdade. Hoje isso só foi testado por simulação.
- Modo local: escolher uma IA que roda no próprio Mac e mostrar na barra que nada sai dele.
- Resposta de busca em menos de 10 s. O que falta é quase todo o tempo da IA: ler menos texto por página e manter o Codex aberto são os próximos passos a medir.
- Parar também quando a pessoa mexe no mouse durante uma tarefa.
- Atalho configurável na tela Geral.
