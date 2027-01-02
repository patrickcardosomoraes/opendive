#!/bin/bash
# Abre o app em um Mac de teste, usa como uma pessoa usaria, confere o que aparece e fotografa.
# fotos.sh APP PASTA. Troca a configuração do OpenDive e a aparência do Mac: só para máquinas descartáveis.
set -u
APP="$1/Contents/MacOS/opendive"; OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$OUT" "$HOME/Library/Application Support/opendive"
cp "$HERE/config.json" "$HOME/Library/Application Support/opendive/config.json"
swiftc -O "$HERE/mao.swift" -o "$OUT/mao" || exit 1
# Sem isto, a máquina de teste mostra uma cor chapada no lugar do vidro.
defaults write com.apple.universalaccess reduceTransparency -bool false
FALHAS=0
mao() { "$OUT/mao" "$@"; }
foto() { screencapture -x "$OUT/$1.png"; }
aparencia() { osascript -e "tell application \"System Events\" to tell appearance preferences to set dark mode to $1"; sleep 1.5; }
certo() { echo "  certo: $1"; }
frente() { lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4; }
# Um aviso do próprio macOS pode aparecer no meio e ficar na frente de tudo: diz qual era e o fecha.
aviso() {
  local p; p="$(pgrep -x UserNotificationCenter)" || return 0
  [ "$(frente)" = UserNotificationCenter ] || return 0
  echo "  aviso do macOS fechado: $(mao texts "$p" | cut -d' ' -f5- | sort -u | cut -c1-160 | paste -sd'|' -)"
  kill "$p"; sleep 1; open -a "${1:-TextEdit}"; sleep 1
}
errado() { echo "  ERRADO: $1 (na frente: $(frente))"; FALHAS=$((FALHAS + 1)); mao texts "$PID" | cut -d' ' -f5- | sort -u | cut -c1-60 | paste -sd'|' - | sed 's/^/      /'; mao texts "$(pgrep -x TextEdit)" 2>/dev/null | cut -d' ' -f5- | sort -u | cut -c1-60 | head -4 | paste -sd'|' - | sed 's/^/      TextEdit: /'; }
# acha TEXTO: x y largura altura do primeiro elemento do OpenDive que tem esse texto
acha() { mao texts "$PID" | grep -E " AX(StaticText|Heading|Button|TextArea|RadioButton) " | grep -F -- "$1" | head -1 | cut -d' ' -f1-4; }
tem() { if [ -n "$(acha "$1")" ]; then certo "${2:-aparece} \"$1\""; else errado "não aparece \"$1\""; fi; }
# aperta NOME: clica no botão que tem exatamente esse nome
aperta() {
  read -r x y w h <<< "$(mao texts "$PID" | grep -E " AXButton $1\$" | head -1 | cut -d' ' -f1-4)"
  [ -n "${x:-}" ] && mao click $((x + w / 2)) $((y + h / 2)) || errado "não achei o botão \"$1\""
}
# segue APP: a barra não pode tirar o outro app da frente
segue() { [ "$(frente)" = "$1" ] && certo "$2: o $1 continua na frente" || errado "$2: o $1 saiu da frente"; }
cliques() { mao texts "$(pgrep -x Safari)" | grep -o "Cliques na página: [0-9]*" | head -1 | grep -o "[0-9]*$"; }
read -r W H <<< "$(mao screen)"
echo "Tela de $W x $H"
abre() {
  aviso Safari
  sed "s/<body>/<body class=\"$1\">/" "$HERE/pagina.html" > "$OUT/pagina-${1:-clara}.html"
  open -a Safari "$OUT/pagina-${1:-clara}.html"; sleep 4
  env -u LANG -u LC_ALL -u LC_CTYPE "$APP" > "$OUT/app-$2.log" 2>&1 & PID=$!
  sleep 5
  # A primeira leitura só acorda a página: os textos chegam um pouco depois.
  BX=""
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    read -r BX BY BW BH <<< "$(acha "Pergunte ou peça")"
    [ -n "${BX:-}" ] && break
    sleep 1
  done
  echo "Campo da barra em ${BX:-?} ${BY:-?}, ${BW:-?} x ${BH:-?}"
  # Um ponto do meio da barra parada.
  X=$((${BX:-0} + 30)); Y=$((${BY:-0} + 11))
}
fecha() { kill "$PID" 2>/dev/null; wait "$PID" 2>/dev/null; sleep 1; }
# vidro FOTO TEXTO APARENCIA [LADO]: a cor do vazio à direita do texto, ou do fim do botão com LADO=-26
vidro() {
  read -r x y w h <<< "$(acha "$2")"
  [ -z "${x:-}" ] && { errado "não aparece \"$2\", então não dá para medir o vidro"; return; }
  echo "  vidro em $1: $(mao stats "$OUT/$1.png" $((x + w + ${4:-4})) $((y + 2)) 22 $((h > 14 ? h - 6 : 8)) "$3")"
}
SOMA="128 × 47 = 6.016"
IDEIA="Descubra o que ocupa espaço na Mesa"

for look in claro escuro; do
  echo "== $look"
  aparencia "$([ $look = escuro ] && echo true || echo false)"
  abre "" "$look"
  foto "$look-1-parada"
  antes=$(cliques)
  mao click $((X - 110)) "$Y"; sleep 0.8; foto "$look-2-clique-ao-lado"
  # O primeiro clique em uma janela que não está na frente só a traz para a frente: já prova que passou.
  [ "$(frente)" = Safari ] || [ "$(cliques)" != "$antes" ] && certo "o clique ao lado da barra passou para o Safari" || errado "o clique ao lado da barra não passou"
  mao click "$X" "$Y"; sleep 0.8; foto "$look-3-aberta"
  tem "Fazer sozinho" "um toque abre a barra:"
  vidro "$look-3-aberta" "$IDEIA" "$look" -26
  segue Safari "barra aberta"
  mao type "Quanto é 128x47?"; sleep 0.6; foto "$look-4-escrevendo"
  tem "Quanto é 128x47?" "o que se digita vai para a barra:"
  mao key 36; sleep 2.5; foto "$look-5-resposta"
  tem "$SOMA"
  mao click "$X" "$Y"; sleep 0.6
  mao type "Abra o Editor de Texto e escreva num documento novo: Teste da versão, com ação."; sleep 0.3; mao key 36; sleep 0.5
  foto "$look-6-trabalhando"
  sleep 6; foto "$look-7-notas"
  tem "Escrevi" "a nota conta:"
  mao texts "$(pgrep -x TextEdit)" | grep -qF "Teste da versão, com ação" && certo "os acentos chegaram certos ao Editor de Texto" || errado "os acentos não chegaram certos"
  presas="$(mao held)"; [ -z "$presas" ] && certo "nenhuma tecla ficou presa depois do atalho" || errado "ficou presa: $presas"
  aviso Safari
  mao click "$X" "$Y"; sleep 0.6
  mao type "Feche sem salvar"; sleep 0.3; mao key 36; sleep 1.2; foto "$look-8-fechando"
  sleep 2.8; foto "$look-8-autorizacao"
  tem "Agora não"; tem "Parar"; tem "$SOMA" "recolhida, continua lá:"
  vidro "$look-8-autorizacao" "Esperando você" "$look"
  read -r x y w h <<< "$(acha "Agora não")"
  [ -n "${x:-}" ] && { mao click $((x + w / 2)) $((y + h / 2)); sleep 1.5; }
  [ -z "$(acha "Agora não")" ] && certo "o não vale com o mouse" || errado "o cartão continua na tela"
  segue Safari "depois do não"
  aviso Safari
  mao click "$X" "$Y"; sleep 0.6
  mao type "Feche sem salvar"; sleep 0.3; mao key 36; sleep 3
  aperta "Clicar"; for _ in $(seq 1 12); do sleep 0.5; [ -n "$(acha "Fechei")" ] && break; done; foto "$look-9-fechado"
  tem "Fechei" "o sim vale na primeira vez:"
  segue Safari "depois do sim"
  fecha
  killall -9 TextEdit 2>/dev/null; sleep 0.5
done

for fundo in escuro cor; do
  for look in claro escuro; do
    echo "== $look sobre fundo $fundo"
    aparencia "$([ $look = escuro ] && echo true || echo false)"
    abre "$fundo" "fundo-$fundo-$look"
    mao click "$X" "$Y"; sleep 0.8; foto "fundo-$fundo-$look"
    vidro "fundo-$fundo-$look" "$IDEIA" "$look" -26
    mao type "Quanto é 128x47?"; sleep 0.3; mao key 36; sleep 2.5; foto "fundo-$fundo-$look-resposta"
    if [ "$fundo$look" = corescuro ]; then
      mao drag "$X" "$Y" 5 $((H - 5)); sleep 2; foto "canto-de-baixo"
      read -r bx by bw bh <<< "$(acha "Pergunte ou peça")"; read -r nx ny nw nh <<< "$(acha "$SOMA")"
      echo "  solta no canto: barra em ${bx:-?} ${by:-?}, nota em ${nx:-?} ${ny:-?}"
      [ "${bx:--1}" -ge 0 ] && [ $((${by:-9999} + ${bh:-0})) -le "$H" ] && [ "${ny:-9999}" -lt "${by:-0}" ] \
        && certo "a barra fica inteira na tela e a nota abre para cima" || errado "a barra ou a nota ficou fora do lugar"
    fi
    fecha
  done
done

echo "== com o Organizador Visual ligado"
aparencia false
defaults write com.apple.WindowManager GloballyEnabled -bool true; sleep 2
abre "" palco; DONO="$(frente)"
mao click "$X" "$Y"; sleep 0.8
mao type "Abra o Editor de Texto e escreva num documento novo: Teste da versão, com ação."; sleep 0.3; mao key 36
for t in 1 2 3 4 5 6 7 8 9 10 11 12; do sleep 0.7; [ -n "$(acha "Escrevi")" ] && break; done
foto "palco-1-escreveu"; tem "Escrevi" "escreveu (volta $t):"
aviso
mao click "$X" "$Y"; sleep 0.8; segue "$DONO" "barra aberta"
mao type "Feche o documento Sem Título do Editor de Texto sem salvar"; sleep 0.3; mao key 36
for t in 1 2 3 4 5 6 7 8 9 10 11 12; do sleep 0.7; [ -n "$(acha "Agora não")" ] && break; done
foto "palco-2-autorizacao"; echo "  cartão na volta $t"
aperta "Clicar"; sleep 3; foto "palco-3-fechou"
tem "Fechei" "o sim vale na primeira vez:"
# Do canto de baixo até o alto, com a barra embaixo da janela.
read -r bx by bw bh <<< "$(acha "Pergunte ou peça")"
mao drag $((bx + 30)) $((by + 11)) $((W / 2)) $((H - 60)); sleep 1.5
read -r bx by bw bh <<< "$(acha "Pergunte ou peça")"; echo "  embaixo: ${bx:-?} ${by:-?}"
mao drag $((bx + 30)) $((by + 11)) $((W / 2)) 90; sleep 1.5; foto "palco-4-alto"
read -r bx by bw bh <<< "$(acha "Pergunte ou peça")"
[ "${by:-9999}" -lt 160 ] && certo "a barra sobe até o alto (${bx:-?} ${by:-?})" || errado "a barra parou em ${bx:-?} ${by:-?}"
fecha
defaults write com.apple.WindowManager GloballyEnabled -bool false

echo "== tempo de cada passo (ms: olhar, pensar, agir)"
python3 - <<'PY'
import json, os
for line in open(os.path.expanduser("~/Library/Application Support/opendive/audit.jsonl")):
    e = json.loads(line); t = e.get("timing") or {}
    print(" ", e["timestamp"][11:23], e["outcome"], t.get("lookMs"), t.get("thinkMs"), t.get("actMs"), e["summary"][:50])
PY

rm -f "$OUT/mao"
grep -h "panicked" "$OUT"/*.log && FALHAS=$((FALHAS + 1))
echo "Falhas: $FALHAS"
[ "$FALHAS" = 0 ]
