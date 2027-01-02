#!/bin/bash
# cada passada começa do zero, com limite de tempo; a saída vai para um arquivo, que os apps abertos não seguram
export VARIANTE="${3%[0-9]}"; export OD_HORA="$2/hora.txt"; case "$VARIANTE" in mao|ambos) export OD_MAO=1;; esac; case "$VARIANTE" in tecla|ambos) export OD_TECLA=1;; esac
cd "$(dirname "$0")"; mkdir -p "$2"
limpa() { for n in opendive opendive-mcp mao TextEdit Safari Electron "Google Chrome"; do pkill -9 -x "$n"; done; pkill -9 -f "ia-de-mentira.py|agente.py|passada.sh"; sleep 1; }
for v in 1 2 3 4 5 6; do
  limpa; rm -f "$2/hora.txt"; echo "== volta $v $(date +%T)"
  ./passada.sh "$1" "$2" < /dev/null > "$2/passada.txt" 2>&1 & P=$!
  for _ in $(seq 1 100); do sleep 1; grep -q "fim da passada" "$2/passada.txt" && break; kill -0 $P 2>/dev/null || break; done
  grep "delete\|insert\|replace\|state\|chegaram\|ESCUTA\|fim da\|ERRADO" "$2/passada.txt" || tail -3 "$2/passada.txt"
done
limpa
