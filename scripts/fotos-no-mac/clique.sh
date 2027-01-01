#!/bin/bash
# Experimento: em que situação o primeiro clique da demonstração não abre o link.
set -u
APP="$1"; OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"; CASA="$HOME/Library/Application Support/opendive"
mkdir -p "$OUT" "$CASA"; cp "$HERE/config.json" "$CASA/config.json"
swiftc -O "$HERE/mao.swift" -o "$OUT/mao" || exit 1
mao() { "$OUT/mao" "$@"; }
todos() { mao texts "$PID" | grep -F -- "$1"; }
aperta() { read -r x y w h <<< "$(mao texts "$PID" | grep -E " AXButton $1\$" | cut -d' ' -f1-4 | sort -k3,3n | tail -1)"; [ -n "${x:-}" ] && mao click $((x + w / 2)) $((y + h / 2)) || echo "  sem botão $1"; }
safari() { mao texts "$(pgrep -x Safari)"; }
python3 -m http.server 8765 --bind 127.0.0.1 --directory "$HERE/../../exemplos/notas-de-teste" >/dev/null 2>&1 & SITE=$!
trap 'kill $SITE 2>/dev/null' EXIT
abriu() { for t in $(seq 1 12); do sleep 0.25; safari | grep -q "Nota fiscal 1042" && { echo "  ABRIU no clique $1 (volta $t)"; return 0; }; done; echo "  não abriu no clique $1"; return 1; }
tenta() {
  echo "== $1"; open -a Safari "http://127.0.0.1:8765/lista.html"; sleep 4
  if [ "$2" = com ]; then
    "$APP" > "$OUT/clique.log" 2>&1 & PID=$!
    for _ in $(seq 1 40); do [ -n "$(todos "Pergunte ou peça")" ] && break; sleep 0.4; done; sleep 1
    read -r X Y _ <<< "$(todos "Pergunte ou peça" | head -1)"; echo "  barra em ${X:-?} ${Y:-?}"
    if [ "${3:-}" = alto ]; then mao drag $((X + 30)) $((Y + 11)) 512 90; sleep 1.5; read -r X Y _ <<< "$(todos "Pergunte ou peça" | head -1)"; echo "  barra levada para ${X:-?} ${Y:-?}"; fi
    mao click $((X + 30)) $((Y + 11)); sleep 0.8; aperta "Ensinar uma tarefa para eu repetir"; sleep 1; aperta "Ensinar uma tarefa"; sleep 2.5
  fi
  read -r x y w h <<< "$(safari | grep -E " AX(StaticText|Link) Nota 1042\$" | tail -1 | cut -d' ' -f1-4)"
  echo "  link em ${x:-?} ${y:-?} ${w:-?} ${h:-?}"; mao who $((x + w / 2)) $((y + h / 2))
  for c in 1 2 3; do mao click $((x + w / 2)) $((y + h / 2)); abriu $c && break; done
  [ "$2" = com ] && { kill "$PID"; wait "$PID" 2>/dev/null; }; sleep 1
}
tenta "sem o OpenDive" sem
tenta "com o OpenDive, barra no lugar inicial" com
tenta "com o OpenDive, barra no alto e no meio" com alto
defaults write com.apple.WindowManager GloballyEnabled -bool true; sleep 3; defaults write com.apple.WindowManager GloballyEnabled -bool false; sleep 3
tenta "depois do Organizador Visual, sem o OpenDive" sem
tenta "depois do Organizador Visual, com o OpenDive" com
exit 0
