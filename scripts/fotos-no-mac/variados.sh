#!/bin/bash
# Usa o app de um instalador como uma pessoa usaria: o botão Instalar, pedidos com vários cliques, correções no
# meio, a parada, a voz e uma segunda tela. A IA é de mentira (ia-de-mentira.py).
# variados.sh INSTALADOR.dmg PASTA. Instala em /Applications e troca a configuração: só para máquinas descartáveis.
set -u
DMG="$1"; OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"; CASA="$HOME/Library/Application Support/opendive"
mkdir -p "$OUT" "$CASA"; cp "$HERE/config.json" "$CASA/config.json"
swiftc -O "$HERE/mao.swift" -o "$OUT/mao" || exit 1
FALHAS=0; PID=""; IA=""; TELA=""
mao() { "$OUT/mao" "$@"; }
foto() { screencapture -x "$OUT/variados-$1.png"; }
certo() { echo "  certo: $1"; }
frente() { lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4; }
errado() { echo "  ERRADO: $1 (na frente: $(frente))"; FALHAS=$((FALHAS + 1)); [ -n "$PID" ] && mao texts "$PID" | cut -d' ' -f5- | sort -u | cut -c1-110 | paste -sd'|' - | sed 's/^/      /'; }
todos() { mao texts "$PID" | grep -F -- "$1"; }
tem() { if [ -n "$(todos "$1")" ]; then certo "${2:-aparece} \"$1\""; else errado "não aparece \"$1\""; fi; }
# espera TEXTO SEGUNDOS: no OpenDive
espera() { for _ in $(seq 1 $(($2 * 3))); do [ -n "$(todos "$1")" ] && return 0; sleep 0.33; done; return 1; }
aperta() {
  read -r x y w h <<< "$(mao texts "$PID" | grep -E " AXButton $1\$" | cut -d' ' -f1-4 | sort -k3,3n | tail -1)"
  [ -n "${x:-}" ] && mao click $((x + w / 2)) $((y + h / 2)) || errado "não achei o botão \"$1\""
}
aviso() {
  local p; p="$(pgrep -x UserNotificationCenter)" || return 0
  [ -n "$(mao texts "$p")" ] || return 0
  echo "  aviso do macOS fechado: $(mao texts "$p" | cut -d' ' -f5- | sort -u | cut -c1-160 | paste -sd'|' -)"
  kill "$p"; sleep 1
}
# no APP TEXTO SEGUNDOS: espera o texto aparecer em outro app
no() { for _ in $(seq 1 $(($3 * 3))); do mao texts "$(pgrep -x "$1" | head -1)" | grep -qF -- "$2" && return 0; sleep 0.33; done; return 1; }
barra() { read -r X Y _ <<< "$(mao texts "$PID" | grep -E "Pergunte ou peça| AXTextArea " | head -1)"; X=$((${X:-0} + 30)); Y=$((${Y:-0} + 11)); }
escreve() { mao type "$1"; sleep 0.3; mao key 36; }
# pede TEXTO: abre a barra e manda
pede() {
  aviso; barra; mao click "$X" "$Y"; sleep 0.8; mao type "$1"; sleep 0.3; echo "  pedido: $1"
  # O pedido tem de estar no campo da barra antes do Enter: senão o teste provaria outra coisa.
  for _ in 1 2 3 4 5 6; do [ "$(mao field "$PID")" = "$1" ] && break; sleep 0.3; done
  if [ "$(mao field "$PID")" != "$1" ]; then errado "o pedido não chegou ao campo (barra em $X $Y, campo: \"$(mao field "$PID")\")"; mao who "$X" "$Y"; fi
  mao key 36
}
# corrige TEXTO: a barra está trabalhando, e um toque nela abre o campo
corrige() {
  read -r cx cy _ <<< "$(mao texts "$PID" | grep -E " AXButton Parar\$" | head -1)"
  mao click $((${cx:-0} - 60)) $((${cy:-0} + 12)); sleep 0.7; escreve "$1"; echo "  correção: $1"
}
recebeu() { echo "  o que a IA recebeu:"; grep -v '^$' "$OUT/ia.log" | tail -45 | cut -c1-110 | sed 's/^/    /'; }
editor() { mao texts "$(pgrep -x TextEdit)" | grep AXTextArea | cut -d' ' -f6- | paste -sd'|' -; }
fecha() { [ -n "$PID" ] && { kill "$PID" 2>/dev/null; wait "$PID" 2>/dev/null; }; PID=""; sleep 1; }
abre() { env -u LANG -u LC_ALL -u LC_CTYPE "$APP" > "$OUT/variados-app.log" 2>&1 & PID=$!; espera "Pergunte ou peça" 20; sleep 1; barra; }
trap 'kill $IA $TELA $PID 2>/dev/null; hdiutil detach "$OUT/disco" -force >/dev/null 2>&1' EXIT
python3 "$HERE/ia-de-mentira.py" "$OUT/ia.log" & IA=$!
echo "Tela de $(mao screen)"

echo "== o botão Instalar"
hdiutil attach "$DMG" -nobrowse -readonly -mountpoint "$OUT/disco" >/dev/null || exit 1
# Uma versão antiga já instalada: tem de ir para o Lixo, e não sumir.
rm -rf /Applications/OpenDive.app; ditto "$OUT/disco/OpenDive.app" /Applications/OpenDive.app; echo antiga > /tmp/antiga; cp /tmp/antiga /Applications/OpenDive.app/marca-antiga
# Aberto de /Volumes, como no Finder.
hdiutil detach "$OUT/disco" >/dev/null; VOL=$(hdiutil attach "$DMG" -nobrowse -readonly | grep -o "/Volumes/.*" | head -1); echo "  aberto de $VOL"
APP="$VOL/OpenDive.app/Contents/MacOS/opendive"; abre
foto "1-instalar"; tem "Instalar em Aplicativos"
aperta "Instalar"
for _ in $(seq 1 40); do NOVO=$(pgrep -f "^/Applications/OpenDive.app/Contents/MacOS/opendive" | head -1); [ -n "$NOVO" ] && break; sleep 0.5; done
if [ -n "${NOVO:-}" ]; then certo "reabriu de /Applications"; else errado "não reabriu de /Applications"; fi
[ -e /Applications/OpenDive.app/marca-antiga ] && errado "a versão antiga ficou no lugar" || certo "a versão nova tomou o lugar da antiga"
ls "$HOME/.Trash" 2>/dev/null | grep -q OpenDive && certo "a antiga está no Lixo" || errado "a antiga não está no Lixo"
pgrep -f "^$VOL" >/dev/null && errado "o app do instalador continua aberto" || certo "o app do instalador fechou"
codesign --verify --deep --strict /Applications/OpenDive.app && certo "a cópia instalada está inteira" || errado "a cópia instalada não confere"
if [ -n "${NOVO:-}" ]; then PID=$NOVO; espera "Pergunte ou peça" 10; sleep 1; foto "1-instalado"
  [ -z "$(todos "Instalar em Aplicativos")" ] && certo "não pede mais para instalar" || errado "ainda pede para instalar"; kill "$NOVO"; sleep 1.5; PID=""; fi
hdiutil detach "$VOL" -force >/dev/null 2>&1
APP="/Applications/OpenDive.app/Contents/MacOS/opendive"

echo "== pedidos com vários cliques"
killall "System Settings" TextEdit Calculator Safari "Google Chrome" 2>/dev/null; sleep 2; osascript -e 'tell application "Finder" to close every window' >/dev/null 2>&1; abre
echo "  janelas abertas: $(mao windows)"
pede "me responda uma coisa"
espera "Pronto" 12 && certo "responde sem nenhuma janela aberta" || errado "recusou sem nenhuma janela aberta"
# As pastas do pedido estão na barra lateral do Finder, que pode vir escondida.
defaults write com.apple.finder ShowSidebar -bool true; killall Finder; sleep 3; open "$HOME/Documents"; sleep 2
pede "Abra os Ajustes do Sistema e entre em Geral, depois em Sobre"
espera "Abri as informações" 30 && certo "disse que abriu" || { errado "não terminou"; recebeu; }
no "System Settings" "macOS" 5 && mao texts "$(pgrep -x "System Settings")" | grep -qE "AXStaticText (Name|Chip|Memory|Serial number)" && certo "os Ajustes estão em Sobre" || { errado "os Ajustes não estão em Sobre"; mao texts "$(pgrep -x "System Settings")" | cut -d' ' -f5- | tail -25 | cut -c1-70 | paste -sd'|' -; }
foto "2-sobre"
pede "No Finder, passa por Aplicativos, Documentos e Transferências"
# As pastas da barra lateral só abrem com o Finder na frente: ele pergunta antes.
espera "Pode trazer" 20 && { certo "pediu a tela para trocar de pasta"; aperta "Pode trazer"; } || errado "não pediu a tela"
espera "Passei pelas três" 40 && certo "disse que passou" || { errado "não terminou"; recebeu; }
mao texts "$(pgrep -x Finder)" | grep -q "AXWindow Downloads" && certo "o Finder está em Downloads" || { errado "o Finder não está em Downloads"; mao texts "$(pgrep -x Finder)" | grep AXWindow; }
foto "3-finder"
pede "abre a calculadora e aperta 7 vezes 8 igual pra mim"
espera "Apertei os quatro" 25 && certo "disse que apertou" || errado "não terminou"
mao texts "$(pgrep -x Calculator)" | grep -q "56" && certo "a Calculadora mostra 56" || { errado "a Calculadora não mostra 56"; mao texts "$(pgrep -x Calculator)" | grep StaticText; }
foto "4-calculadora"
pede "faz uma lista de compras num documento novo com arroz e feijão"
espera "A lista está" 25 && certo "disse que escreveu" || errado "não terminou"
T="$(editor)"; echo "  documento: $T"; case "$T" in *Compras*Arroz*Feijão*) certo "as três linhas estão lá";; *) errado "falta texto no documento";; esac
foto "5-lista"

echo "== correção no meio da tarefa"
killall TextEdit 2>/dev/null; sleep 1
pede "escreva um bilhete para o João dizendo que a entrega é amanhã"
espera "Parar" 5; sleep 1.5; foto "6-trabalhando"; corrige "troque João por Maria"
espera "Escrevi o bilhete para Maria" 30 && certo "terminou com a correção" || errado "não terminou com a correção"
T="$(editor)"; echo "  documento: $T"
case "$T" in *João*) errado "o plano antigo foi escrito";; *Maria*) certo "só o texto corrigido foi escrito";; *) errado "nada foi escrito";; esac
foto "6-corrigido"
pede "Feche o documento do Editor de Texto sem salvar"; espera "Agora não" 12 && certo "pediu autorização" || errado "não pediu autorização"
foto "7-cartao"; corrige "não, deixa aberto"
espera "deixei o documento aberto" 15 && certo "entendeu a correção no cartão" || errado "não respondeu à correção no cartão"
[ -z "$(todos "Agora não")" ] && certo "o cartão saiu da tela" || errado "o cartão continua na tela"
case "$(editor)" in *Maria*) certo "o documento continua aberto";; *) errado "o documento foi fechado";; esac
foto "7-depois"

echo "== parar com outro app na frente"
agora() { python3 -c 'import time; print(int(time.time() * 1000))'; }
# para DE-ONDE: manda parar com ⌘⇧Esc e mede até o botão Parar sumir da barra.
para() {
  [ -n "$(mao texts "$PID" | grep -E " AXButton Parar\$")" ] && certo "estava trabalhando" || errado "a tarefa não estava em andamento"
  local antes passou=""; antes=$(agora); mao combo 53 command shift
  for _ in $(seq 1 15); do
    passou="$passou $(($(agora) - antes))"
    [ -z "$(mao texts "$PID" | grep -E " AXButton Parar\$")" ] && { certo "parou $1 em até $(($(agora) - antes)) ms (olhei em:$passou)"; return; }
  done
  errado "não parou $1 (olhei em:$passou)"
}
pede "faça uma tarefa demorada"; espera "Parar" 5; sleep 1; para "com a barra na frente"; sleep 1
open -a Safari; sleep 6
pede "faça outra tarefa demorada"; espera "Parar" 5; sleep 1; open -a Safari; sleep 2; para "com o Safari na frente"
echo "  teclas que ficaram apertadas: $(mao held)"
foto "8-parou"

echo "== a voz"
barra; mao click "$X" "$Y"; sleep 0.8; aperta "Falar"; sleep 2; foto "9-voz"
echo "  depois de tocar em Falar: $(mao texts "$PID" | cut -d' ' -f5- | sort -u | cut -c1-90 | paste -sd'|' -)"
echo "  entradas de som: $(system_profiler SPAudioDataType 2>/dev/null | grep -c "Input Channels")"
aviso; sleep 2; echo "  4 s depois: $(mao texts "$PID" | cut -d' ' -f5- | sort -u | cut -c1-90 | paste -sd'|' -)"
mao key 53; sleep 0.5; mao key 53; sleep 0.5

echo "== segunda tela"
fecha; clang -fobjc-arc -framework Cocoa "$HERE/segunda-tela.m" -o "$OUT/segunda-tela" && { "$OUT/segunda-tela" > "$OUT/tela.log" 2>&1 & TELA=$!; sleep 4; }
cat "$OUT/tela.log"; echo "  telas: $(mao screens | paste -sd';' -)"
if [ "$(mao screens | wc -l)" -ge 2 ]; then
  read -r SX SY SW SH <<< "$(mao screens | sed -n 2p)"; abre; echo "  barra em $X $Y"
  mao drag "$X" "$Y" $((SX + SW / 2)) $((SY + 300)); sleep 2; barra; echo "  arrastada para $X $Y"
  [ "$X" -ge "$SX" ] && [ "$X" -lt $((SX + SW)) ] && certo "a barra foi para a segunda tela" || errado "a barra não foi para a segunda tela"
  pede "Quanto é 128x47?"; espera "6.016" 8 && certo "respondeu na segunda tela" || errado "não respondeu na segunda tela"
  read -r nx ny _ <<< "$(todos "6.016" | head -1)"; [ "${nx:-0}" -ge "$SX" ] && certo "a nota abriu na segunda tela ($nx $ny)" || errado "a nota abriu fora da segunda tela (${nx:-?})"
  # A janela do outro app também na segunda tela.
  read -r wx wy _ <<< "$(mao texts "$(pgrep -x TextEdit)" | grep AXWindow | head -1)"; open -a TextEdit; sleep 1
  mao drag $((wx + 200)) $((wy + 12)) $((SX + 400)) $((SY + 500)); sleep 1.5; echo "  Editor de Texto em $(mao texts "$(pgrep -x TextEdit)" | grep AXWindow | head -1)"
  screencapture -x "$OUT/variados-10-tela1.png" "$OUT/variados-10-tela2.png"
  pede "Feche o documento do Editor de Texto sem salvar"; espera "Agora não" 12 && certo "pediu autorização na segunda tela" || errado "não pediu autorização"
  aperta "Clicar"; espera "Fechei" 8 && certo "fechou na segunda tela" || errado "não fechou"
  [ -z "$(editor)" ] && certo "o documento fechou de verdade" || errado "o documento continua aberto"
  kill "$TELA"; TELA=""; sleep 6; barra; echo "  telas: $(mao screens | paste -sd';' -), barra em $X $Y"
  read -r W H <<< "$(mao screen)"; [ "$X" -lt "$W" ] && [ "$Y" -lt "$H" ] && [ "$X" -gt 30 ] && certo "sem a segunda tela, a barra voltou" || errado "a barra ficou fora da tela"
fi
echo "== histórico (últimos passos)"
tail -60 "$HOME/Library/Application Support/opendive/audit.jsonl" 2>/dev/null | python3 -c '
import json,sys
for l in sys.stdin:
    e=json.loads(l); t=e.get("timing") or {}
    print("  ",e["timestamp"][11:23],e["outcome"],t.get("lookMs"),t.get("thinkMs"),t.get("actMs"),e["summary"][:90])'
echo "Falhas: $FALHAS"
