#!/bin/bash
H="$(cd "$(dirname "$0")" && pwd)"; swiftc -O "$H/arvore.swift" -o /tmp/arvore; swiftc -O "$H/../fotos-no-mac/mao.swift" -o /tmp/mao
mkdir -p /tmp/app-electron && cd /tmp/app-electron && npm init -y >/dev/null && npm install --silent --no-fund --no-audit electron >/dev/null 2>&1; node node_modules/electron/install.js; cat node_modules/electron/package.json | grep '"version"'
ls node_modules/electron/dist | head -5; ditto node_modules/electron/dist/Electron.app /Applications/Electron.app; mkdir -p /Applications/Electron.app/Contents/Resources/app
echo '{"name":"t","version":"1.0.0","main":"m.js"}' > /Applications/Electron.app/Contents/Resources/app/package.json
echo 'const{app,BrowserWindow}=require("electron");app.whenReady().then(()=>{new BrowserWindow({width:900,height:560}).loadURL("data:text/html,<title>t</title><input aria-label=Nome><button>Guardar</button>")})' > /Applications/Electron.app/Contents/Resources/app/m.js
printf 'x' > /tmp/r.txt; open -a TextEdit /tmp/r.txt; sleep 3; TE=$(pgrep -x TextEdit); read -r L A <<< "$(/tmp/mao screen)"
caso() { # NOME visivel|coberto|frente atributos
  killall Electron 2>/dev/null; sleep 1.5; open /Applications/Electron.app; sleep 4; n="$1"; como="$2"; shift 2
  case $como in coberto) /tmp/mao frame $TE 0 30 $L $((A-30)); open -a TextEdit;; visivel) /tmp/mao frame $TE $((L/2)) 120 $((L/2)) $((A-200)); open -a TextEdit;; esac; sleep 2
  echo "== $n ($como) $*"; /tmp/arvore "$(pgrep -x Electron | head -1)" "$@"
}
caso a frente AXManualAccessibility; caso b visivel AXManualAccessibility; caso c coberto AXManualAccessibility
caso d frente AXEnhancedUserInterface; caso e visivel AXEnhancedUserInterface; caso f coberto AXEnhancedUserInterface
caso g coberto AXManualAccessibility AXEnhancedUserInterface; caso h visivel AXManualAccessibility AXEnhancedUserInterface; caso i frente
