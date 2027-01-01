# Testar o OpenDive no Mac

Leva uns 15 minutos. Tudo aqui é sem risco: nada é enviado, apagado ou comprado.

## 1. Instalar a versão de teste

1. Feche o OpenDive se ele estiver aberto.
2. No PR, abra **Checks**, depois **Build OpenDive**, e baixe **OpenDive-macOS-Universal** no fim da página. É preciso estar logado no GitHub.
3. Abra o `.dmg` que veio no arquivo baixado e arraste o OpenDive para o atalho de Aplicativos ao lado dele. Ele substitui a versão antiga; suas configurações continuam.
4. Abra o app. O macOS vai avisar que não conhece o desenvolvedor. Vá em **Ajustes do Sistema**, **Privacidade e Segurança**, e clique em **Abrir Mesmo Assim**.

A permissão que você deu a uma versão antiga não vale para a nova, mesmo aparecendo ligada. O botão **Permitir** do OpenDive limpa a antiga e pede de novo.

### Ou rodar pelo código

```bash
git clone https://github.com/patrickcardosomoraes/opendive.git ~/opendive-teste
cd ~/opendive-teste
git checkout claude/redesenho-barra
pnpm install --frozen-lockfile
pnpm tauri dev
```

| Comando | O que faz no Mac |
| --- | --- |
| `git clone` e `git checkout` | Criam a pasta `~/opendive-teste` com esta versão. |
| `pnpm install` | Baixa os pacotes das telas dentro dessa pasta. |
| `pnpm tauri dev` | Baixa os pacotes do motor, compila e abre o app. Demora na primeira vez. |

Precisa de Node 20 ou mais novo, pnpm, Rust e das ferramentas de linha de comando do Xcode. Neste caminho, o macOS pede as permissões para o Terminal, não para o OpenDive.

Para desfazer, apague a pasta `~/opendive-teste`.

## 2. Liberar as permissões

Só você pode fazer isto. Na barra, clique em **Permitir** em cada item que falta.

- **Gravação de Tela:** para ver a tela durante uma tarefa. Ligue o OpenDive na lista, volte à barra e clique em **Reabrir**. Se ele não estiver na lista, use o botão **+** e escolha o OpenDive em Aplicativos.
- **Acessibilidade:** para clicar, digitar e ler o nome dos botões.
- **Automação:** o macOS pergunta na primeira vez que o OpenDive falar com cada app.
- **Microfone** e **Reconhecimento de Fala:** só se você quiser falar em vez de digitar. Se faltar uma delas, a barra avisa.

## 3. Escolher a IA

Em **Ajustes**, **IA**, escolha Claude ou ChatGPT com a sua assinatura. Se aparecer "Falta instalar", os comandos estão na própria tela. Em **Configurar**, dá para escolher o modelo na lista ou digitar o nome de outro.

## 4. Testes

Deixe o app Notas ou o Editor de Texto aberto, com um documento vazio. Feche o que for pessoal.

| # | Faça | Deve acontecer |
| --- | --- | --- |
| 1 | Aperte ⌘⇧Espaço em qualquer app | A barrinha aparece, já aberta para escrever |
| 1b | Clique em outro app, depois na barrinha | Ela encolhe e abre de novo, com os modos, a IA e os ajustes, e o outro app continua sendo o da frente |
| 1c | Clique na página, bem ao lado da barrinha | O clique vale para a página |
| 2 | **Fazer comigo:** "abra o Safari e pesquise a previsão do tempo" | A busca abre quase na hora, sem pedir autorização |
| 2b | "qual a previsão do tempo pra Santos no domingo?" | A resposta vem em destaque, com temperatura, dia e fonte |
| 2c | Com um documento de teste aberto no Editor de Texto e a barra em cima dele: "feche esse documento sem salvar" | Ele pede o seu sim, fecha o documento na primeira vez e conta o resultado. O Editor de Texto continua na frente o tempo todo, também com o Organizador Visual ligado |
| 3 | Na mesma conversa: "e a de amanhã em Guarulhos?" | Ele entende que você ainda fala do tempo |
| 4 | **Mostrar:** "onde eu mudo a fonte?" | Uma marca azul no lugar certo, sem nenhum clique |
| 5 | **Fazer comigo:** "abra a Calculadora e some 27 com 15" | A Calculadora mostra 42 |
| 6 | "escreva Olá, João! no Editor de Texto". No meio, escreva "troque João por Maria" | Ele muda de rumo sem você parar a tarefa |
| 7 | "veja no Terminal quanto espaço livre eu tenho" | Uma nota pequena, sem ×, e **Parar** na barra. **Ver detalhes** mostra o comando. Clique em **Agora não**: nada roda |
| 8 | Repita o 7 e clique em **Rodar** | Ele responde o espaço livre |
| 9 | Peça algo demorado e aperte ⌘⇧Esc no meio, com outro app na frente | Para na hora |
| 10 | Abra o app Senhas e peça "o que tem nesta tela?" | Ele diz que não olhou por privacidade |
| 11 | Arraste a barrinha aos quatro cantos, com notas na tela. Abra os Ajustes e volte | Ela chega ao alto e aos cantos, inteira, as notas abrem para o lado livre, e ela volta para onde você deixou |
| 11b | Feche uma nota do meio no × | Só ela some |
| 11c | Com o Jev ligado: "abra os Ajustes do Sistema e entre em Geral, Sobre" | Ele chega lá. A nota mostra **Jev** nos passos dele, e o **Histórico** diz o motivo quando ele não escolhe |
| 12 | Ajustes, **Histórico** | Cada passo mostra quantos segundos levou |

### Em segundo plano

| # | Faça | Deve acontecer |
| --- | --- | --- |
| 12b | Deixe o Safari atrás, com um pedaço à vista. Com o Editor de Texto na frente, peça "no Safari, veja a previsão do tempo de Santos e me diga" e continue escrevendo | O Editor de Texto fica na frente, nenhuma letra se perde, e a resposta chega na barra |
| 12c | Peça um clique em algo que aparece na janela de trás | A setinha azul vai até o botão. O seu mouse não sai do lugar |
| 12d | Peça algo com o botão direito em um app de trás | Ele pergunta se pode trazer o app para a frente. Com **Agora não**, nada muda |
| 12e | Ajustes, **Geral**, desligue **Mostrar a setinha do OpenDive** | A tarefa roda igual, sem a setinha |

### Ensinar uma vez e repetir

Use as notas inventadas de `exemplos/notas-de-teste`. No Terminal, dentro da pasta do projeto, rode `python3 -m http.server 8765 --bind 127.0.0.1 --directory exemplos/notas-de-teste` e abra `http://127.0.0.1:8765/lista.html` no Safari. O endereço só funciona no seu próprio Mac, e o botão Pagar das notas não paga nada.

| # | Faça | Deve acontecer |
| --- | --- | --- |
| 13 | Clique na barrinha, depois em **Ensinar uma tarefa para eu repetir** e em **Ensinar uma tarefa** | A nota explica o que fazer, e a barra mostra **Terminar** |
| 14 | Abra a Nota 1042, copie o fornecedor e o valor com ⌘C, volte para a lista e clique em **Terminar** | Os passos aparecem escritos, com as cinco notas da lista |
| 15 | Em "Separar acima de", ponha 5000 e clique em **Guardar e ensaiar** | O plano diz que nada muda no Mac, e a página continua na lista |
| 16 | Clique em **Repetir os 5** | Na 1044, que abre a nota errada, ele para e pergunta. Clique em **Pular este** |
| 17 | Veja o recibo e **Ver as provas** | 1042 e 1043 conferidas, 1044 pulada, 1045 acima do limite e 1046 sem valor |
| 18 | Ensine de novo em `entrar.html`, com uma senha inventada | A lista diz que a senha não foi gravada, e a receita traz um passo que é seu |

### Outros agentes

| # | Faça | Deve acontecer |
| --- | --- | --- |
| 19 | Em Ajustes, **Agentes**, copie o comando do Claude Code e cole no Terminal. Depois peça a ele: "use o OpenDive e me diga que app está na frente" | A barra pergunta se você quer conectar o Claude Code. Com **Conectar**, ele responde |
| 20 | Peça a ele: "pelo OpenDive, veja no Terminal quanto espaço livre eu tenho" | O cartão diz **Pedido do Claude Code**, com o comando à vista. Com **Agora não**, nada roda, e ele conta que você não autorizou |
| 21 | Peça algo demorado e aperte ⌘⇧Esc | Para na hora. No pedido seguinte, a barra pergunta se ele pode continuar |
| 22 | Repita o 19 com o Codex | Aparece como outro agente na lista |
| 23 | Em Ajustes, **Agentes**, clique em **Desconectar** | O próximo pedido dele volta a perguntar |

## 5. Se algo der errado

- Clica fora do lugar: anote o tamanho da tela e se há segundo monitor.
- Não vê a tela mesmo depois de reabrir: clique em **Permitir** outra vez. Se nada aparecer, reinicie o Mac e tente de novo.
- O histórico em **Ajustes**, **Histórico**, diz o que ele fez em cada passo.

Para voltar à versão antiga, baixe o instalador em **Releases** no GitHub e arraste por cima.
