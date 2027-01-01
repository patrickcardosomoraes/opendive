#!/usr/bin/env bash
set -euo pipefail

echo "=== OpenDive — Setup & Build para macOS ==="

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "Aviso: Este script compila o pacote nativo .app/.dmg no macOS."
  echo "No Linux, use 'pnpm test', 'pnpm build' e 'cargo test --manifest-path src-tauri/Cargo.toml'."
  exit 1
fi

command -v node >/dev/null || { echo "Instale Node.js 20+: brew install node"; exit 1; }
command -v pnpm >/dev/null || { echo "Instale pnpm: npm install -g pnpm"; exit 1; }
command -v cargo >/dev/null || { echo "Instale Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"; exit 1; }

echo "1/4 Instalando dependências frontend..."
pnpm install --frozen-lockfile

echo "2/4 Rodando testes frontend e Rust..."
pnpm test
cargo test --locked --manifest-path src-tauri/Cargo.toml

echo "3/4 Compilando bundle nativo macOS (.app e .dmg)..."
APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}" pnpm tauri build
if [[ -d "src-tauri/target/release/bundle/macos/OpenDive.app" && "${APPLE_SIGNING_IDENTITY:--}" == "-" ]]; then
  codesign --force --sign - --identifier dev.opendive.mcp "src-tauri/target/release/bundle/macos/OpenDive.app/Contents/MacOS/opendive-mcp"
  codesign --force --sign - --entitlements src-tauri/entitlements.plist --identifier dev.opendive.desktop "src-tauri/target/release/bundle/macos/OpenDive.app"
fi

echo "4/4 Pronto! Instale o .dmg gerado em:"
echo "    src-tauri/target/release/bundle/dmg/"
echo ""
echo "Depois de abrir o OpenDive no Mac, vá em Ajustes, Permissões, e libere:"
echo "  - Gravação de Tela (Screen Recording)"
echo "  - Acessibilidade (Accessibility)"
echo "  - Automação (Apple Events)"
