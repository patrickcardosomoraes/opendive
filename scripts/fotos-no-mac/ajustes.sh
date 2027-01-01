#!/bin/bash
# Experimento: como os Ajustes do Sistema descrevem as próprias linhas.
sw_vers; T="$(mktemp -d)"; swiftc "$(dirname "$0")/arvore.swift" -o "$T/arvore" || exit 1
open -a "System Settings"; sleep 8
echo "== janela inicial"; "$T/arvore" "$(pgrep -x "System Settings")" | head -230
exit 0
