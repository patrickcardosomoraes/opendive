#!/bin/bash
# cada passada começa do zero, com limite de tempo
export VARIANTE="${3%[0-9]}"; [ "$VARIANTE" = sem ] && export OD_SEM_ESCUTA=1
cd "$(dirname "$0")"
for v in 1 2 3 4 5 6; do
  echo "== volta $v $(date +%T)"; pkill -x opendive; pkill -f ia-de-mentira.py; sleep 1
  perl -e 'alarm 110; exec @ARGV' ./passada.sh "$1" "$2" 2>&1 | grep "delete\|insert\|replace\|state\|chegaram\|ESCUTA\|fim da\|ERRADO: o texto"
done
