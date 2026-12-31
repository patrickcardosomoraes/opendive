#!/bin/bash
# Ensina uma tarefa no Safari de um Mac de teste, com notas fiscais inventadas, e confere a receita, o ensaio,
# a repetição, a pausa e o recibo. ensinar.sh APP PASTA. Só para máquinas descartáveis.
set -u
APP="$1/Contents/MacOS/opendive"; [ -x "$APP" ] || APP="$1"
OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"; CASA="$HOME/Library/Application Support/opendive"
mkdir -p "$OUT" "$CASA"
cp "$HERE/config.json" "$CASA/config.json"
swiftc -O "$HERE/mao.swift" -o "$OUT/mao" || exit 1
FALHAS=0
mao() { "$OUT/mao" "$@"; }
foto() { screencapture -x "$OUT/ensinar-$1.png"; }
certo() { echo "  certo: $1"; }
frente() { lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4; }
errado() { echo "  ERRADO: $1 (na frente: $(frente))"; FALHAS=$((FALHAS + 1)); mao texts "$PID" | cut -d' ' -f5- | sort -u | cut -c1-90 | paste -sd'|' - | sed 's/^/      /'; }
todos() { mao texts "$PID" | grep -F -- "$1"; }
tem() { if [ -n "$(todos "$1")" ]; then certo "${2:-aparece} \"$1\""; else errado "não aparece \"$1\""; fi; }
# espera TEXTO SEGUNDOS
espera() { for _ in $(seq 1 $(($2 * 3))); do [ -n "$(todos "$1")" ] && return 0; sleep 0.33; done; return 1; }
meio() { mao click $(($1 + $3 / 2)) $(($2 + $4 / 2)); }
# aperta NOME: o maior botão com exatamente esse nome (o ícone da barra pode ter o mesmo)
aperta() {
  read -r x y w h <<< "$(mao texts "$PID" | grep -E " AXButton $1\$" | cut -d' ' -f1-4 | sort -k3,3n | tail -1)"
  if [ -n "${x:-}" ]; then meio "$x" "$y" "$w" "$h"; else errado "não achei o botão \"$1\""; fi
}
safari() { mao texts "$(pgrep -x Safari)"; }
# na_pagina TEXTO: x y largura altura de um texto da página
na_pagina() { safari | grep -E " AX(StaticText|Link) $1\$" | tail -1 | cut -d' ' -f1-4; }
# copia VALOR: passa o mouse por cima e usa Command+C, como uma pessoa
copia() {
  read -r x y w h <<< "$(na_pagina "$1")"
  [ -z "${x:-}" ] && { errado "a página não tem \"$1\""; return; }
  mao drag "$x" $((y + h / 2)) $((x + w + 1)) $((y + h / 2)); sleep 0.4; mao cmd 8; sleep 1
}

# A 1044 abre a nota errada, a 1045 passa do limite e a 1046 não tem valor.
# Servidas daqui mesmo: o Safari não abre um arquivo a partir de outro.
python3 -m http.server 8765 --bind 127.0.0.1 --directory "$HERE/../../exemplos/notas-de-teste" >/dev/null 2>&1 & SITE=$!
trap 'kill $SITE 2>/dev/null' EXIT
sleep 1; open -a Safari "http://127.0.0.1:8765/lista.html"; sleep 5
onde() { echo "  Safari $1: $(safari | grep -v "AXMenu\|AXToolbar" | cut -c1-70 | head -${2:-14} | paste -sd'|' -)"; }
prova() { # nome comando
  for _ in $(seq 1 12); do read -r x y w h <<< "$(na_pagina "Nota 1043")"; [ -n "${x:-}" ] && break; sleep 1; done
  [ -z "${x:-}" ] && { echo "  $1: sem link"; return; }
  "$OUT/mao" "$2" $((x + w / 2)) $((y + h / 2)); sleep 1.5
  echo "  $1: $(safari | head -1 | cut -c1-60)"
  [ -n "$(safari | head -1 | grep "Notas de teste")" ] || { "$OUT/mao" cmd 123; sleep 1.5; }
}
if [ -n "${DEBUG_CLIQUE:-}" ]; then prova "sem o app, clique" click; prova "sem o app, clique de novo" click; prova "sem o app, clique contado" click1; prova "sem o app, contado de novo" click1; fi
"$APP" > "$OUT/ensinar.log" 2>&1 & PID=$!
espera "Pergunte ou peça" 20; sleep 1
read -r X Y _ <<< "$(todos "Pergunte ou peça" | head -1)"; X=$((X + 30)); Y=$((Y + 11))

comeca() {
  mao click "$X" "$Y"; sleep 0.8; aperta "Ensinar uma tarefa para eu repetir"; sleep 1
  aperta "Ensinar uma tarefa"; espera "Faça a tarefa com um item" 5; sleep 1.5
}
if [ -n "${DEBUG_CLIQUE:-}" ]; then
  prova "app aberto, clique" click; prova "app aberto, contado" click1
  comeca; prova "ensinando, contado" click1; prova "ensinando, contado de novo" click1; prova "ensinando, clique" click
  aperta "Desistir de ensinar"; sleep 1.5
fi
echo "== mostrar uma vez"
comeca; tem "Faça a tarefa com um item"
read -r x y w h <<< "$(na_pagina "Nota 1042")"; meio "$x" "$y" "$w" "$h"; sleep 2.5
[ -n "${DEBUG_CLIQUE:-}" ] && { echo "  link em $x $y $w $h"; onde "ensinando, depois do clique" 30; }
[ -n "$(na_pagina "Nota fiscal 1042")$(safari | grep "Nota fiscal 1042")" ] && certo "a nota abriu" || errado "a nota não abriu"
copia "Tecidos Aurora"; copia "R\\$ 1.250,00"
foto "1-mostrando"
tem "Clicou em “Nota 1042”"; tem "Copiou “Tecidos Aurora”"; tem "Copiou “R\$ 1.250,00”"
mao cmd 123; sleep 2; tem "Voltou para a página anterior"
aperta "Terminar"; espera "Guardar e ensaiar" 6; sleep 0.5; foto "2-receita"

[ -n "${DEBUG_CLIQUE:-}" ] && { onde "no fim" 8; }
echo "== a receita"
tem "Nota {item}"; tem "Fornecedor"; tem "Valor total"; tem "1042, 1043, 1044, 1045, 1046" "os outros itens da lista:"
read -r x y w h <<< "$(mao texts "$PID" | grep -E " AXTextField (Separar valores acima de|sem limite)" | head -1 | cut -d' ' -f1-4)"
if [ -n "${x:-}" ]; then meio "$x" "$y" "$w" "$h"; sleep 0.4; mao type "5000"; sleep 0.3; else errado "não achei o limite"; fi
[ "$(frente)" = Safari ] && certo "o Safari continua na frente" || errado "o Safari saiu da frente"

echo "== o ensaio"
aperta "Guardar e ensaiar"; espera "Repetir para 5 itens?" 8; sleep 0.8; foto "3-ensaio"
tem "Repetir para 5 itens?"; tem "Nada. Eu só abro e leio."
[ -n "$(safari | grep "Notas de teste")" ] && certo "o ensaio não saiu da lista" || errado "o ensaio mexeu na página"

echo "== repetir"
inicio=$(date +%s); aperta "Repetir os 5"
for _ in $(seq 1 90); do [ -n "$(todos "Parei, porque")$(todos "Copiar tabela")" ] && break; sleep 0.33; done; foto "4-pausa"
tem "mas a tela não mostra “1044”" "parou na nota trocada:"
sleep 0.6; aperta "Pular este"
espera "Copiar tabela" 40; sleep 0.5; foto "5-recibo"
echo "  do sim ao recibo: $(($(date +%s) - inicio)) s, contando a pausa"
tem "R\$ 318,40"; tem "Transportes Vale"; tem "acima do seu limite"; tem "Não achei “Valor total”"
[ -z "$(todos "R\$ 99,00")" ] && certo "não leu a nota errada" || errado "leu a nota errada"
[ -z "$(safari | grep PAGO)" ] && certo "nada foi pago" || errado "clicou em Pagar"
aperta "Ver as provas"; sleep 0.8; foto "6-provas"; tem "“Valor total: R\$ 318,40”, em Nota fiscal 1043" "a prova:"

echo "== senha"
open -a Safari "http://127.0.0.1:8765/entrar.html"; sleep 3
aperta "Fechar"; sleep 1
comeca
read -r x y w h <<< "$(safari | grep -E " AXTextField" | grep -v "127.0.0.1\|Address\|Search" | tail -2 | head -1 | cut -d' ' -f1-4)"
echo "  campos: $(safari | grep AXTextField | cut -c1-80 | paste -sd'|' -)"
[ -n "${x:-}" ] && meio "$x" "$y" "$w" "$h"; sleep 0.8
mao type "ana"; sleep 0.6; mao key 48; sleep 1; mao type "segredo-do-teste-987"; sleep 1.2; foto "7-senha"
tem "Digitou uma senha, que não gravei"
aperta "Terminar"; sleep 2.5; foto "8-receita-com-senha"; tem "senha"
aperta "Guardar e ensaiar"; sleep 2
[ -z "$(todos "segredo-do-teste")" ] && certo "a senha não aparece na tela" || errado "a senha aparece"
if grep -rIl "segredo-do-teste" "$CASA" "$OUT/ensinar.log" 2>/dev/null; then errado "a senha ficou em um arquivo"; else certo "a senha não ficou em nenhum arquivo"; fi
echo "  arquivos: $(find "$CASA" -name "re*-*.json" -exec stat -f '%Lp' {} \; | sort | uniq -c | paste -sd' ' -)"
find "$CASA" -name "receipt-*.json" -exec cat {} \; | python3 -c "
import json,sys
from datetime import datetime as d
r=json.loads(sys.stdin.read()); t=lambda s: d.fromisoformat(s.replace('Z','+00:00')[:26]+'+00:00') if '.' in s else d.fromisoformat(s.replace('Z','+00:00'))
for i in r['items']:
    ts=[t(x['at']) for x in i['done']]
    print('  item',i['item'],i['state'],[f['value'] for f in i['fields']],i['notes'],'%.1f s'%((ts[-1]-ts[0]).total_seconds() if ts else 0))
print('  total %.1f s'%(t(r['endedAt'])-t(r['startedAt'])).total_seconds())" || true
kill "$PID" 2>/dev/null
echo "Falhas: $FALHAS"
[ "$FALHAS" = 0 ]
