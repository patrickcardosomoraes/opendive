# Uma IA de mentira, no endereço da IA local: lê os controles que o OpenDive manda e responde com planos
# fixos. Prova o motor, a tela e os cliques de verdade, sem conta e sem chave. Não prova a qualidade de uma IA.
import http.server, json, re, sys, time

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
        at = re.search(r'^\w+ "%s" (-?\d+),(-?\d+) ' % re.escape(name), asked, re.M)
        if not at:
            return None
        found.append({"type": "click", "x": int(at[1]), "y": int(at[2]), "target_label": name})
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


def answer(asked, goal, turn):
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

    def do_POST(self):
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


http.server.ThreadingHTTPServer(("127.0.0.1", 11434), Service).serve_forever()
