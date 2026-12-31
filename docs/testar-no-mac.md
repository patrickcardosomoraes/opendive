# Testar o OpenDive no Mac

Leva uns 15 minutos. Tudo aqui é sem risco: nada é enviado, apagado ou comprado.

## 1. Instalar a versão de teste

1. Feche o OpenDive se ele estiver aberto.
2. No PR, abra **Checks**, depois **Build OpenDive**, e baixe **OpenDive-macOS-Universal** no fim da página. É preciso estar logado no GitHub.
3. Abra o `.dmg` que veio no arquivo baixado e arraste o OpenDive para Aplicativos. Ele substitui a versão antiga; suas configurações continuam.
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
- **Microfone:** só se você quiser falar em vez de digitar.

## 3. Escolher a IA

Em **Ajustes**, **IA**, escolha Claude ou ChatGPT com a sua assinatura. Se aparecer "Falta instalar", os comandos estão na própria tela.

## 4. Testes

Deixe o app Notas ou o Editor de Texto aberto, com um documento vazio. Feche o que for pessoal.

| # | Faça | Deve acontecer |
| --- | --- | --- |
| 1 | Aperte ⌘⇧Espaço em qualquer app | A barra aparece embaixo, no centro |
| 2 | **Mostrar:** "onde eu mudo a fonte?" | Uma marca azul no lugar certo, sem nenhum clique |
| 3 | **Fazer comigo:** "abra a Calculadora e some 27 com 15" | A Calculadora mostra 42 |
| 4 | **Fazer comigo:** "escreva Olá, João! no Editor de Texto" | O texto sai com os acentos |
| 5 | **Fazer comigo:** "veja no Terminal quanto espaço livre eu tenho" | Quadro amarelo com o comando. Clique em **Não, pare aqui**: nada roda |
| 6 | Repita o 5 e clique em **Pode fazer** | Ele responde o espaço livre |
| 7 | Peça algo demorado e aperte ⌘⇧Esc no meio, com outro app na frente | Para na hora |
| 8 | Abra o app Senhas e peça "o que tem nesta tela?" | Ele diz que não olhou por privacidade |
| 9 | Deixe o Senhas visível atrás de outra janela e peça algo | Ele avisa que trabalhou sem a imagem da tela |
| 10 | Arraste a barra, abra os Ajustes e volte | A barra volta para onde você deixou |
| 11 | Ajustes, IA, Gemini com chave: salve `teste-123` e depois remova | Aparece como salva e depois some |

## 5. Se algo der errado

- Clica fora do lugar: anote o tamanho da tela e se há segundo monitor.
- Não vê a tela mesmo depois de reabrir: clique em **Permitir** outra vez. Se nada aparecer, reinicie o Mac e tente de novo.
- O histórico em **Ajustes**, **Histórico**, diz o que ele fez em cada passo.

Para voltar à versão antiga, baixe o instalador em **Releases** no GitHub e arraste por cima.
