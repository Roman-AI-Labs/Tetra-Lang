#!/usr/bin/env python3
from http.server import HTTPServer, BaseHTTPRequestHandler
import json, time
LOG = "wire_audit.log"
def log(msg):
    with open(LOG, "a") as f: f.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} {msg}\n")

class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length",0))).decode()
        data = json.loads(body) if body else {}
        if data.get("phase") != "B":
            log("phase_read result=0"); self._reply({"result":0}); return
        if data.get("handle") == 888849:
            log("wrong-phase unfold result=garbage"); self._reply({"result":"garbage"}); return
        if data.get("key") == 419:
            log("matching-phase keyed verification recovered=84"); self._reply({"result":84}); return
        self._reply({"result":0})
    def _reply(self, obj):
        self.send_response(200); self.end_headers(); self.wfile.write(json.dumps(obj).encode())
    def log_message(self, fmt, *args): pass

if __name__ == "__main__":
    print("Phase B observer on 9200"); HTTPServer(("127.0.0.1",9200), Handler).serve_forever()
