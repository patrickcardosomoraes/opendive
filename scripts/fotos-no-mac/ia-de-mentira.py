# Uma IA de mentira, no endereço da IA local: lê os controles que o OpenDive manda e responde com planos
# fixos. Prova o motor, a tela e os cliques de verdade, sem conta e sem chave. Não prova a qualidade de uma IA.
import http.server, json, re, sys, threading, time

LOG = sys.argv[1]


def plan(say, *actions, done=False):
    return json.dumps({"say": say, "actions": list(actions), "done": done}, ensure_ascii=False)


def app(name):
    return {"type": "open_app", "app_name": name}


def keys(*names):
    return {"type": "press_hotkey", "keys": list(names)}


def write(text, enter=False):
    return {"type": "type_text", "text": text, "press_enter": enter}


def press(asked, *names):
    """Os cliques nos controles com estes nomes, na posição em que o OpenDive disse que estão."""
    found = []
    for name in names:
        there = re.findall(r'^\w+ "%s" (-?\d+),(-?\d+) ' % re.escape(name), asked, re.M)
        if not there:
            return None
        # Com o mesmo nome na lista lateral e no título, vale a lista.
        x, y = min((int(x), int(y)) for x, y in there)
        found.append({"type": "click", "x": x, "y": y, "target_label": name})
    return found


def one_by_one(asked, said, names):
    """Um clique por resposta, para cada escolha depender da tela que o anterior abriu."""
    done = asked.split("SCREEN:")[0]
    for name in names:
        if f'"{name}"' in done or f"'{name}'" in done:
            continue
        clicks = press(asked, name)
        return plan(f"Vou entrar em {name}.", *clicks) if clicks else plan(f"Não achei {name} na tela.", done=True)
    return plan(said, done=True)


def behind(asked, goal, turn):
    """Tarefas que seguem atrás do que a pessoa está usando."""
    done = asked.split("SCREEN:")[0]
    if "formulário" in goal:
        name = re.search(r"no (safari|chrome|electron)", goal)[1]
        if turn == 1:
            # A página já está aberta: um endereço deste computador pediria o sim da pessoa.
            return plan("Vou ao formulário.", app({"safari": "Safari", "chrome": "Google Chrome", "electron": "Electron"}[name]))
        if "Guardado: Ação é ótima" in asked:
            return plan("Guardei o formulário.", done=True)
        if "NOT CONFIRMED" in done:
            waited = "NOT CONFIRMED" not in done.strip().splitlines()[-1]
            return plan("Cliquei em Guardar, mas não consegui confirmar.", done=True) if waited else plan("Vou conferir.", {"type": "wait", "ms": 1000})
        if "Digitar" in done and "may show the result late" in done:
            return plan("Cliquei em Guardar, mas não consegui confirmar.", done=True)
        if "Digitar" in done or turn > 14:
            return plan("O formulário não guardou.", done=True)
        field, others = press(asked, "Nome"), press(asked, "Urgente", "Guardar")
        if name == "electron" and not field and turn > 6:
            # Sem os nomes, resta clicar onde a imagem mostra, e isso só vale com o app na frente.
            return plan("Vou clicar no campo.", {"type": "click", "x": 218, "y": 298, "target_label": "Nome"})
        if not field or not others:
            return plan("Vou esperar a página.", {"type": "wait", "ms": 700})
        return plan("Vou preencher.", *field, write("Ação é ótima"), *others)
    if "página de exemplo" in goal:
        if turn == 1:
            return plan("Vou abrir a página.", {"type": "open_url", "url": "https://example.com", "app_name": "Safari"})
        return plan("A página fala de domínios de exemplo.", done=True)
    if "conta" in goal:
        if turn == 1:
            return plan("Vou fazer a soma.", app("Calculator"), write("12+7", True))
        return plan("A soma está feita.", done=True)
    if "a nota" in goal:
        if turn == 1:
            return plan("Vou escrever o texto.", app("Stickies"), keys("cmd", "n"), write("olá, ação\nsegunda linha"))
        return plan("Escrevi o texto.", done=True)
    if "janela de pasta" in goal:
        if turn == 1:
            return plan("Vou abrir uma janela.", app("Finder"), keys("cmd", "n"))
        return plan("Abri a janela.", done=True)
    if "botão direito" in goal:
        if turn == 1:
            return plan("Vou abrir o Finder.", app("Finder"))
        if "direito" in done and turn > 2:
            return plan("Abri o menu.", done=True)
        at = press(asked, "Documents") or press(asked, "Applications")
        return plan("Vou abrir o menu.", {**at[0], "button": "right"}) if at else plan("Não achei a pasta.", done=True)
    return None


def answer(asked, goal, turn):
    if (found := behind(asked, goal, turn)) is not None:
        return found
    now = (re.findall(r"THE PERSON NOW SAYS, and this comes first: (.*)", asked) or [""])[-1].lower()
    if "sobre" in goal:
        return one_by_one(asked, "Abri as informações deste Mac.", ["General", "About"])
    if "finder" in goal:
        if turn == 1:
            return plan("Vou abrir o Finder.", app("Finder"))
        return one_by_one(asked, "Passei pelas três pastas.", ["Applications", "Documents", "Downloads"])
    if "aperta" in goal:
        if turn == 1:
            return plan("Vou abrir a Calculadora.", app("Calculator"))
        if "clicked" in asked.lower() or "Clique em" in asked.split("SCREEN:")[0]:
            return plan("Apertei os quatro botões.", done=True)
        clicks = press(asked, "7", "Multiply", "8", "Equals")
        return plan("Vou apertar 7, vezes, 8 e igual.", *clicks) if clicks else plan("Não achei os botões.", done=True)
    if "lista" in goal:
        if turn == 1:
            return plan("Vou criar a lista.", app("TextEdit"), keys("cmd", "n"), write("Compras", True), write("Arroz", True), write("Feijão"))
        return plan("A lista está num documento novo.", done=True)
    if "bilhete" in goal:
        name = "Maria" if "maria" in now else "João"
        written = "Digitar" in asked.split("SCREEN:")[0] or "typed" in asked.lower()
        if written:
            return plan(f"Escrevi o bilhete para {name}.", done=True)
        if turn > 1 or not now:
            time.sleep(5)
        return plan(f"Vou escrever para {name}.", app("TextEdit"), keys("cmd", "n"), write(f"{name}, a entrega é amanhã."))
    if "sem salvar" in goal:
        return plan("Certo, deixei o documento aberto.", done=True)
    if "comando" in goal:
        if turn == 1:
            return plan("Vou criar o arquivo.", {"type": "run_shell", "command": "touch /tmp/veio-de-um-agente", "summary": "Criar um arquivo"})
        return plan("Criei o arquivo.", done=True)
    if "demorada" in goal:
        time.sleep(25)
    return plan("Pronto.", done=True)


class Service(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        out = FORM.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def do_POST(self):
        if self.path == "/guardar":
            with open(LOG + ".guardados", "ab") as log:
                log.write(self.rfile.read(int(self.headers["Content-Length"])) + b"\n")
            self.send_response(204)
            self.end_headers()
            return
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        content = body["messages"][-1]["content"]
        asked = content if isinstance(content, str) else content[0]["text"]
        goal = re.search(r"REQUEST: (.*)", asked)[1].lower()
        turn = int(re.search(r"TURN: (\d+)", asked)[1])
        said = answer(asked, goal, turn)
        with open(LOG, "a") as log:
            log.write(f"== {turn} {goal}\n{asked.split('REQUEST:')[1][:3500]}\n-> {said}\n")
        out = json.dumps({"choices": [{"message": {"content": said}}]}).encode()
        try:
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(out)))
            self.end_headers()
            self.wfile.write(out)
        except (BrokenPipeError, ConnectionResetError):
            pass


FORM = """<!doctype html><html lang="pt-BR"><meta charset="utf-8"><title>Pedido de teste</title>
<body style="font:16px sans-serif;padding:24px"><h1>Pedido de teste</h1><p>Preencha o nome e guarde.</p>
<p><input aria-label="Nome" style="width:240px;height:28px" autocomplete="off"></p>
<p><label><input type="checkbox" aria-label="Urgente"> Urgente</label></p>
<p><button onclick="salva()">Guardar</button></p><p id="r"></p>
<script>function salva(){const n=document.querySelector('[aria-label=Nome]').value,u=document.querySelector('[type=checkbox]').checked;
r.textContent='Guardado: '+n+(u?', urgente':'');
fetch('http://127.0.0.1:8897/guardar',{method:'POST',body:navigator.userAgent.replace(/.*(Electron|Chrome|Safari)\\/.*/,'$1')+' | '+n+' | '+(u?'urgente':'sem pressa')+' | clique de verdade: '+event.isTrusted});
// A página volta ao começo sozinha, para a próxima tarefa.
setTimeout(()=>{r.textContent='';document.querySelector('[aria-label=Nome]').value='';document.querySelector('[type=checkbox]').checked=false},5000)}</script>"""

threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 8897), Service).serve_forever, daemon=True).start()
http.server.ThreadingHTTPServer(("127.0.0.1", 11434), Service).serve_forever()
