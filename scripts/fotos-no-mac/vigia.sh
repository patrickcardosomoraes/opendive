#!/bin/bash
# Fecha o aviso de rede local que o macOS do GitHub abre sozinho, e devolve a frente a quem estava nela.
# Só esse aviso: os outros são assunto do teste. vigia.sh PASTA
MAO="$1/mao"; DONO=""
while sleep 0.5; do
  [ -x "$MAO" ] || continue
  P="$(pgrep -x UserNotificationCenter)"
  if [ -n "$P" ] && "$MAO" texts "$P" 2>/dev/null | grep -q "devices on local networks"; then
    kill "$P"; echo "$(date +%T) fechei o aviso de rede local, e a frente volta para ${DONO:-ninguém}" >> "$1/vigia.log"
    [ -n "$DONO" ] && { sleep 0.3; open -a "$DONO"; }
    continue
  fi
  AGORA="$(lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4)"
  [ "$AGORA" = UserNotificationCenter ] || DONO="$AGORA"
done
