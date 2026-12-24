#!/usr/bin/env python3
"""Reproducible TetraMesh remote-workload + Ollama benchmark harness.

All numbers are measured. Nothing is fabricated or estimated.

Examples:
  # Host Ollama baseline only (warm, deterministic, median of N runs)
  python3 scripts/benchmark_suite.py --ollama-runs 5

  # Include real phone worker tests via a running TetraMesh launcher
  TETRAMESH_LAUNCHER_URL="http://127.0.0.1:41933/?token=..." \
    python3 scripts/benchmark_suite.py --remote --ollama-runs 5
"""
from __future__ import annotations

import argparse
import base64
import json
import os
import statistics
import struct
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request
from array import array
from pathlib import Path


def http_json(url: str, payload: dict | None = None, timeout: float = 120.0) -> dict:
    data = None
    headers = {}
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def launcher_base(url: str) -> tuple[str, str]:
    parsed = urllib.parse.urlparse(url.strip())
    token = urllib.parse.parse_qs(parsed.query).get("token", [""])[0]
    if not token:
        raise SystemExit("launcher URL must include ?token=...")
    return f"{parsed.scheme}://{parsed.netloc}", token


def launcher_get(base: str, token: str, path: str) -> dict:
    sep = "&" if "?" in path else "?"
    return http_json(f"{base}{path}{sep}token={urllib.parse.quote(token)}")


def launcher_post(base: str, token: str, path: str, payload: dict, timeout: float = 120.0) -> dict:
    sep = "&" if "?" in path else "?"
    return http_json(
        f"{base}{path}{sep}token={urllib.parse.quote(token)}",
        payload=payload,
        timeout=timeout,
    )


def matrix_input(n: int) -> bytes:
    a = array("d", (((i % 17) * 0.25) for i in range(n * n)))
    b = array("d", (((i % 13) * 0.5) for i in range(n * n)))
    if sys.byteorder != "little":
        a.byteswap()
        b.byteswap()
    return struct.pack("<III", n, n, n) + a.tobytes() + b.tobytes()


def data_uri(data: bytes) -> str:
    return "data:application/octet-stream;base64," + base64.b64encode(data).decode("ascii")


def run_remote_job(base: str, token: str, operation: str, mode: str, value: str, kind: str) -> dict:
    before = launcher_get(base, token, "/api/state")
    t0 = time.perf_counter()
    submitted = launcher_post(
        base,
        token,
        "/api/submit",
        {
            "operation": operation,
            "execution_mode": mode,
            "priority": 128,
            "input_source": {"kind": kind, "value": value},
            "custom_parameters": {},
        },
        timeout=120.0,
    )
    submit_wall_ms = (time.perf_counter() - t0) * 1000.0
    after = launcher_get(base, token, "/api/state")
    history = after.get("jobs", {}).get("history", [])
    row = history[0] if history else None
    result = {
        "operation": operation,
        "mode": mode,
        "job_id": submitted.get("job_id"),
        "submit_wall_ms": round(submit_wall_ms, 2),
        "history": row,
        "worker_exec_ms": None,
        "remote_wall_ms": None,
        "remote_overhead_ms": None,
        "local_baseline_ms": None,
        "speedup": None,
        "checksum_verified": None,
    }
    if row:
        result["worker_exec_ms"] = after["session"]["total_cpu_time_remote_ms"] - before["session"]["total_cpu_time_remote_ms"]
        result["local_baseline_ms"] = after["session"]["total_cpu_time_local_ms"] - before["session"]["total_cpu_time_local_ms"]
        result["remote_wall_ms"] = row.get("duration_ms")
        result["speedup"] = row.get("speedup")
        result["checksum_verified"] = row.get("checksum_verified")
        if result["remote_wall_ms"] is not None and result["worker_exec_ms"] is not None:
            result["remote_overhead_ms"] = round(
                float(result["remote_wall_ms"]) - float(result["worker_exec_ms"]), 2
            )
    return result


def ollama_proc_snapshot() -> tuple[int, float]:
    """Best-effort peak RSS (bytes) and CPU ticks across ollama processes."""
    rss_bytes = 0
    cpu_ticks = 0.0
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            cmdline = Path(f"/proc/{entry}/cmdline").read_bytes().replace(b"\x00", b" ").decode("utf-8", "ignore")
        except Exception:
            continue
        if "ollama" not in cmdline or "benchmark_suite.py" in cmdline:
            continue
        try:
            status = Path(f"/proc/{entry}/status").read_text()
            for line in status.splitlines():
                if line.startswith("VmRSS:"):
                    rss_bytes += int(line.split()[1]) * 1024
                    break
        except Exception:
            pass
        try:
            stat = Path(f"/proc/{entry}/stat").read_text().split()
            cpu_ticks += float(stat[13]) + float(stat[14])
        except Exception:
            pass
    return rss_bytes, cpu_ticks


def run_ollama(
    endpoint: str,
    model: str,
    runs: int,
    prompt: str,
    keep_alive: str,
    num_thread: int = 0,
    num_batch: int = 0,
) -> dict:
    tags = http_json(f"{endpoint}/api/tags", timeout=5.0)
    models = [m.get("name", "") for m in tags.get("models", [])]
    if model not in models:
        raise SystemExit(f"model {model!r} not found; available: {models}")
    options = {"temperature": 0, "seed": 42, "num_predict": 48}
    if num_thread > 0:
        options["num_thread"] = num_thread
    if num_batch > 0:
        options["num_batch"] = num_batch
    payload_base = {
        "model": model,
        "prompt": prompt,
        "stream": False,
        "keep_alive": keep_alive,
        "options": options,
    }
    # Warm the model once so we do not compare cold vs warm inference.
    warm = http_json(f"{endpoint}/api/generate", payload_base, timeout=180.0)
    print(f"ollama warmup: load_ms={warm.get('load_duration', 0)/1e6:.1f} total_ms={warm.get('total_duration', 0)/1e6:.1f}")

    clk_tck = os.sysconf("SC_CLK_TCK")
    samples = []
    for idx in range(runs):
        rss_peak = [0]
        cpu_start = [None]
        stop = threading.Event()

        def sampler() -> None:
            while not stop.is_set():
                rss, ticks = ollama_proc_snapshot()
                rss_peak[0] = max(rss_peak[0], rss)
                if cpu_start[0] is None:
                    cpu_start[0] = ticks
                stop.wait(0.05)

        thread = threading.Thread(target=sampler, daemon=True)
        thread.start()
        t0 = time.perf_counter()
        response = http_json(f"{endpoint}/api/generate", payload_base, timeout=180.0)
        wall_ms = (time.perf_counter() - t0) * 1000.0
        stop.set()
        thread.join(timeout=0.2)
        _, cpu_end = ollama_proc_snapshot()
        cpu_ticks = 0.0
        if cpu_start[0] is not None and cpu_end is not None:
            cpu_ticks = max(0.0, cpu_end - cpu_start[0])
        cpu_pct = (cpu_ticks / clk_tck) / max(wall_ms / 1000.0, 1e-9) * 100.0
        eval_count = response.get("eval_count", 0)
        eval_ms = response.get("eval_duration", 0) / 1e6
        samples.append({
            "run": idx + 1,
            "wall_ms": wall_ms,
            "total_ms": response.get("total_duration", 0) / 1e6,
            "load_ms": response.get("load_duration", 0) / 1e6,
            "prompt_eval_ms": response.get("prompt_eval_duration", 0) / 1e6,
            "eval_ms": eval_ms,
            "eval_tokens": eval_count,
            "tokens_per_s": eval_count / (eval_ms / 1000.0) if eval_ms > 0 else 0.0,
            "peak_rss_bytes": rss_peak[0],
            "cpu_pct": cpu_pct,
            "response": response.get("response", "").strip(),
        })
    def med(key: str) -> float:
        return statistics.median([s[key] for s in samples])
    return {
        "endpoint": endpoint,
        "model": model,
        "runs": runs,
        "prompt": prompt,
        "keep_alive": keep_alive,
        "samples": samples,
        "median": {
            "wall_ms": med("wall_ms"),
            "total_ms": med("total_ms"),
            "load_ms": med("load_ms"),
            "prompt_eval_ms": med("prompt_eval_ms"),
            "eval_ms": med("eval_ms"),
            "eval_tokens": med("eval_tokens"),
            "tokens_per_s": med("tokens_per_s"),
            "peak_rss_bytes": med("peak_rss_bytes"),
            "cpu_pct": med("cpu_pct"),
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--launcher-url", default=os.environ.get("TETRAMESH_LAUNCHER_URL", ""))
    parser.add_argument("--remote", action="store_true", help="run real remote phone worker tests")
    parser.add_argument("--ollama-endpoint", default="http://127.0.0.1:11434")
    parser.add_argument("--model", default="gemma2:2b")
    parser.add_argument("--ollama-runs", type=int, default=5)
    parser.add_argument("--prompt", default="List the numbers 1 through 20 separated by spaces.")
    parser.add_argument("--keep-alive", default="10m")
    parser.add_argument("--num-thread", type=int, default=0, help="optional Ollama num_thread (0 = Ollama default)")
    parser.add_argument("--num-batch", type=int, default=0, help="optional Ollama num_batch (0 = Ollama default)")
    parser.add_argument("--skip-ollama", action="store_true")
    parser.add_argument("--json-out", default="")
    args = parser.parse_args()

    report: dict = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "host": {
            "platform": sys.platform,
            "cpu_count": os.cpu_count(),
        },
    }

    if args.remote:
        if not args.launcher_url:
            raise SystemExit("--remote requires --launcher-url or TETRAMESH_LAUNCHER_URL")
        base, token = launcher_base(args.launcher_url)
        state = launcher_get(base, token, "/api/state")
        report["simple"] = state.get("simple")
        report["kernel"] = state.get("tetrakernel")
        phone = (state.get("simple") or {}).get("phone")
        print("simple phone:", json.dumps(phone))
        if not phone:
            print("no phone connected; skipping remote tests")
            report["remote"] = {"skipped": "no phone connected"}
        else:
            remote = {}
            n = 512
            remote["matrix_mul_512"] = run_remote_job(
                base, token, "matrix_mul", "RemoteOnly", data_uri(matrix_input(n)), "data_uri"
            )
            remote["sha256_1mb"] = run_remote_job(
                base, token, "sha256", "RemoteOnly",
                data_uri(bytes([0x5A]) * (1024 * 1024)), "data_uri",
            )
            remote["matrix_mul_512_auto"] = run_remote_job(
                base, token, "matrix_mul", "Auto", data_uri(matrix_input(64)), "data_uri"
            )
            report["remote"] = remote
            print(json.dumps(remote, indent=2))

    if not args.skip_ollama:
        ollama = run_ollama(
            args.ollama_endpoint,
            args.model,
            args.ollama_runs,
            args.prompt,
            args.keep_alive,
            args.num_thread,
            args.num_batch,
        )
        report["ollama"] = ollama
        print(json.dumps(ollama, indent=2))

    if args.json_out:
        Path(args.json_out).write_text(json.dumps(report, indent=2))
        print(f"wrote {args.json_out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
