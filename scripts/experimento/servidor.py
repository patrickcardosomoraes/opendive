import sys, urllib.parse, http.server
PAGE = """<!doctype html><meta charset=utf-8><title>Pagina de teste</title><body style="font:18px sans-serif;background:#0a7;height:3000px">
<form id=f onsubmit="event.preventDefault();L('submit','f')"><input id=campo aria-label="Campo" size=30></form>
<textarea id=area aria-label="Area" rows=3 cols=40>inicio </textarea>
<div id=rico contenteditable role=textbox aria-label="Rico" style="background:#fff;width:300px">rico </div>
<p><button id=botao onclick="L('click-handler','botao')">Botao</button>
<a id=elo href="#depois">Elo</a>
<span id=solto style="background:#fc0;padding:6px" onclick="L('click-handler','solto')">Solto</span>
<span id=baixo style="background:#0cf;padding:6px" onmousedown="L('down-handler','baixo')">Baixo</span>
<input type=checkbox id=caixa aria-label="Caixa"></p>
<div id=lista style="height:80px;width:300px;overflow:auto;background:#fff"><div style="height:900px">lista longa</div></div>
<p style="margin-top:1600px"><button id=longe onclick="L('click-handler','longe')">Longe</button>
<script>
const A=new URLSearchParams(location.search).get('a');
function L(k,i){navigator.sendBeacon('/log?'+new URLSearchParams({a:A,k,i}))}
for(const k of ['mousedown','click','dblclick','keydown','input','change','focusin','scroll'])
 document.addEventListener(k,e=>L(k,(e.target.id||e.target.nodeName)+' ok='+e.isTrusted+' '+(e.key||'')+' '+(k=='input'||k=='change'?(e.target.value??e.target.textContent):'')+(k=='scroll'?scrollY+'/'+lista.scrollTop:'')),true);
addEventListener('focus',()=>L('janela','focus '+document.hasFocus()));addEventListener('blur',()=>L('janela','blur'));
document.addEventListener('visibilitychange',()=>L('visivel',document.visibilityState));
L('abriu',document.visibilityState+' foco='+document.hasFocus());
</script>"""
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def do_GET(self):
        self.send_response(200); self.send_header('content-type','text/html; charset=utf-8'); self.end_headers(); self.wfile.write(PAGE.encode())
    def do_POST(self):
        q=dict(urllib.parse.parse_qsl(self.path.split('?',1)[1]))
        open(sys.argv[1],'a').write(f"{q.get('a')} {q.get('k')} {q.get('i','')}\n"); self.send_response(204); self.end_headers()
http.server.ThreadingHTTPServer(('127.0.0.1',8899),H).serve_forever()
