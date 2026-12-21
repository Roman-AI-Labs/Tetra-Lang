#!/usr/bin/env python3
import http.server, socketserver, urllib.request, urllib.error, time, re
UPSTREAM = ("127.0.0.1", 9200)
LISTEN = ("127.0.0.1", 9100)
LOG = "wire_audit.log"

def log(msg):
    with open(LOG, "a") as f: f.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} {msg}\n")

class Proxy(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(length).decode("utf-8", errors="replace")
        contains = bool(re.search(r'("84"|"T\(84\)")', body))
        log(f"PROXY len={len(body)} contains_plaintext_84={contains}")
        if contains:
            self.send_response(403); self.end_headers(); self.wfile.write(b"BLOCKED")
            log("BLOCKED plaintext payload"); return
        try:
            req = urllib.request.Request(f"http://{UPSTREAM[0]}:{UPSTREAM[1]}{self.path}",
                data=body.encode(), headers={"Content-Type":"application/json"}, method="POST")
            with urllib.request.urlopen(req, timeout=3) as resp:
                data = resp.read()
                self.send_response(resp.status)
                for k,v in resp.getheaders():
                    if k.lower() != "transfer-encoding": self.send_header(k, v)
                self.end_headers(); self.wfile.write(data)
        except Exception as e:
            self.send_response(502); self.end_headers(); self.wfile.write(str(e).encode())
    def log_message(self, fmt, *args): pass

if __name__ == "__main__":
    with socketserver.TCPServer(LISTEN, Proxy) as httpd: httpd.serve_forever()
