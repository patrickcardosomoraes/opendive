"""Um agente de mentira: fala MCP com o opendive-mcp, como fazem o Claude Code e o Codex.

Uso: agente.py OPENDIVE_MCP NOME FERRAMENTA [JSON] [FERRAMENTA JSON ...]
Escreve uma linha por resposta: a ferramenta, o tempo em segundos e o que voltou.
"""
import json
import subprocess
import sys
import time


class Agent:
    def __init__(self, program, name):
        self.proc = subprocess.Popen([program], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.id = 0
        self.news = []
        about = {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": name, "version": "1"}}
        self.about = self.call("initialize", about)
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
        self.proc.stdin.write(json.dumps(message) + "\n")
        self.proc.stdin.flush()

    def call(self, method, params):
        self.id += 1
        self.send({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params})
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise SystemExit("o opendive-mcp fechou")
            answer = json.loads(line)
            if answer.get("id") == self.id:
                return answer.get("result") or answer
            if answer.get("method") == "notifications/progress":
                self.news.append(answer["params"].get("message"))

    def tool(self, name, arguments):
        params = {"name": name, "arguments": arguments, "_meta": {"progressToken": "p"}}
        result = self.call("tools/call", params)
        return json.loads(result["content"][0]["text"]) if "content" in result else result


if __name__ == "__main__":
    program, name, *rest = sys.argv[1:]
    agent = Agent(program, name)
    if rest == ["lista"]:
        print(json.dumps(sorted(t["name"] for t in agent.call("tools/list", {})["tools"])))
        raise SystemExit
    for tool, arguments in zip(rest[::2], rest[1::2]):
        start = time.time()
        answer = agent.tool(tool, json.loads(arguments))
        print(f"{tool} {time.time() - start:.1f}s {json.dumps(answer, ensure_ascii=False)}", flush=True)
    if agent.news:
        print("avisos", json.dumps(agent.news, ensure_ascii=False))
