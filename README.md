# OpenDive

Um agente para o seu Mac que cabe em uma barra. Você conversa, ele mostra onde clicar ou faz por você, aceita correção no meio e pergunta antes de qualquer coisa sensível.

![O OpenDive pedindo autorização antes de rodar um comando](docs/imagens/aprovacao.png)

Código aberto, feito em Tauri 2 (Rust, React e TypeScript). Usa a IA que você já paga.

## Três modos

- **Mostrar:** marca na tela onde clicar, na ordem. Não clica em nada.
- **Fazer comigo:** faz as partes seguras e pergunta antes de rodar comandos, apagar, enviar ou pagar.
- **Fazer sozinho:** segue sem perguntar o que é seguro. As proteções abaixo continuam valendo.

## Enquanto você usa o Mac

O OpenDive trabalha no app de trás enquanto você continua no seu. O mouse, o teclado e o texto que você copiou ficam com você, e uma setinha azul mostra onde ele age. Se um app só aceitar a ação na frente, ele pergunta antes de usar a tela. Onde funciona e onde não: [docs/plano.md](docs/plano.md). Para desligar: **Ajustes**, **Geral**.

## Atalhos

| Atalho | O que faz |
| --- | --- |
| ⌘⇧Espaço | Chama o OpenDive de qualquer app |
| ⌘⇧Esc | Para tudo, de qualquer app, mesmo no meio de uma ação |
| Esc | Com a barra na frente: recusa um pedido ou, duas vezes, para a tarefa |

## Escolha a IA

- **Assinatura:** Claude Pro ou Max, ChatGPT Plus ou Pro, conta Google. Funciona pelos programas oficiais de cada um.
- **Chave de API:** Gemini, Claude, OpenAI ou OpenRouter. A chave fica nas Chaves do macOS.
- **No seu Mac:** Ollama, LM Studio ou MLX. Nada sai do computador.

Para usar uma assinatura, instale o programa oficial e entre na sua conta:

```bash
npm install -g @anthropic-ai/claude-code && claude auth login   # Claude
npm install -g @openai/codex && codex login                     # ChatGPT
npm install -g @google/gemini-cli && gemini                     # Google
```

## Proteções

- **Apps que ele nunca olha:** gerenciadores de senha, bancos e janelas anônimas. A lista é sua e é conferida antes e depois de cada captura. Se um deles estiver visível atrás de outra janela, o OpenDive trabalha sem a imagem da tela.
- **Você vê o que autoriza:** o pedido mostra o comando, o script ou o texto exato, não só o resumo da IA. Só comandos que apenas leem ficam recolhidos em **Ver detalhes**.
- **Texto suspeito na tela:** se uma página tentar dar ordens à IA, toda ação passa a pedir autorização, em qualquer modo.
- **Registro só no Mac:** o histórico guarda o que foi feito. Nenhuma imagem ou áudio é guardado.

O que as proteções não garantem: a imagem da tela vai para a IA que você escolheu, a não ser que ela rode no seu Mac, e a detecção de texto suspeito não pega tudo. Acompanhe a barra enquanto ele trabalha.

## Outros agentes

O Claude Code, o Codex e outros programas com MCP podem pedir tarefas ao OpenDive aberto:

```bash
claude mcp add --transport stdio --scope user opendive -- /Applications/OpenDive.app/Contents/MacOS/opendive-mcp
codex mcp add opendive -- /Applications/OpenDive.app/Contents/MacOS/opendive-mcp
```

Na primeira vez, a barra pergunta se você quer conectar. Cada pedido mostra de quem é, e nenhum agente se autoriza: apagar, enviar, pagar e rodar comandos continuam esperando o seu sim na barra. Em **Ajustes**, **Agentes**, você vê e desconecta cada um.

## Rodar no Mac

Precisa de macOS 13 ou mais novo, Node 20 ou mais novo, pnpm, Rust e das ferramentas de linha de comando do Xcode.

```bash
pnpm install
pnpm tauri dev               # abre o app em modo de desenvolvimento
./scripts/setup-macos.sh     # testa e gera o instalador .dmg
```

Quer só experimentar? Veja [como testar no Mac](docs/testar-no-mac.md).

## Testes

```bash
pnpm test
pnpm build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

Fora do Mac, o app abre com um computador simulado: dá para ver todas as telas, mas nenhum clique é real.

## Próximos passos

O [plano](docs/plano.md) traz a ordem do que vem, incluindo o botão do orbe para se ligar ao OpenDive.
