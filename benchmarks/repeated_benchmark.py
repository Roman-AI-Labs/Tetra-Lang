#!/usr/bin/env python3
"""Repeated-run benchmark driver with median/statistics and metadata.

Runs benchmarks/benchmark.sh N times, parses each aggregate summary.json, and
writes a statistics JSON + Markdown report. This is additive to the existing
benchmark suite; it does not replace or alter workload sources.

Usage:
    python3 benchmarks/repeated_benchmark.py --repeats 3
    python3 benchmarks/repeated_benchmark.py --quick --repeats 2 --out-dir DIR
"""

from __future__ import annotations

import argparse
import datetime
import json
import math
import os
import platform
import shutil
import statistics

try:
    import resource
except ImportError:  # non-Unix
    resource = None
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SCRIPT = ROOT / "benchmarks" / "benchmark.sh"


def run_capture(cmd: list[str]) -> str:
    try:
        out = subprocess.run(
            cmd,
            cwd=str(ROOT),
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=15,
        )
        text = out.stdout.strip().splitlines()
        return text[0] if text else ""
    except Exception:
        return ""


def git_commit() -> str:
    try:
        out = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=str(ROOT),
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=10,
        )
        return out.stdout.strip() or "unknown"
    except Exception:
        return "unknown"


def memory_total() -> str:
    try:
        for line in Path("/proc/meminfo").read_text().splitlines():
            if line.startswith("MemTotal:"):
                return line.split(":", 1)[1].strip()
    except Exception:
        pass
    return "unknown"


def cpu_model() -> str:
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.lower().startswith(("model name", "hardware")):
                return line.split(":", 1)[1].strip()
    except Exception:
        pass
    return platform.processor() or "unknown"


def collect_metadata() -> dict:
    return {
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "platform": platform.platform(),
        "machine": platform.machine(),
        "cpu_model": cpu_model(),
        "cpu_count": os.cpu_count(),
        "memory_total": memory_total(),
        "git_commit": git_commit(),
        "rustc": run_capture(["rustc", "--version"]),
        "cargo": run_capture(["cargo", "--version"]),
        "gcc": run_capture(["gcc", "--version"]),
        "clang": run_capture(["clang", "--version"]),
        "build_flags": {
            "c": "-O2 -Wall -Wextra -std=c11 -D_POSIX_C_SOURCE=199309L (Makefile)",
            "rust_benchmarks": "cargo build --release (opt-level default 3)",
            "tetra_generated": "cargo build --release, opt-level=3, lto=fat, codegen-units=1",
            "tetra_backend": "Rust backend (default)",
        },
    }


def median(values: list[float]) -> float:
    return float(statistics.median(values))


def stdev(values: list[float]) -> float:
    if len(values) < 2:
        return 0.0
    return float(statistics.stdev(values))


def aggregate(runs: list[list[dict]]) -> list[dict]:
    buckets: dict[tuple[str, str, str], list[float]] = {}
    for records in runs:
        for rec in records:
            key = (
                str(rec.get("language", "")),
                str(rec.get("benchmark", "")),
                str(rec.get("variant", "")),
            )
            throughput = rec.get("throughput_ops_per_sec")
            if isinstance(throughput, (int, float)) and math.isfinite(float(throughput)):
                buckets.setdefault(key, []).append(float(throughput))

    out = []
    for (language, benchmark, variant), samples in sorted(buckets.items()):
        out.append(
            {
                "language": language,
                "benchmark": benchmark,
                "variant": variant,
                "runs": len(samples),
                "median_ops_per_sec": median(samples),
                "mean_ops_per_sec": float(statistics.mean(samples)),
                "stdev_ops_per_sec": stdev(samples),
                "min_ops_per_sec": min(samples),
                "max_ops_per_sec": max(samples),
                "samples": samples,
            }
        )
    return out


def fmt_num(value: float) -> str:
    if value >= 1_000_000_000:
        return f"{value / 1_000_000_000:.2f} G/s"
    if value >= 1_000_000:
        return f"{value / 1_000_000:.2f} M/s"
    if value >= 1_000:
        return f"{value / 1_000:.2f} K/s"
    return f"{value:.0f} /s"


def write_markdown(path: Path, meta: dict, records: list[dict], repeats: int, regressions: list[dict] | None = None) -> None:
    lines = []
    lines.append("# Tetra Repeated Benchmark Report")
    lines.append("")
    lines.append(f"- Repeats: {repeats}")
    lines.append(f"- Timestamp (UTC): {meta['timestamp_utc']}")
    lines.append(f"- Platform: {meta['platform']} ({meta['machine']})")
    lines.append(f"- CPU: {meta['cpu_model']} ({meta['cpu_count']} logical CPUs)")
    lines.append(f"- Memory: {meta['memory_total']}")
    if meta.get("peak_child_rss_kb_per_run"):
        lines.append(f"- Peak child RSS per run (KiB): {meta['peak_child_rss_kb_per_run']}")
    lines.append(f"- Commit: `{meta['git_commit']}`")
    lines.append(f"- Compilers: {meta['rustc']}; {meta['cargo']}; {meta['gcc']}; {meta['clang']}")
    lines.append("")
    lines.append("## Build flags / backend")
    lines.append("")
    for k, v in meta["build_flags"].items():
        lines.append(f"- `{k}`: {v}")
    lines.append("")
    lines.append(
        "> These are repeated-run measurements of the existing benchmark suite. "
        "No performance improvement is claimed without before/after comparisons."
    )
    lines.append("")

    by_key: dict[tuple[str, str], dict[str, dict]] = {}
    for rec in records:
        by_key.setdefault((rec["benchmark"], rec["variant"]), {})[rec["language"]] = rec

    comparable = []
    tetra_only = []
    for (benchmark, variant), langs in sorted(by_key.items()):
        row = {
            "benchmark": benchmark,
            "variant": variant,
            "C": langs.get("C"),
            "Rust": langs.get("Rust"),
            "Tetra": langs.get("Tetra"),
        }
        if row["C"] or row["Rust"]:
            comparable.append(row)
        else:
            tetra_only.append(row)

    def render_table(rows: list[dict]) -> None:
        lines.append("| Workload | C median | Rust median | Tetra median | Tetra stdev |")
        lines.append("|---|---:|---:|---:|---:|")
        for row in rows:
            def cell(lang: str) -> str:
                rec = row[lang]
                if not rec:
                    return "N/A"
                return fmt_num(rec["median_ops_per_sec"])

            t = row["Tetra"]
            lines.append(
                "| {}/{} | {} | {} | {} | {} |".format(
                    row["benchmark"],
                    row["variant"],
                    cell("C"),
                    cell("Rust"),
                    cell("Tetra"),
                    fmt_num(t["stdev_ops_per_sec"]) if t else "N/A",
                )
            )
        lines.append("")

    if regressions:
        lines.append("## Regression warnings")
        lines.append("")
        lines.append("| Workload | Language | Baseline | Current | Threshold |")
        lines.append("|---|---|---:|---:|---:|")
        for reg in regressions:
            lines.append(
                "| {}/{} | {} | {} | {} | {:.0%} |".format(
                    reg["benchmark"],
                    reg["variant"],
                    reg["language"],
                    fmt_num(reg["baseline_median"]),
                    fmt_num(reg["current_median"]),
                    reg["threshold"],
                )
            )
        lines.append("")

    lines.append("## Comparable C / Rust / Tetra workloads")
    lines.append("")
    render_table(comparable)
    lines.append("## Tetra-only workloads")
    lines.append("")
    render_table(tetra_only)

    path.write_text("\n".join(lines) + "\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--out-dir", default=str(ROOT / "benchmarks" / "results_live" / "repeated"))
    parser.add_argument("--benchmark-script", default=str(DEFAULT_SCRIPT))
    parser.add_argument("--no-color", action="store_true", default=True)
    parser.add_argument(
        "--baseline",
        nargs="?",
        const="",
        default=None,
        help="previous stats.json to compare against; omit path to use <out-dir>/stats.json",
    )
    parser.add_argument("--threshold", type=float, default=0.15, help="allowed median regression fraction")
    parser.add_argument("--fail-on-regression", action="store_true")
    args = parser.parse_args()

    if args.repeats < 1:
        print("error: --repeats must be >= 1", file=sys.stderr)
        return 2
    script = Path(args.benchmark_script)
    if not script.is_file():
        print(f"error: benchmark script not found: {script}", file=sys.stderr)
        return 2

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    baseline_data = None
    if args.baseline is not None:
        if args.baseline == "":
            baseline_path = out_dir / "stats.json"
            if not baseline_path.is_file():
                print(
                    f"error: no baseline found at {baseline_path}; run once without --baseline first",
                    file=sys.stderr,
                )
                return 2
        else:
            baseline_path = Path(args.baseline)
        if not baseline_path.is_file():
            print(f"error: baseline not found: {baseline_path}", file=sys.stderr)
            return 2
        baseline_data = json.loads(baseline_path.read_text())

    runs: list[list[dict]] = []
    run_rss_kb: list[int] = []
    for i in range(1, args.repeats + 1):
        cmd = ["bash", str(script)]
        if args.quick:
            cmd.append("--quick")
        if args.no_color:
            cmd.append("--no-color")
        cmd.extend(["--out-dir", str(out_dir)])
        print(f"[{i}/{args.repeats}] running: {' '.join(cmd)}", flush=True)
        before_rss = (
            resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
            if resource is not None
            else 0
        )
        result = subprocess.run(cmd)
        after_rss = (
            resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
            if resource is not None
            else 0
        )
        run_rss_kb.append(int(max(before_rss, after_rss)))
        if result.returncode != 0:
            print(f"error: benchmark run {i} failed with exit {result.returncode}", file=sys.stderr)
            return result.returncode
        summary_path = out_dir / "summary.json"
        if not summary_path.is_file():
            print(f"error: missing {summary_path}", file=sys.stderr)
            return 1
        records = json.loads(summary_path.read_text())
        if not isinstance(records, list):
            print("error: summary.json is not a JSON array", file=sys.stderr)
            return 1
        (out_dir / f"summary_run_{i}.json").write_text(json.dumps(records, indent=2))
        runs.append(records)

    meta = collect_metadata()
    meta["peak_child_rss_kb_per_run"] = run_rss_kb
    records = aggregate(runs)

    regressions = []
    if baseline_data is not None:
        base_map = {
            (r["language"], r["benchmark"], r["variant"]): r["median_ops_per_sec"]
            for r in baseline_data.get("records", [])
        }
        for r in records:
            key = (r["language"], r["benchmark"], r["variant"])
            if key in base_map and base_map[key] > 0:
                limit = base_map[key] * (1.0 - args.threshold)
                if r["median_ops_per_sec"] < limit:
                    regressions.append(
                        {
                            "language": r["language"],
                            "benchmark": r["benchmark"],
                            "variant": r["variant"],
                            "baseline_median": base_map[key],
                            "current_median": r["median_ops_per_sec"],
                            "threshold": args.threshold,
                        }
                    )

    report = {
        "metadata": meta,
        "repeats": args.repeats,
        "quick": args.quick,
        "records": records,
        "regressions": regressions,
    }
    stats_json = out_dir / "stats.json"
    stats_md = out_dir / "stats.md"
    stats_json.write_text(json.dumps(report, indent=2) + "\n")
    write_markdown(stats_md, meta, records, args.repeats, regressions)
    print(f"Wrote {stats_json}")
    print(f"Wrote {stats_md}")
    if regressions:
        print(f"Regression warnings: {len(regressions)} workload(s) below baseline threshold", file=sys.stderr)
        for reg in regressions:
            print(
                "  {}/{} [{}]: {:.0f} -> {:.0f} (threshold {:.0%})".format(
                    reg["benchmark"],
                    reg["variant"],
                    reg["language"],
                    reg["baseline_median"],
                    reg["current_median"],
                    reg["threshold"],
                ),
                file=sys.stderr,
            )
        if args.fail_on_regression:
            return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
