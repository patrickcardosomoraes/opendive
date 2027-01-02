#!/bin/bash
# Alguém escreve no Editor de Texto enquanto o OpenDive faz tarefas em outros apps, atrás.
# Confere três coisas em cada tarefa: ela foi feita, nada do que a pessoa digitou se perdeu, e o app da frente,
# o mouse e o que ela copiou ficaram como estavam. atras.sh APP PASTA. Só para máquinas descartáveis.
set -u
APP="$1/Contents/MacOS/opendive"; MCP="$1/Contents/MacOS/opendive-mcp"; OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"
CASA="$HOME/Library/Application Support/opendive"
mkdir -p "$OUT" "$CASA"; rm -rf "$HOME/Library/Application Support/opendive/agents"
cp "$HERE/config.json" "$CASA/config.json"
[ -x "$OUT/mao" ] || swiftc -O "$HERE/mao.swift" -o "$OUT/mao" || exit 1
FALHAS=0; PID=""; IA=""; VIGIA=""; IALOG="$OUT/ia-atras.log"; : > "$IALOG.guardados"
mao() { "$OUT/mao" "$@"; }
foto() { screencapture -x "$OUT/atras-$1.png"; }
certo() { echo "  certo: $1"; }
errado() { echo "  ERRADO: $1"; FALHAS=$((FALHAS + 1)); }
todos() { mao texts "$PID" | grep -F -- "$1"; }
espera() { for _ in $(seq 1 $(($2 * 3))); do [ -n "$(todos "$1")" ] && return 0; sleep 0.33; done; return 1; }
aperta() {
  sleep 0.7; read -r x y w h <<< "$(mao texts "$PID" | grep -E " AXButton $1\$" | cut -d' ' -f1-4 | tail -1)"
  [ -n "${x:-}" ] && mao click $((x + w / 2)) $((y + h / 2)) || errado "não achei o botão \"$1\""
}
pergunta() { python3 "$HERE/agente.py" "$MCP" claude-code "$@"; }
frente() { lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4; }
trap 'kill $IA $PID $VIGIA 2>/dev/null' EXIT

# O corretor do Mac mudaria o que a pessoa digita, e a comparação não valeria.
for k in NSAutomaticSpellingCorrectionEnabled NSAutomaticCapitalizationEnabled NSAutomaticPeriodSubstitutionEnabled NSAutomaticQuoteSubstitutionEnabled NSAutomaticDashSubstitutionEnabled NSAutomaticTextCompletionEnabled NSAutomaticInlinePredictionEnabled; do
  defaults write -g $k -bool false; defaults write com.apple.TextEdit $k -bool false
done
killall "Google Chrome" Electron TextEdit Safari Calculator Stickies "System Settings" 2>/dev/null; sleep 1
python3 "$HERE/ia-de-mentira.py" "$IALOG" & IA=$!
[ -d /Applications/Electron.app ] || { rm -rf /tmp/app-electron; mkdir -p /tmp/app-electron; (cd /tmp/app-electron && npm init -y >/dev/null && npm install --silent --no-fund --no-audit electron && node node_modules/electron/install.js) 2>&1 | tail -3; }
if [ ! -d /Applications/Electron.app ] && [ -d /tmp/app-electron/node_modules/electron/dist/Electron.app ]; then
  ditto /tmp/app-electron/node_modules/electron/dist/Electron.app /Applications/Electron.app
  mkdir -p /Applications/Electron.app/Contents/Resources/app
  echo '{"name":"t","version":"1.0.0","main":"m.js"}' > /Applications/Electron.app/Contents/Resources/app/package.json
  echo 'const{app,BrowserWindow}=require("electron");app.whenReady().then(()=>{new BrowserWindow({width:900,height:560}).loadURL("http://127.0.0.1:8897/")})' > /Applications/Electron.app/Contents/Resources/app/m.js
fi
# O primeiro início do Chrome em um Mac novo faz perguntas.
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --no-first-run --no-default-browser-check about:blank >/dev/null 2>&1 & sleep 7

printf '' > /tmp/rascunho.txt; open -a TextEdit /tmp/rascunho.txt; sleep 3; TE="$(pgrep -x TextEdit)"
env -u LANG -u LC_ALL -u LC_CTYPE "$APP" > "$OUT/atras-app.log" 2>&1 & PID=$!; espera "Pergunte ou peça" 20; sleep 1
open -a TextEdit; sleep 1
pergunta see_screen '{}' > "$OUT/resposta.txt" & ESPERA=$!
espera "Conectar o Claude Code ao OpenDive?" 10; aperta "Conectar"; wait $ESPERA
read -r LARGO ALTO <<< "$(mao screen)"
printf 'o que eu copiei' | pbcopy

DIGITADO=""; : > "$OUT/vigia-atras.log"
mao watch > "$OUT/vigia-atras.log" & VIGIA=$!
# tarefa NOME PEDIDO [antes de terminar]
tarefa() {
  echo "== $1"; open -a TextEdit; sleep 0.8
  # A pessoa clica no próprio documento e escreve sem parar.
  mao click $((JX + 60)) $((JY + 90)); sleep 0.2; mao cmd 125; sleep 0.3
  local de; de="$(python3 -c 'import time; print(time.time())')"
  if [ "${VARIANTE:-}" = nada ]; then sleep 7 & else pergunta run_task "{\"goal\":\"$2\"}" > "$OUT/resposta.txt" & fi; local p=$!
  local n=0 fim=$((SECONDS + ${3:-45}))
  while kill -0 $p 2>/dev/null && [ $SECONDS -lt $fim ]; do
    n=$((n + 1)); local texto="$1 $n, "; mao type "$texto"; DIGITADO="$DIGITADO$texto"
    [ $n = 9 ] && foto "$4"
  done
  for i in 1 2 3 4 5 6; do n=$((n + 1)); texto="$1 $n, "; mao type "$texto"; DIGITADO="$DIGITADO$texto"; done
  if kill -0 $p 2>/dev/null; then kill $p; echo "    ficou aberta; parar: $(pergunta stop '{}' | head -1 | cut -c1-160)"; contexto; fi; wait $p 2>/dev/null
  echo "    $(grep -o '"state": "[a-z_]*"\|"result": "[^"]*"\|"why": "[^"]*"' "$OUT/resposta.txt" | tr '\n' ' ')"; sleep 0.5
  confere "$de"
}
# O que a IA viu e o que já tinha sido feito, no último pedido.
contexto() { python3 - "$IALOG" <<'P'
import sys
last = open(sys.argv[1]).read().split("TURN:")[-1]
keep = [l for l in last.splitlines() if l.startswith(("- ", "SCREEN:", "PICTURE")) or ('"' in l and l[:1].isupper())]
print("\n".join("    " + l[:150] for l in keep[:45]))
P
}
confere() {
  local escrito; escrito="$(mao field "$TE")"
  if [ "$escrito" = "$DIGITADO" ]; then certo "os ${#DIGITADO} caracteres da pessoa chegaram todos ao documento dela"
  else errado "o texto da pessoa mudou"; python3 - "$DIGITADO" "$escrito" <<'P'
import difflib, sys
for tag, a, b, c, d in difflib.SequenceMatcher(None, *sys.argv[1:3], autojunk=False).get_opcodes():
    if tag != "equal": print("     ", tag, repr(sys.argv[1][a:b][:80]), "->", repr(sys.argv[2][c:d][:80]))
P
    DIGITADO="$escrito"; fi
  python3 - "$OUT/vigia-atras.log" "$1" <<'P'
import sys, time
lines = [l.rstrip("\n").split(" ", 1) for l in open(sys.argv[1]) if " " in l]
start = float(sys.argv[2]); before = [l for l in lines if float(l[0]) <= start][-1:]
now = before + [l for l in lines if float(l[0]) > start]
end = time.time(); away = 0
for (t, what), (after, _) in zip(now, now[1:] + [[str(end), ""]]):
    if not what.startswith("TextEdit"): away += float(after) - max(float(t), start)
what = [l[1].split(" | ") for l in now]
apps = list(dict.fromkeys(w[0] for w in what))
print(f"     na frente: {', '.join(apps)}; fora do app da pessoa: {away * 1000:.0f} ms")
print("     mouse:", "parado" if len({w[1] for w in what}) == 1 else sorted({w[1] for w in what})[:6], "| cópia:", "intacta" if len({w[2] for w in what}) == 1 else "MUDOU")
P
  [ "$(pbpaste)" = "o que eu copiei" ] && certo "o que ela copiou continua lá" || errado "a área de transferência virou: $(pbpaste | head -c 60)"
  [ "$(frente)" = TextEdit ] && certo "o app dela está na frente" || { errado "na frente está: $(frente)"; }
}

# mostra APP : a janela dele fica logo atrás do documento da pessoa, com a metade esquerda à vista.
mostra() {
  open -a "$1"; sleep 1.5; mao frame "$(pgrep -x "$1" | head -1)" 0 60 760 560; open -a TextEdit; sleep 1
}
recebeu() {
  tail -1 "$IALOG.guardados" | sed 's/^/    a página recebeu: /'
  [ "$(grep -c "Ação é ótima | urgente" "$IALOG.guardados")" = 1 ] && certo "a página recebeu o nome e a caixa marcada" || { errado "a página não recebeu o formulário"; contexto; }
  grep -q "Guardei o formulário\|não consegui confirmar" "$OUT/resposta.txt" && certo "contou o que aconteceu de verdade" || { errado "a página guardou e a resposta diz outra coisa"; contexto; }
  sleep 6 # a página volta ao começo antes de ser coberta
  : > "$IALOG.guardados"
}
# As páginas já estavam abertas, como numa manhã de trabalho.
open -a Safari "http://127.0.0.1:8897/?em=safari"; sleep 3; open -a "Google Chrome" "http://127.0.0.1:8897/?em=chrome"; sleep 3; open -a Electron; sleep 3
echo "== com metade das janelas à vista, onde a setinha aparece"
JX=$((LARGO / 2)); JY=120; mao frame "$TE" $JX $JY $((LARGO / 2)) $((ALTO - 200)); sleep 0.5
mostra Safari; tarefa "safari à vista" "preencha o formulário no safari" 45 safari-a-vista; recebeu
sed "s/^/ESCUTA hora /" "$OUT/hora.txt" | head -8; grep "escrever\|campo\|setinha\|clique" "$OUT/atras-app.log"; grep "^[0-9]" "$OUT/vigia-atras.log" | sed "s/^/ESCUTA tela /" | tail -4; echo "fim da passada"
