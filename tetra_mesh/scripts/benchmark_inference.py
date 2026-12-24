#!/usr/bin/env python3
"""Sequential Ollama gemma2:2b A/B + CPU thread-tuning benchmark.

All results are measured. Runs are strictly sequential (no overlapping requests).
Test A = direct Ollama API baseline (TetraMesh/TetraKernel not in request path).
Test B = same request through TetraMesh launcher /api/ollama/generate with
TetraKernel enabled in the launcher (currently only an HTTP adapter + warmup;
no inference kernel hooks).
"""
from __future__ import annotations

import argparse
import glob
import json
import os
import statistics
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from benchmark_suite import http_json, launcher_base, launcher_get, launcher_post, ollama_proc_snapshot


def read_first_float(path: str) -> float | None:
    try:
        return float(Path(path).read_text().strip().split()[0])
    except Exception:
        return None


def cpu_temp_c() -> float | None:
    vals = []
    for pattern in (
        "/sys/class/thermal/thermal_zone*/temp",
        "/sys/class/hwmon/hwmon*/temp*_input",
    ):
        for path in glob.glob(pattern):
            try:
                raw = float(Path(path).read_text().strip())
            except Exception:
                continue
            c = raw / 1000.0 if raw > 1000 else raw
            if 20.0 <= c <= 110.0:
                vals.append(c)
    return max(vals) if vals else None


def host_load() -> float | None:
    try:
        return float(Path("/proc/loadavg").read_text().split()[0])
    except Exception:
        return None


def environment_info(endpoint: str, model: str) -> dict:
    def run(cmd: list[str]) -> str:
        try:
            return subprocess.check_output(cmd, text=True, stderr=subprocess.STDOUT, timeout=10).strip()
        except Exception as e:
            return f"unavailable: {e}"

    cpu_model = None
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.lower().startswith("model name"):
                cpu_model = line.split(":", 1)[1].strip()
                break
    except Exception:
        pass
    mem = {}
    try:
        for line in Path("/proc/meminfo").read_text().splitlines():
            if ":" in line:
                k, v = line.split(":", 1)
                mem[k] = v.strip()
    except Exception:
        pass
    governor = None
    for p in ("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",):
        try:
            governor = Path(p).read_text().strip()
        except Exception:
            pass
    show = {}
    try:
        show = http_json(f"{endpoint}/api/show", {"name": model}, timeout=10.0)
    except Exception:
        pass
    ps = {}
    try:
        ps = http_json(f"{endpoint}/api/ps", timeout=5.0)
    except Exception:
        pass
    return {
        "ollama_version": run(["ollama", "--version"]),
        "model": model,
        "model_details": show.get("details"),
        "model_parameters": show.get("parameters"),
        "model_context_length": show.get("model_info", {}).get("gemma2.context_length") if isinstance(show.get("model_info"), dict) else None,
        "ollama_ps": ps,
        "cpu_model": cpu_model,
        "logical_cpus": os.cpu_count(),
        "mem_total": mem.get("MemTotal"),
        "mem_available": mem.get("MemAvailable"),
        "cpu_governor": governor,
        "loadavg": host_load(),
        "cpu_temp_c": cpu_temp_c(),
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }


def timed_request(url: str, payload: dict, timeout: float = 300.0) -> dict:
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
    load_before = host_load()
    temp_before = cpu_temp_c()
    t0 = time.perf_counter()
    response = http_json(url, payload, timeout=timeout)
    wall_ms = (time.perf_counter() - t0) * 1000.0
    stop.set()
    thread.join(timeout=0.2)
    _, cpu_end = ollama_proc_snapshot()
    cpu_ticks = 0.0
    if cpu_start[0] is not None and cpu_end is not None:
        cpu_ticks = max(0.0, cpu_end - cpu_start[0])
    clk_tck = os.sysconf("SC_CLK_TCK")
    cpu_pct = (cpu_ticks / clk_tck) / max(wall_ms / 1000.0, 1e-9) * 100.0
    eval_tokens = int(response.get("eval_count", 0) or 0)
    eval_ms = float(response.get("eval_duration", 0) or 0) / 1e6
    tokens_per_s = eval_tokens / (eval_ms / 1000.0) if eval_ms > 0 else 0.0
    return {
        "wall_ms": wall_ms,
        "total_ms": float(response.get("total_duration", 0) or 0) / 1e6,
        "load_ms": float(response.get("load_duration", 0) or 0) / 1e6,
        "prompt_eval_ms": float(response.get("prompt_eval_duration", 0) or 0) / 1e6,
        "prompt_eval_tokens": int(response.get("prompt_eval_count", 0) or 0),
        "eval_ms": eval_ms,
        "eval_tokens": eval_tokens,
        "tokens_per_s": tokens_per_s,
        "ttft_ms": None,  # non-streaming /api/generate does not expose TTFT
        "peak_rss_bytes": rss_peak[0],
        "cpu_pct": cpu_pct,
        "temperature_before_c": temp_before,
        "temperature_after_c": cpu_temp_c(),
        "host_load_before": load_before,
        "host_load_after": host_load(),
        "response_len": len(str(response.get("response", ""))),
        "done": response.get("done"),
    }


def median_metrics(runs: list[dict]) -> dict:
    keys = [
        "wall_ms", "total_ms", "load_ms", "prompt_eval_ms", "eval_ms",
        "eval_tokens", "tokens_per_s", "peak_rss_bytes", "cpu_pct",
    ]
    out = {}
    for k in keys:
        vals = [float(r[k]) for r in runs if r.get(k) is not None]
        out[k] = statistics.median(vals) if vals else None
    return out


def variability(runs: list[dict]) -> dict:
    vals = [r["tokens_per_s"] for r in runs]
    return {
        "min": min(vals),
        "max": max(vals),
        "range": max(vals) - min(vals),
        "stdev": statistics.stdev(vals) if len(vals) > 1 else 0.0,
    }


def warm_model(endpoint: str, model: str, prompt: str, keep_alive: str, options: dict) -> list[dict]:
    payload = {
        "model": model,
        "prompt": prompt,
        "stream": False,
        "keep_alive": keep_alive,
        "options": options,
    }
    warmups = []
    for _ in range(3):
        m = timed_request(f"{endpoint}/api/generate", payload)
        warmups.append(m)
        print(f"warmup: load_ms={m['load_ms']:.2f} total_ms={m['total_ms']:.1f} tok/s={m['tokens_per_s']:.2f}")
        if m["load_ms"] < 50.0:
            break
    return warmups


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--launcher-url", default=os.environ.get("TETRAMESH_LAUNCHER_URL", ""))
    parser.add_argument("--endpoint", default="http://127.0.0.1:11434")
    parser.add_argument("--model", default="gemma2:2b")
    parser.add_argument("--prompt", default="List the numbers 1 through 20 separated by spaces.")
    parser.add_argument("--num-predict", type=int, default=48)
    parser.add_argument("--keep-alive", default="10m")
    parser.add_argument("--ab-runs", type=int, default=5, help="number of A and B runs (5 each = 10)")
    parser.add_argument("--threads", default="1,2,4,6,8")
    parser.add_argument("--thread-runs", type=int, default=3)
    parser.add_argument("--batch-sweep", default="", help="optional comma-separated num_batch values")
    parser.add_argument("--skip-ab", action="store_true")
    parser.add_argument("--skip-threads", action="store_true")
    parser.add_argument("--json-out", default="")
    args = parser.parse_args()

    report: dict = {"environment": environment_info(args.endpoint, args.model)}
    print("ENVIRONMENT:")
    print(json.dumps(report["environment"], indent=2))

    base_options = {
        "temperature": 0,
        "seed": 42,
        "num_predict": args.num_predict,
    }
    warmups = warm_model(args.endpoint, args.model, args.prompt, args.keep_alive, base_options)
    report["warmup"] = warmups

    if not args.skip_ab:
        if not args.launcher_url:
            raise SystemExit("A/B requires --launcher-url or TETRAMESH_LAUNCHER_URL")
        base, token = launcher_base(args.launcher_url)
        state = launcher_get(base, token, "/api/state")
        report["tetrakernel_status"] = state.get("tetrakernel")
        print("TetraKernel status for Test B:", json.dumps(report["tetrakernel_status"]))
        direct_payload = {
            "model": args.model,
            "prompt": args.prompt,
            "stream": False,
            "keep_alive": args.keep_alive,
            "options": base_options,
        }
        launcher_payload = {
            "model": args.model,
            "prompt": args.prompt,
            "keep_alive": args.keep_alive,
            "options": base_options,
        }
        # Alternating sequential order: A->B, B->A, A->B, B->A, A->B
        order = []
        for i in range(args.ab_runs):
            order.extend(["A", "B"] if i % 2 == 0 else ["B", "A"])
        a_runs, b_runs, all_runs = [], [], []
        for idx, label in enumerate(order, 1):
            if label == "A":
                m = timed_request(f"{args.endpoint}/api/generate", direct_payload)
            else:
                m = timed_request(
                    f"{base}/api/ollama/generate?token={urllib.parse.quote(token)}",
                    launcher_payload,
                )
            m["run"] = idx
            m["test"] = label
            all_runs.append(m)
            (a_runs if label == "A" else b_runs).append(m)
            print(
                f"AB {idx:02d} {label}: wall={m['wall_ms']:.1f}ms total={m['total_ms']:.1f}ms "
                f"eval={m['eval_tokens']}tok eval_ms={m['eval_ms']:.1f} tok/s={m['tokens_per_s']:.3f} "
                f"load_ms={m['load_ms']:.2f} cpu={m['cpu_pct']:.1f}% rss={m['peak_rss_bytes']} "
                f"temp={m['temperature_after_c']}C loadavg={m['host_load_after']}"
            )
        a_med = median_metrics(a_runs)
        b_med = median_metrics(b_runs)
        a_var = variability(a_runs)
        b_var = variability(b_runs)
        speedup = b_med["tokens_per_s"] / a_med["tokens_per_s"] if a_med["tokens_per_s"] else None
        paired_diffs = []
        # pair by pair index preserving order
        for i in range(args.ab_runs):
            a = a_runs[i]["tokens_per_s"]
            b = b_runs[i]["tokens_per_s"]
            paired_diffs.append(b - a)
        report["ab"] = {
            "order": order,
            "a_label": "direct Ollama API baseline (TetraMesh/TetraKernel not in path)",
            "b_label": "TetraMesh launcher /api/ollama/generate with TetraKernel enabled",
            "runs": all_runs,
            "a_runs": a_runs,
            "b_runs": b_runs,
            "a_median": a_med,
            "b_median": b_med,
            "a_variability": a_var,
            "b_variability": b_var,
            "speedup_b_over_a": speedup,
            "paired_tok_s_diffs_b_minus_a": paired_diffs,
            "paired_median_diff": statistics.median(paired_diffs),
        }
        print("A/B MEDIANS:")
        print(json.dumps({
            "a_median": a_med,
            "b_median": b_med,
            "a_variability": a_var,
            "b_variability": b_var,
            "speedup_b_over_a": speedup,
            "paired_tok_s_diffs_b_minus_a": paired_diffs,
            "paired_median_diff": statistics.median(paired_diffs),
        }, indent=2))

    if not args.skip_threads:
        threads = [int(x) for x in args.threads.split(",") if x.strip()]
        thread_results = {}
        for t in threads:
            opts = dict(base_options)
            opts["num_thread"] = t
            print(f"--- thread sweep num_thread={t} (warmup + {args.thread_runs} measured) ---")
            warm_model(args.endpoint, args.model, args.prompt, args.keep_alive, opts)
            runs = []
            payload = {
                "model": args.model,
                "prompt": args.prompt,
                "stream": False,
                "keep_alive": args.keep_alive,
                "options": opts,
            }
            for i in range(args.thread_runs):
                m = timed_request(f"{args.endpoint}/api/generate", payload)
                runs.append(m)
                print(
                    f"threads={t} run={i+1}: tok/s={m['tokens_per_s']:.3f} wall={m['wall_ms']:.1f}ms "
                    f"load_ms={m['load_ms']:.2f} eval_ms={m['eval_ms']:.1f} cpu={m['cpu_pct']:.1f}% "
                    f"temp={m['temperature_after_c']}C loadavg={m['host_load_after']}"
                )
            thread_results[str(t)] = {
                "runs": runs,
                "median": median_metrics(runs),
                "variability": variability(runs),
            }
        fastest = max(
            thread_results,
            key=lambda k: thread_results[k]["median"]["tokens_per_s"] or 0.0,
        )
        report["thread_sweep"] = {
            "results": thread_results,
            "fastest_num_thread": int(fastest),
            "fastest_median_tok_s": thread_results[fastest]["median"]["tokens_per_s"],
        }
        print("THREAD SWEEP MEDIANS:")
        print(json.dumps({
            k: v["median"] for k, v in thread_results.items()
        }, indent=2))
        print(f"fastest num_thread={fastest} tok/s={thread_results[fastest]['median']['tokens_per_s']:.3f}")

        if args.batch_sweep.strip():
            batches = [int(x) for x in args.batch_sweep.split(",") if x.strip()]
            batch_results = {}
            for b in batches:
                opts = dict(base_options)
                opts["num_thread"] = int(fastest)
                opts["num_batch"] = b
                print(f"--- batch sweep num_batch={b} (threads={fastest}) ---")
                warm_model(args.endpoint, args.model, args.prompt, args.keep_alive, opts)
                runs = []
                payload = {
                    "model": args.model,
                    "prompt": args.prompt,
                    "stream": False,
                    "keep_alive": args.keep_alive,
                    "options": opts,
                }
                for i in range(args.thread_runs):
                    m = timed_request(f"{args.endpoint}/api/generate", payload)
                    runs.append(m)
                    print(f"batch={b} run={i+1}: tok/s={m['tokens_per_s']:.3f} wall={m['wall_ms']:.1f}ms load_ms={m['load_ms']:.2f}")
                batch_results[str(b)] = {
                    "runs": runs,
                    "median": median_metrics(runs),
                    "variability": variability(runs),
                }
            report["batch_sweep"] = {
                "num_thread": int(fastest),
                "results": batch_results,
            }
            print("BATCH SWEEP MEDIANS:")
            print(json.dumps({k: v["median"] for k, v in batch_results.items()}, indent=2))

    if args.json_out:
        Path(args.json_out).write_text(json.dumps(report, indent=2))
        print(f"wrote {args.json_out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
