#!/bin/bash
# Experimento temporário: agir em um app coberto por outro.
set -u; H="$(cd "$(dirname "$0")" && pwd)"; R=/tmp/eventos.log; : > $R
swiftc -O "$H/atras.swift" -o /tmp/atras || exit 1
python3 "$H/servidor.py" $R & sw_vers; sleep 1
printf 'copiado pela pessoa' | pbcopy
capa() { osascript -e 'tell application "TextEdit"' -e activate -e 'if (count documents) = 0 then make new document' -e 'set bounds of front window to {0, 30, 1900, 1000}' -e end >/dev/null; sleep 1.5; }
fr() { lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4; }
open -a TextEdit; sleep 3; capa; echo "frente: $(fr)"
abre() { echo "-- open -g $*"; open -g "$@"; for i in 1 2 3 4 5 6 7 8 9 10; do sleep 0.5; printf '%s ' "$(fr)"; done; echo; }
abre -a Safari "http://127.0.0.1:8899/?a=safari"; sleep 3; capa; /tmp/atras "$(pgrep -x Safari)" safari $R
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --no-first-run --no-default-browser-check about:blank >/dev/null 2>&1 & sleep 8; capa
abre -a "Google Chrome" "http://127.0.0.1:8899/?a=chrome"; sleep 2; capa; /tmp/atras "$(pgrep -x 'Google Chrome' | head -1)" chrome $R
mkdir -p /tmp/el && cd /tmp/el && echo '{"name":"t","version":"1.0.0","main":"m.js"}' > package.json
echo 'const{app,BrowserWindow}=require("electron");app.whenReady().then(()=>{const w=new BrowserWindow({width:900,height:700});w.loadURL("http://127.0.0.1:8899/?a=electron")})' > m.js
npm install --silent --no-fund --no-audit electron && (./node_modules/.bin/electron . >/dev/null 2>&1 &) ; sleep 8; capa
/tmp/atras "$(pgrep -f 'Electron.app/Contents/MacOS/Electron' | head -1)" electron $R
abre -a Calculator; capa; /tmp/atras "$(pgrep -x Calculator)" calc $R keys=12+7 enter=1 press=5 press=Multiply press=6 press=Equals
abre -a "Script Editor"; sleep 3; capa; /tmp/atras "$(pgrep -x 'Script Editor')" script $R menu=N "text=olá, ação" "keys=zé" menu=W
abre -a "System Settings"; sleep 4; capa; /tmp/atras "$(pgrep -x 'System Settings')" ajustes $R row=Appearance row=General press=About click=About
abre -a Notes; sleep 4; capa; /tmp/atras "$(pgrep -x Notes)" notas $R menu=N "text=olá"
abre "$HOME/Documents"; capa; /tmp/atras "$(pgrep -x Finder)" finder $R menu=N menu=W
echo "copiado: $(pbpaste)"
