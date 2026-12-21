#!/usr/bin/env python3
import urllib.request, json, time
URL = "http://127.0.0.1:9100/test"
def send(payload):
    data = json.dumps(payload).encode()
    req = urllib.request.Request(URL, data=data, headers={"Content-Type":"application/json"}, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=2) as r: return r.status, r.read().decode()
    except urllib.error.HTTPError as e: return e.code, e.read().decode()
    except Exception as e: return 599, str(e)

if __name__ == "__main__":
    print("Sending folded handle...")
    print(send({"handle":888849,"phase":"A","observed_noise":4141007}))
    time.sleep(0.3)
    print("Negative control (plaintext 84)...")
    print(send({"payload":"T(84)"}))
