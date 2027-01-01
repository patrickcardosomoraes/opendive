# A IA de mentira que fica atrás do Claude Code e do Codex de verdade: manda chamar see_screen uma vez e
# repete o que voltou. Prova a ligação dos dois com o OpenDive, sem conta e sem chave.
import http.server
import json


class Service(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def plain(self, answer):
        out = json.dumps(answer).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def do_GET(self):
        self.plain({"data": [], "models": []})

    def do_HEAD(self):
        self.plain({})

    def begin(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True

    def event(self, kind, **data):
        self.wfile.write(f"event: {kind}\ndata: {json.dumps({'type': kind, **data})}\n\n".encode())
        self.wfile.flush()

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
        if "/responses" in self.path:
            self.codex(body)
        elif "/messages" in self.path and "count_tokens" not in self.path:
            self.claude(body)
        else:
            self.plain({"input_tokens": 1})

    def codex(self, body):
        back = [i for i in body["input"] if i.get("type") == "function_call_output"]
        self.begin()
        self.event("response.created", response={"id": "r"})
        if back:
            text = "VOLTOU " + json.dumps(back[-1]["output"], ensure_ascii=False)
            item = {"type": "message", "role": "assistant", "id": "m", "content": [{"type": "output_text", "text": text}]}
        else:
            item = {"type": "function_call", "id": "f", "call_id": "c", "arguments": "{}", "name": "see_screen", "namespace": "mcp__opendive"}
        self.event("response.output_item.done", item=item)
        usage = {"input_tokens": 1, "input_tokens_details": None, "output_tokens": 1, "output_tokens_details": None, "total_tokens": 2}
        self.event("response.completed", response={"id": "r", "usage": usage})

    def claude(self, body):
        parts = [c for m in body["messages"] if isinstance(m["content"], list) for c in m["content"]]
        back = [c for c in parts if c.get("type") == "tool_result"]
        self.begin()
        message = {"id": "m", "type": "message", "role": "assistant", "model": body["model"], "content": [], "stop_reason": None, "stop_sequence": None}
        self.event("message_start", message={**message, "usage": {"input_tokens": 1, "output_tokens": 1}})
        if back or not body.get("tools"):
            text = "VOLTOU " + json.dumps(back[-1]["content"] if back else None, ensure_ascii=False)
            self.event("content_block_start", index=0, content_block={"type": "text", "text": ""})
            self.event("content_block_delta", index=0, delta={"type": "text_delta", "text": text})
            why = "end_turn"
        else:
            self.event("content_block_start", index=0, content_block={"type": "tool_use", "id": "t", "name": "mcp__opendive__see_screen", "input": {}})
            self.event("content_block_delta", index=0, delta={"type": "input_json_delta", "partial_json": "{}"})
            why = "tool_use"
        self.event("content_block_stop", index=0)
        self.event("message_delta", delta={"stop_reason": why, "stop_sequence": None}, usage={"output_tokens": 1})
        self.event("message_stop")


http.server.ThreadingHTTPServer(("127.0.0.1", 8898), Service).serve_forever()
