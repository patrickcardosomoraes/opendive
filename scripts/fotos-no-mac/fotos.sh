#!/bin/bash
# Abre o app em um Mac de teste, usa como uma pessoa usaria e fotografa a tela.
# fotos.sh APP PASTA. Troca a configuração do OpenDive e a aparência do Mac: só para máquinas descartáveis.
set -u
APP="$1/Contents/MacOS/opendive"; OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$OUT" "$HOME/Library/Application Support/opendive"
cp "$HERE/config.json" "$HOME/Library/Application Support/opendive/config.json"
swiftc -O "$HERE/mao.swift" -o "$OUT/mao" || exit 1
mao() { "$OUT/mao" "$@"; }
foto() { screencapture -x "$OUT/$1.png"; }
diga() { mao type "$1"; sleep 0.3; mao key 36; }
read -r W H <<< "$(mao screen)"
echo "Tela de $W x $H"
# O primeiro lugar da barra: 190 da direita, 120 abaixo da barra de menus.
X=$((W - 190)); Y=$((H > 900 ? 150 : 145))
abre() {
  open -a Safari "file://$HERE/pagina.html#$1"; sleep 4
  "$APP" > "$OUT/app-$2.log" 2>&1 & PID=$!
  sleep 5
}
fecha() { kill "$PID" 2>/dev/null; wait "$PID" 2>/dev/null; sleep 1; }

for aparencia in claro escuro; do
  if [ "$aparencia" = escuro ]; then dark=true; else dark=false; fi
  osascript -e "tell application \"System Events\" to tell appearance preferences to set dark mode to $dark"; sleep 2
  abre "" "$aparencia"
  foto "$aparencia-1-parada"
  # Ao lado da barra só há janela vazia: o clique tem de chegar à página.
  mao click $((X - 150)) "$Y"; sleep 0.6; foto "$aparencia-2-clique-ao-lado"
  mao click $((X - 20)) "$Y"; sleep 0.8; foto "$aparencia-3-aberta"
  mao type "Quanto é 128x47?"; sleep 0.6; foto "$aparencia-4-escrevendo"
  mao key 36; sleep 2.5; foto "$aparencia-5-resposta"
  mao click $((X - 20)) "$Y"; sleep 0.6
  diga "Abra o Editor de Texto e escreva num documento novo: Teste do OpenDive."; sleep 0.5; foto "$aparencia-6-trabalhando"
  sleep 6; foto "$aparencia-7-notas"
  mao click $((X - 20)) "$Y"; sleep 0.6
  diga "Feche sem salvar"; sleep 4; foto "$aparencia-8-autorizacao"
  mao key 53; sleep 1.5
  fecha
done
for fundo in escuro cor; do
  for dark in false true; do
    osascript -e "tell application \"System Events\" to tell appearance preferences to set dark mode to $dark"; sleep 1
    abre "$fundo" "fundo-$fundo-$dark"
    mao click $((X - 20)) "$Y"; sleep 0.6; diga "Quanto é 128x47?"; sleep 2.5; open -a Safari; sleep 1
    foto "fundo-$fundo-$([ $dark = true ] && echo escuro || echo claro)"
    [ "$fundo$dark" = cortrue ] && { mao drag $((X - 20)) "$Y" 5 $((H - 5)); sleep 2; foto "canto-de-baixo"; }
    fecha
  done
done
rm -f "$OUT/mao"
grep -h "panicked\|error" "$OUT"/*.log || true
