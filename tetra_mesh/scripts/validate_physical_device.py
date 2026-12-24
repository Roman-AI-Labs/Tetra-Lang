#!/usr/bin/env python3
"""Physical Android worker validation for TetraMesh.

Verifies the connected device is the intended target before running checks,
compares coordinator telemetry against Android diagnostics, and executes the
measured local/remote/combined distributed benchmark through the local
launcher API. All results are measured; nothing is fabricated.

Example:
  python3 scripts/validate_physical_device.py \
    --serial R3CT30DW0YE --model SM-S901W \
    --launcher-url "http://127.0.0.1:38421/?token=..." \
    --runs 3 --matrix-size 512 \
    --json-out /tmp/opencode/physical_validation.json
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import statistics
import subprocess
import sys
import time
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

PKG = "com.romainlabs.tetramesh"
DEFAULT_APK = Path(__file__).resolve().parent.parent / "android/app/build/outputs/apk/debug/TetraMesh-debug.apk"


def adb(serial: str, *args: str, timeout: float = 30.0) -> tuple[int, str, str]:
    proc = subprocess.run(
        ["adb", "-s", serial, *args],
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    return proc.returncode, proc.stdout, proc.stderr


def adb_shell(serial: str, command: str, timeout: float = 30.0) -> tuple[int, str, str]:
    return adb(serial, "shell", command, timeout=timeout)


def http_json(url: str, payload: dict | None = None, timeout: float = 300.0) -> dict:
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


def launcher_get(base: str, token: str, path: str, timeout: float = 30.0) -> dict:
    sep = "&" if "?" in path else "?"
    return http_json(
        f"{base}{path}{sep}token={urllib.parse.quote(token)}", timeout=timeout
    )


def launcher_post(
    base: str, token: str, path: str, payload: dict, timeout: float = 300.0
) -> dict:
    sep = "&" if "?" in path else "?"
    return http_json(
        f"{base}{path}{sep}token={urllib.parse.quote(token)}",
        payload=payload,
        timeout=timeout,
    )


def parse_proc_stat(text: str) -> dict:
    out = {"cpu": None, "cores": []}
    for line in text.splitlines():
        parts = line.split()
        if not parts:
            continue
        label = parts[0]
        if label == "cpu" or re.fullmatch(r"cpu\d+", label):
            try:
                nums = [int(v) for v in parts[1:9]]
            except ValueError:
                continue
            if len(nums) < 4:
                continue
            total = sum(nums)
            idle = nums[3] + (nums[4] if len(nums) > 4 else 0)
            entry = (total, idle)
            if label == "cpu":
                out["cpu"] = entry
            else:
                out["cores"].append(entry)
    return out


def proc_stat_usage(prev: dict, curr: dict) -> dict:
    def pct(a, b):
        if a is None or b is None:
            return None
        total_delta = b[0] - a[0]
        if total_delta <= 0:
            return None
        idle_delta = max(0, min(total_delta, b[1] - a[1]))
        return round((total_delta - idle_delta) / total_delta * 100.0, 2)

    cores = []
    if len(prev.get("cores", [])) == len(curr.get("cores", [])):
        cores = [pct(a, b) for a, b in zip(prev["cores"], curr["cores"])]
    return {"aggregate_pct": pct(prev.get("cpu"), curr.get("cpu")), "per_core_pct": cores}


def parse_meminfo(text: str) -> dict:
    out = {}
    for line in text.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[0] in ("MemTotal:", "MemAvailable:"):
            out[parts[0].rstrip(":")] = int(parts[1]) * 1024
    return out


def parse_battery(text: str) -> dict:
    out = {}
    for line in text.splitlines():
        if ":" not in line:
            continue
        key, value = line.split(":", 1)
        key = key.strip().lower()
        value = value.strip()
        if key in ("level", "temperature", "status", "health"):
            out[key] = value
    return out


def parse_thermal_zone(serial: str) -> dict:
    rc, out, _ = adb_shell(serial, "cat /sys/class/thermal/thermal_zone0/temp")
    if rc == 0 and out.strip():
        try:
            raw = float(out.strip())
            return {"raw": raw, "celsius": raw / 1000.0 if abs(raw) >= 1000 else raw / 10.0 if abs(raw) >= 100 else raw}
        except ValueError:
            pass
    return {}


def check_device(serial: str, expected_model: str, report: dict) -> None:
    rc, out, err = adb(serial, "devices", "-l")
    if rc != 0:
        raise SystemExit(f"adb devices failed: {err}")
    lines = [l.strip() for l in out.splitlines() if l.strip()]
    device_line = next((l for l in lines if l.startswith(serial + " ")), None)
    if device_line is None:
        raise SystemExit(f"device {serial} not found in:\n{out}")
    if " device " not in f" {device_line} " and not re.search(r"\bdevice\b", device_line):
        raise SystemExit(f"device {serial} is not authorized/ready: {device_line}")

    def prop(name: str) -> str:
        rc, out, _ = adb_shell(serial, f"getprop {name}")
        return out.strip() if rc == 0 else ""

    model = prop("ro.product.model")
    if expected_model and model != expected_model:
        raise SystemExit(
            f"connected device model {model!r} != expected {expected_model!r}; refusing to continue"
        )
    report["device"] = {
        "serial": serial,
        "adb_line": device_line,
        "manufacturer": prop("ro.product.manufacturer"),
        "model": model,
        "device": prop("ro.product.device"),
        "android_release": prop("ro.build.version.release"),
        "sdk": prop("ro.build.version.sdk"),
        "abi": prop("ro.product.cpu.abi"),
        "serialno": prop("ro.serialno"),
    }


def check_package(serial: str, local_apk: Path, report: dict) -> None:
    rc, out, _ = adb_shell(serial, f"dumpsys package {PKG}")
    if rc != 0 or PKG not in out:
        raise SystemExit(f"{PKG} is not installed on {serial}")
    version_name = re.search(r"versionName=(\S+)", out)
    version_code = re.search(r"versionCode=(\d+)", out)
    last_update = re.search(r"lastUpdateTime=([^\n]+)", out)
    primary_abi = re.search(r"primaryCpuAbi=(\S+)", out)
    rc, path_out, _ = adb_shell(serial, f"pm path {PKG}")
    apk_path = path_out.strip().replace("package:", "")
    rc, hash_out, _ = adb_shell(serial, f"sha256sum '{apk_path}'")
    installed_hash = hash_out.strip().split()[0] if hash_out.strip() else None
    local_hash = hashlib.sha256(local_apk.read_bytes()).hexdigest() if local_apk.exists() else None
    apk_has_arm64_lib = False
    if local_apk.exists():
        with zipfile.ZipFile(local_apk) as zf:
            apk_has_arm64_lib = "lib/arm64-v8a/libtetramesh.so" in zf.namelist()
    rc, pid_out, _ = adb_shell(serial, f"pidof {PKG}")
    pid = pid_out.strip() or None
    rc, svc_out, _ = adb_shell(serial, f"dumpsys activity services {PKG}")
    service_running = "TetraMeshWorkerService" in svc_out and "isForeground=true" in svc_out
    rc, ss_out, _ = adb_shell(serial, "ss -ltn 2>/dev/null | grep -E '15555|15556' || true")
    listener_15555 = ":15555" in ss_out
    report["package"] = {
        "version_name": version_name.group(1) if version_name else None,
        "version_code": int(version_code.group(1)) if version_code else None,
        "last_update": last_update.group(1).strip() if last_update else None,
        "primary_cpu_abi": primary_abi.group(1) if primary_abi else None,
        "apk_path": apk_path,
        "installed_apk_sha256": installed_hash,
        "local_apk_sha256": local_hash,
        "local_apk_matches_installed": bool(
            installed_hash and local_hash and installed_hash == local_hash
        ),
        "apk_contains_arm64_libtetramesh": apk_has_arm64_lib,
        "worker_pid": pid,
        "worker_service_running": service_running,
        "worker_listener_15555": listener_15555,
        "native_library_loaded_evidence": (
            "worker service running and TMP/TLS worker accepting connections"
            if service_running and pid and listener_15555
            else "incomplete"
        ),
    }
    if not (service_running and pid and listener_15555):
        raise SystemExit("TetraMesh worker service is not running/listening on the device")
    if local_apk.exists() and installed_hash and local_hash != installed_hash:
        report["package"]["warning"] = "installed APK hash differs from local rebuilt APK"


def android_diagnostics(serial: str, report: dict) -> None:
    rc, mem_out, _ = adb_shell(serial, "cat /proc/meminfo")
    mem = parse_meminfo(mem_out) if rc == 0 else {}
    rc, battery_out, _ = adb_shell(serial, "dumpsys battery")
    battery = parse_battery(battery_out) if rc == 0 else {}
    rc, stat_out, _ = adb_shell(serial, "cat /proc/stat")
    stat1 = parse_proc_stat(stat_out) if rc == 0 else {}
    time.sleep(1.0)
    rc, stat_out2, _ = adb_shell(serial, "cat /proc/stat")
    stat2 = parse_proc_stat(stat_out2) if rc == 0 else {}
    cpu_usage = proc_stat_usage(stat1, stat2) if stat1.get("cpu") else {}
    rc, online_out, _ = adb_shell(serial, "cat /sys/devices/system/cpu/online")
    rc, net1_out, _ = adb_shell(serial, "cat /proc/net/dev")
    time.sleep(1.0)
    rc, net2_out, _ = adb_shell(serial, "cat /proc/net/dev")

    def parse_net(text: str) -> tuple[int, int]:
        rx = tx = 0
        for line in text.splitlines()[2:]:
            if ":" not in line:
                continue
            iface, data = line.split(":", 1)
            if iface.strip() == "lo":
                continue
            fields = data.split()
            if len(fields) >= 16:
                rx += int(fields[0])
                tx += int(fields[8])
        return rx, tx

    net_rate = None
    if net1_out and net2_out:
        try:
            r1, t1 = parse_net(net1_out)
            r2, t2 = parse_net(net2_out)
            net_rate = {"rx_bytes_s": max(0, r2 - r1), "tx_bytes_s": max(0, t2 - t1)}
        except ValueError:
            net_rate = None
    report["android_diagnostics"] = {
        "meminfo": mem,
        "battery": battery,
        "battery_temperature_c": (
            int(battery["temperature"]) / 10.0
            if battery.get("temperature", "").lstrip("-").isdigit()
            else None
        ),
        "thermal_zone0": parse_thermal_zone(serial),
        "online_cpus": online_out.strip() if rc == 0 else None,
        "proc_stat_cpu": cpu_usage,
        "proc_net_rate": net_rate,
    }


def wait_for_telemetry(base: str, token: str, timeout: float = 30.0) -> dict:
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        state = launcher_get(base, token, "/api/state")
        last = state
        remotes = state.get("resources", {}).get("remotes", [])
        if remotes:
            r = remotes[0]
            if (
                r.get("online")
                and r.get("cpu_usage_pct") is not None
                and r.get("per_core_cpu_usage_pct")
                and r.get("network_rx_bytes_s") is not None
                and r.get("network_tx_bytes_s") is not None
            ):
                return state
        time.sleep(1.0)
    if last is None:
        raise SystemExit("launcher returned no state")
    return last


def validate_telemetry(state: dict, report: dict) -> None:
    simple = state.get("simple", {})
    remotes = state.get("resources", {}).get("remotes", [])
    if not remotes:
        raise SystemExit("no remote worker in launcher state")
    r = remotes[0]
    diag = report["android_diagnostics"]
    checks = {}

    checks["worker_online"] = bool(r.get("online"))
    checks["worker_trusted"] = bool((simple.get("phone") or {}).get("trusted"))
    checks["transport_usb"] = r.get("transport") == "usb"
    checks["arch_arm64"] = r.get("arch") == "arm64"

    cpu = r.get("cpu_usage_pct")
    per_core = r.get("per_core_cpu_usage_pct") or []
    checks["aggregate_cpu_measured"] = cpu is not None and 0.0 <= float(cpu) <= 100.0
    checks["per_core_cpu_measured"] = bool(per_core) and all(
        0.0 <= float(v) <= 100.0 for v in per_core
    )

    total_mem = r.get("memory_total_bytes")
    avail_mem = r.get("memory_available_bytes")
    mem_pct = r.get("memory_usage_pct")
    checks["memory_measured"] = (
        total_mem is not None
        and avail_mem is not None
        and mem_pct is not None
        and total_mem > 0
        and 0 <= avail_mem <= total_mem
        and 0.0 <= float(mem_pct) <= 100.0
    )
    diag_mem = diag.get("meminfo") or {}
    if diag_mem.get("MemTotal") and total_mem:
        checks["memory_total_matches_android"] = int(total_mem) == int(diag_mem["MemTotal"])

    temp = r.get("temperature_c")
    checks["temperature_measured"] = temp is not None and -40.0 <= float(temp) <= 150.0
    battery = r.get("battery_pct")
    checks["battery_measured"] = battery is not None and 0 <= int(battery) <= 100
    diag_battery = diag.get("battery", {})
    if diag_battery.get("level") and battery is not None:
        checks["battery_matches_android"] = abs(int(battery) - int(diag_battery["level"])) <= 2
    checks["thermal_state_present"] = bool(r.get("thermal_state"))

    rx = r.get("network_rx_bytes_s")
    tx = r.get("network_tx_bytes_s")
    checks["network_rx_measured"] = rx is not None and float(rx) >= 0.0
    checks["network_tx_measured"] = tx is not None and float(tx) >= 0.0

    online = diag.get("online_cpus")
    if online:
        # Compare reported logical count with sysfs online list count.
        count = 0
        for part in str(online).split(","):
            if "-" in part:
                a, b = part.split("-", 1)
                count += int(b) - int(a) + 1
            elif part.strip().isdigit():
                count += 1
        checks["cpu_core_count_matches_online"] = r.get("cpu_cores") == count

    cluster = state.get("resources", {}).get("cluster", {})
    checks["cluster_summary_consistent"] = (
        cluster.get("connected_remote_devices") == 1
        and cluster.get("available_worker_capacity", 0) >= 1
        and cluster.get("total_reported_cluster_cpus")
        == (cluster.get("local_logical_cpus") or 0) + (r.get("cpu_cores") or 0)
    )

    report["telemetry"] = {
        "worker": r,
        "simple": simple,
        "cluster": cluster,
        "comparison": {
            "android_mem_total_bytes": diag_mem.get("MemTotal"),
            "worker_mem_total_bytes": total_mem,
            "android_mem_available_bytes": diag_mem.get("MemAvailable"),
            "worker_mem_available_bytes": avail_mem,
            "android_battery_level": diag_battery.get("level"),
            "worker_battery_pct": battery,
            "android_battery_temp_c": diag.get("battery_temperature_c"),
            "android_thermal_zone0_c": (diag.get("thermal_zone0") or {}).get("celsius"),
            "worker_temperature_c": temp,
            "android_proc_stat_cpu_pct": diag.get("proc_stat_cpu", {}).get("aggregate_pct"),
            "worker_cpuidle_cpu_pct": cpu,
            "android_proc_stat_per_core_pct": diag.get("proc_stat_cpu", {}).get("per_core_pct"),
            "worker_per_core_pct": per_core,
            "android_proc_net_rate": diag.get("proc_net_rate"),
            "worker_network_rx_bytes_s": rx,
            "worker_network_tx_bytes_s": tx,
        },
        "checks": checks,
    }
    failed = [k for k, v in checks.items() if not v]
    if failed:
        print("Telemetry checks not satisfied:", ", ".join(failed))


def run_benchmark(base: str, token: str, matrix_size: int, runs: int, report: dict) -> None:
    print(f"Running distributed benchmark matrix_mul {matrix_size}x{matrix_size} runs={runs} ...")
    bench = launcher_post(
        base,
        token,
        "/api/benchmark",
        {"matrix_size": matrix_size, "runs": runs},
        timeout=600.0,
    )
    checks = {
        "local_median_positive": (bench.get("local_median_ms") or 0) > 0,
        "remote_median_positive": (bench.get("remote_median_ms") or 0) > 0,
        "combined_median_positive": (bench.get("combined_median_ms") or 0) > 0,
        "remote_checksum_verified": bench.get("remote_checksum_verified") is True,
        "combined_matches_local": bench.get("combined_matches_local") is True,
        "samples_count": len(bench.get("samples") or []) == runs,
        "worker_identified": bool(bench.get("worker_device_id")),
    }
    report["benchmark"] = {"report": bench, "checks": checks}
    if not all(checks.values()):
        failed = [k for k, v in checks.items() if not v]
        raise SystemExit(f"benchmark validation failed: {failed}")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--serial", default="R3CT30DW0YE")
    parser.add_argument("--model", default="SM-S901W")
    parser.add_argument("--launcher-url", default=os.environ.get("TETRAMESH_LAUNCHER_URL", ""))
    parser.add_argument("--local-apk", default=str(DEFAULT_APK))
    parser.add_argument("--matrix-size", type=int, default=512)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--json-out", default="/tmp/opencode/physical_validation.json")
    args = parser.parse_args()
    if not args.launcher_url:
        raise SystemExit("--launcher-url or TETRAMESH_LAUNCHER_URL is required")
    base, token = launcher_base(args.launcher_url)
    report: dict = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "serial": args.serial,
    }

    check_device(args.serial, args.model, report)
    print("Device:", json.dumps(report["device"], indent=2))
    check_package(args.serial, Path(args.local_apk), report)
    print("Package:", json.dumps(report["package"], indent=2))
    android_diagnostics(args.serial, report)
    print("Android diagnostics:", json.dumps(report["android_diagnostics"], indent=2))
    state = wait_for_telemetry(base, token, timeout=40.0)
    validate_telemetry(state, report)
    print("Telemetry comparison:", json.dumps(report["telemetry"]["comparison"], indent=2))
    print("Telemetry checks:", json.dumps(report["telemetry"]["checks"], indent=2))
    run_benchmark(base, token, args.matrix_size, args.runs, report)
    print("Benchmark summary:", json.dumps(report["benchmark"]["report"], indent=2)[:6000])
    Path(args.json_out).write_text(json.dumps(report, indent=2))
    print(f"wrote {args.json_out}")
    failed_checks = [
        k for k, v in report["telemetry"]["checks"].items() if not v
    ] + [k for k, v in report["benchmark"]["checks"].items() if not v]
    if failed_checks:
        print("FAILED CHECKS:", ", ".join(failed_checks))
        return 1
    print("PHYSICAL_VALIDATION_OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
