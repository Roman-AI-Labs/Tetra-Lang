#!/usr/bin/env python3
"""stdlib-only Tetra capture bridge — executes real Tetra binary, records telemetry."""
import subprocess, json, time, sys, os
from pathlib import Path

def main():
    tetra_bin = Path(__file__).resolve().parents[2] / ".." / "target" / "release" / "tetra"
    tetra_bin = tetra_bin.resolve()
    if not tetra_bin.exists():
        print("ERROR: tetra binary not found", file=sys.stderr)
        sys.exit(2)

    start = time.time()
    proc = subprocess.run([str(tetra_bin)], capture_output=True, text=True)
    end = time.time()

    telemetry = {
        "binary": str(tetra_bin),
        "exit_code": proc.returncode,
        "duration_ms": int((end - start) * 1000),
        "stdout": proc.stdout,
        "stderr": proc.stderr,
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
    }
    out = Path(__file__).resolve().parents[1] / "artifacts" / "capture.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(telemetry, indent=2))
    print(json.dumps({"status": "ok", "telemetry": str(out)}))

if __name__ == "__main__":
    main()