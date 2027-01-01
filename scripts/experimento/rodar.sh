#!/bin/bash
# Experimento temporário: agir em um app coberto por outro.
set -u; H="$(cd "$(dirname "$0")" && pwd)"; R=/tmp/eventos.log; : > $R
swiftc -O "$H/atras.swift" -o /tmp/atras || exit 1
python3 "$H/servidor.py" $R & sw_vers; sleep 1
printf 'copiado pela pessoa' | pbcopy
echo capa > /tmp/capa.txt; capa() { open -a TextEdit /tmp/capa.txt; sleep 1; /tmp/atras capa; sleep 1; }
fr() { lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4; }
open -a TextEdit; sleep 3; capa; echo "frente: $(fr)"
abre() { echo "-- open -g $*"; open -g "$@"; for i in 1 2 3 4 5 6 7 8 9 10; do sleep 0.5; printf '%s ' "$(fr)"; done; echo; }
abre -a Calculator; capa; /tmp/atras "$(pgrep -x Calculator)" calc $R keys=12+7 enter=1 press=5 press=Multiply press=6 press=Equals click=7 click=8
abre -a "Script Editor"; sleep 3; capa; /tmp/atras "$(pgrep -x 'Script Editor')" script $R menu=N "text=olá, ação" "keys=zé" menu=W
abre -a "System Settings"; sleep 4; capa; /tmp/atras "$(pgrep -x 'System Settings')" ajustes $R row=Appearance row=General press=About
abre -a Notes; sleep 4; capa; /tmp/atras "$(pgrep -x Notes)" notas $R menu=N "text=olá"
abre "$HOME/Documents"; capa; /tmp/atras "$(pgrep -x Finder)" finder $R menu=N menu=W
echo "copiado: $(pbpaste)"
