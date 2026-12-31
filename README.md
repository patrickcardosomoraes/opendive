# OpenDive

**OpenDive** é um agente desktop open-source de controle de computador e guia visual para **macOS** construído em **Tauri v2 (Rust + React/TypeScript)** — projetado para ser multi-LLM, compatível com suas assinaturas existentes, híbrido (Accessibility Tree + AppleScript/Shell + Visão) e privado por padrão.

## Principais Diferenciais

- **Use suas assinaturas (CLIs oficiais):**
  - **Claude Pro / Max** via Claude Code CLI (`claude login`)
  - **ChatGPT Plus / Pro** via OpenAI Codex CLI (`codex login`)
  - **Google AI / Gemini** via Gemini CLI (`gemini`)
- **APIs diretas (BYOK) + Modelos Locais:**
  - Google Gemini API, Anthropic Claude API, OpenAI API, OpenRouter (chaves armazenadas no **Keychain do macOS**).
  - **Ollama / LM Studio / MLX** 100% offline no Apple Silicon.
  - **Roteamento inteligente** (modelo rápido em passos simples) + **Fallback automático**.
- **3 Modos de Operação:**
  - **Guia Visual (Overlay):** desenha círculos, caixas e passos numerados em uma janela transparente *click-through* por cima dos seus apps — **zero cliques**.
  - **Copiloto:** executa ações seguras e abre um diálogo nativo de confirmação antes de comandos de Terminal, exclusões, envios ou pagamentos.
  - **Autônomo:** fluxo contínuo com *kill switch* imediato (`Esc` duas vezes).
- **Automação Híbrida Nativa no macOS:**
  - Leitura da **Accessibility Tree** via JXA (`System Events`) para coordenadas exatas.
  - Cliques, atalhos e scroll nativos via **CoreGraphics (`CGEvent`)**.
  - Digitação Unicode (acentos em português) sem erros + **AppleScript** + **Shell (`zsh`)**.
- **Privacidade & Segurança por Design:**
  - Lista de bloqueio automática (1Password, Keychain Access, bancos, abas anônimas) verificada *antes* da captura de tela.
  - Scanner heurístico de **Prompt Injection** no texto visível da tela.
  - Auditoria local em JSONL (nenhuma imagem ou áudio é retido).

## Rodando no macOS

```bash
# 1. Instale as dependências
pnpm install

# 2. Modo desenvolvimento (abre janela Tauri nativa no Mac)
pnpm tauri dev

# 3. Gerar instalador .dmg para macOS
./scripts/setup-macos.sh
```

### Configurando suas assinaturas (opcional)

Instale e autentique o CLI oficial da assinatura que você já paga:

```bash
# Claude Pro / Max
npm install -g @anthropic-ai/claude-code && claude login

# ChatGPT Plus / Pro
npm install -g @openai/codex && codex login

# Google AI / Gemini
npm install -g @google/gemini-cli && gemini
```

Depois clique em **Detectar CLIs** na aba **Provedores** do OpenDive.

## Testes

```bash
# Testes frontend (Vitest + Testing Library)
pnpm test

# Build de produção frontend + verificação TypeScript
pnpm build

# Testes backend Rust (segurança, blocklist, prompt injection, parser, CLI bridges, agent runtime)
cargo test --manifest-path src-tauri/Cargo.toml
```
