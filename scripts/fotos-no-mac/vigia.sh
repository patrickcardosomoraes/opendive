#!/bin/bash
# Fecha o aviso de rede local que o macOS do GitHub abre sozinho, e devolve a frente a quem estava nela.
# Só esse aviso: os outros são assunto do teste. vigia.sh PASTA
MAO="$1/mao"; DONO=""
quem() { lsappinfo info -only name "$(lsappinfo front)" | cut -d'"' -f4; }
while sleep 0.5; do
  [ -x "$MAO" ] || continue
  P="$(pgrep -x UserNotificationCenter)"
  if [ -n "$P" ] && "$MAO" texts "$P" 2>/dev/null | grep -q "devices on local networks"; then
    NA_FRENTE="$(quem)"
    kill "$P"
    # Um app aberto enquanto o aviso aparecia fica onde está: o teste já conta com ele na frente.
    if [ "$NA_FRENTE" = UserNotificationCenter ] && [ -n "$DONO" ]; then
      echo "$(date +%T) fechei o aviso de rede local, e a frente volta para $DONO" >> "$1/vigia.log"
      sleep 0.3; open -a "$DONO"
    else
      echo "$(date +%T) fechei o aviso de rede local, com ${NA_FRENTE:-ninguém} na frente" >> "$1/vigia.log"
    fi
    continue
  fi
  AGORA="$(quem)"
  [ "$AGORA" = UserNotificationCenter ] || DONO="$AGORA"
done
