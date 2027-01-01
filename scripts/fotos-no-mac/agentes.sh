#!/bin/bash
# Outros programas pedindo coisas ao OpenDive: a pergunta para conectar, uma tarefa, a autorização com o nome de
# quem pediu, a parada, o app protegido, e o Claude Code e o Codex de verdade com uma IA de mentira atrás deles.
# agentes.sh APP PASTA. Troca a configuração e esquece os agentes conectados: só para máquinas descartáveis.
set -u
APP="$1/Contents/MacOS/opendive"; MCP="$1/Contents/MacOS/opendive-mcp"; OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"
CASA="$HOME/Library/Application Support/opendive"; PORTA="$CASA/agents"
mkdir -p "$OUT" "$CASA"; rm -rf "$HOME/Library/Application Support/opendive/agents"
# A Calculadora faz o papel de um app protegido.
sed 's/"KeePassXC"/"Calculator"/' "$HERE/config.json" > "$CASA/config.json"
[ -x "$OUT/mao" ] || swiftc -O "$HERE/mao.swift" -o "$OUT/mao" || exit 1
FALHAS=0; PID=""; IA=""; IA2=""
mao() { "$OUT/mao" "$@"; }
foto() { screencapture -x "$OUT/agentes-$1.png"; }
certo() { echo "  certo: $1"; }
errado() { echo "  ERRADO: $1"; FALHAS=$((FALHAS + 1)); [ -n "$PID" ] && mao texts "$PID" | cut -d' ' -f5- | sort -u | cut -c1-110 | paste -sd'|' - | sed 's/^/      /'; }
todos() { mao texts "$PID" | grep -F -- "$1"; }
espera() { for _ in $(seq 1 $(($2 * 3))); do [ -n "$(todos "$1")" ] && return 0; sleep 0.33; done; return 1; }
some() { for _ in $(seq 1 $(($2 * 3))); do [ -z "$(todos "$1")" ] && return 0; sleep 0.33; done; return 1; }
# Um controle pelo nome inteiro, com um clique de mouse de verdade.
aperta() {
  sleep 0.7; read -r x y w h <<< "$(mao texts "$PID" | grep -E " AXButton $1\$" | cut -d' ' -f1-4 | tail -1)"
  [ -n "${x:-}" ] && mao click $((x + w / 2)) $((y + h / 2)) || errado "não achei o botão \"$1\""
}
pergunta() { python3 "$HERE/agente.py" "$MCP" "$@"; }
# volta TEXTO DESCRIÇÃO < resposta
volta() { local r; r="$(cat "$OUT/resposta.txt")"; echo "    $r" | cut -c1-300; case "$r" in *"$1"*) certo "$2";; *) errado "$2 (esperava $1)";; esac; }
trap 'kill $IA $IA2 $PID 2>/dev/null' EXIT

echo "== o programa dentro do app"
echo "  $("$MCP" --version), feito para $(lipo -archs "$MCP")"
case "$(lipo -archs "$MCP")" in *x86_64*arm64* | *arm64*x86_64*) certo "serve para os dois tipos de Mac";; *) errado "falta um tipo de Mac";; esac
codesign --verify --strict "$MCP" && certo "assinado com o app" || errado "sem assinatura"
pergunta claude-code see_screen '{}' > "$OUT/resposta.txt"; volta "não está aberto" "com o app fechado, pede para abrir"
pgrep -x opendive >/dev/null && errado "abriu o app sozinho" || certo "não abriu o app sozinho"

python3 "$HERE/ia-de-mentira.py" "$OUT/ia-agentes.log" & IA=$!
open -a TextEdit; sleep 3
env -u LANG -u LC_ALL -u LC_CTYPE "$APP" > "$OUT/agentes-app.log" 2>&1 & PID=$!; espera "Pergunte ou peça" 20; sleep 1
ls -ld "$PORTA" "$PORTA/app.sock" | cut -c1-120
[ "$(stat -f %Lp "$PORTA") $(stat -f %Lp "$PORTA/app.sock")" = "700 600" ] && certo "só o dono abre a porta" || errado "outros usuários alcançam a porta"

echo "== conectar"
open -a TextEdit; sleep 1
pergunta claude-code see_screen '{}' > "$OUT/resposta.txt" & ESPERA=$!
espera "Conectar o Claude Code ao OpenDive?" 10 && certo "perguntou antes" || errado "não perguntou"
foto "1-conectar"; aperta "Conectar"; wait $ESPERA; volta '"is": "screen"' "depois do sim, vê os nomes dos botões"
ls -l "$PORTA" | cut -c1-120

echo "== um comando pedido por um agente"
rm -f /tmp/veio-de-um-agente
pergunta claude-code run_task '{"goal":"rode um comando"}' > "$OUT/resposta.txt" & ESPERA=$!
espera "Pedido do Claude Code" 12 && certo "a autorização diz quem pediu" || errado "a autorização não diz quem pediu"
[ -n "$(todos "touch /tmp/veio-de-um-agente")" ] && certo "o comando está à vista" || errado "o comando não aparece"
foto "2-autorizar"; aperta "Agora não"; wait $ESPERA; volta '"not_authorized"' "o agente sabe que não foi autorizado"
[ -e /tmp/veio-de-um-agente ] && errado "o comando rodou sem o sim" || certo "o comando não rodou"
pergunta claude-code run_task '{"goal":"rode um comando"}' > "$OUT/resposta.txt" & ESPERA=$!
espera "Pedido do Claude Code" 12; espera "touch /tmp/veio-de-um-agente" 5; aperta "Rodar"; wait $ESPERA; volta '"state": "done"' "com o sim, terminou"
[ -e /tmp/veio-de-um-agente ] && certo "o comando rodou" || errado "o comando não rodou"
foto "3-feito"

echo "== marcar na tela"
pergunta claude-code show_on_screen '{"marks":[{"button":"Não existe","text":"x"}]}' > "$OUT/resposta.txt"; volta '"not_found": ["Não existe"]' "não marca o que não achou"

echo "== um app protegido"
open -a Calculator; sleep 3
pergunta claude-code see_screen '{}' > "$OUT/resposta.txt"; volta '"why": "protected"' "não olha para o app protegido"
grep -qi calc "$OUT/resposta.txt" && errado "disse o nome do app protegido" || certo "não disse qual é"
killall Calculator; open -a TextEdit; sleep 2

echo "== parar o que veio de fora"
pergunta claude-code run_task '{"goal":"faça uma tarefa demorada"}' > "$OUT/resposta.txt" & ESPERA=$!
espera "Parar" 8; sleep 1
pergunta codex-mcp-client see_screen '{}' > "$OUT/outro.txt"; grep -q '"busy"' "$OUT/outro.txt" && certo "outro agente ouve que está ocupado" || { errado "outro agente entrou no meio"; cat "$OUT/outro.txt"; }
mao combo 53 command shift; wait $ESPERA; volta '"state": "stopped"' "⌘⇧Esc parou"
pergunta claude-code run_task '{"goal":"faça outra tarefa demorada"}' > "$OUT/resposta.txt" & ESPERA=$!
espera "Deixar o Claude Code continuar pedindo?" 8 && certo "depois da parada, espera um sim" || errado "voltou a pedir sem um sim"
foto "4-de-novo"; aperta "Agora não"; wait $ESPERA; volta '"refused"' "o não vale"

echo "== o Claude Code e o Codex de verdade"
kill $PID; wait $PID 2>/dev/null; PID=""; rm -rf "$HOME/Library/Application Support/opendive/agents"
env -u LANG -u LC_ALL -u LC_CTYPE "$APP" >> "$OUT/agentes-app.log" 2>&1 & PID=$!; espera "Pergunte ou peça" 20; open -a TextEdit; sleep 1
python3 "$HERE/ia-dos-agentes.py" & IA2=$!
TMP="$(mktemp -d)"; cd "$TMP" || exit 1
if npm install --silent --no-fund --no-audit --prefix "$TMP" @anthropic-ai/claude-code@2.1.358 @openai/codex@0.180.0 >/dev/null 2>&1; then
  export PATH="$TMP/node_modules/.bin:$PATH" DISABLE_AUTOUPDATER=1 CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
  claude mcp add --transport stdio --scope user opendive -- "$MCP" >/dev/null; claude mcp list 2>&1 | grep opendive | sed 's/^/  /'
  ANTHROPIC_BASE_URL=http://127.0.0.1:8898 ANTHROPIC_API_KEY=sk-ant-de-mentira claude -p "veja a tela" --allowedTools mcp__opendive__see_screen < /dev/null > "$OUT/resposta.txt" 2>&1 & ESPERA=$!
  espera "Conectar o Claude Code ao OpenDive?" 25 && certo "o Claude Code bateu à porta" || errado "o Claude Code não chegou"
  aperta "Conectar"; wait $ESPERA; volta 'TextEdit' "o Claude Code viu a tela"
  codex mcp add opendive -- "$MCP" >/dev/null 2>&1
  OPENAI_API_KEY=x codex exec --skip-git-repo-check --sandbox read-only -c model_provider=teste -c 'model_providers.teste={name="teste",base_url="http://127.0.0.1:8898/v1",wire_api="responses",env_key="OPENAI_API_KEY"}' -m teste "veja a tela" < /dev/null > "$OUT/codex.txt" 2>&1 & ESPERA=$!
  espera "Conectar o Codex ao OpenDive?" 25 && certo "o Codex bateu à porta" || errado "o Codex não chegou"
  aperta "Conectar"; wait $ESPERA; grep VOLTOU "$OUT/codex.txt" | tail -1 > "$OUT/resposta.txt"; volta 'TextEdit' "o Codex viu a tela"
else
  errado "não consegui instalar o Claude Code e o Codex nesta máquina"
fi
grep -o '"summary":"[^"]*","outcome":"[^"]*"\|"requestedBy":"[^"]*"' "$CASA/audit.jsonl" | tail -12 | paste -sd' ' -
echo "Falhas: $FALHAS"
