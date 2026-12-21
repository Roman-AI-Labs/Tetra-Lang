# ============================================================================
# tk_site_hook.py — TetraKernel Python site hook
#
# HARD INVARIANTS:
#   1. NEVER mutates sys.path destructively.
#   2. Sets environment variables and SHM helpers only — never patches
#      builtins, never wraps imports, never monkey-patches stdlib.
#   3. Honours TK_DISABLE=1 / TK_ENABLE=0 kill-switch immediately.
#   4. Opt-in only: fires only when TK_AUTO_INJECT=1 or when explicitly
#      imported by user code.
#
# What it does:
#   - Exports TK_ENABLE=1 into os.environ (if kill-switch allows).
#   - tk_shm_path() helper for /dev/shm paths for ring buffers.
#   - tk_ring_info() to introspect existing ring buffers.
#   - tk_version() / tk_is_available() / tk_env_summary() helpers.
#
# What it does NOT do:
#   - No LD_PRELOAD manipulation (that's the shell hook's job).
#   - No sys.path mutation.
#   - No import wrapping or builtin shadowing.
# ============================================================================

import os
import hashlib
import struct
from typing import Optional

__version__ = "0.1.0"
_EXPECTED_TK_VERSION = "0.1.0"


def _tk_disabled():
    if os.environ.get("TK_DISABLE") == "1":
        return True
    if os.environ.get("TK_ENABLE") == "0":
        return True
    return False


def _should_activate():
    if _tk_disabled():
        return False
    if os.environ.get("TK_AUTO_INJECT") != "1":
        return False
    return True


_hook_active = False


def tk_version():
    return _EXPECTED_TK_VERSION


def tk_shm_path(name):
    safe = "".join(c for c in name if c.isalnum() or c == "_")
    if safe != name:
        safe = "tk_" + hashlib.sha256(name.encode()).hexdigest()[:16]
    return "/dev/shm/tk_ring_" + safe


def tk_ring_info(name):
    path = tk_shm_path(name)
    if not os.path.exists(path):
        return None
    try:
        with open(path, "rb") as f:
            header = f.read(256)
    except (OSError, PermissionError):
        return None
    if len(header) < 64:
        return None
    try:
        magic, version, head, tail, capacity, slot_size = struct.unpack_from(
            "<QQQQQQ", header
        )
    except struct.error:
        return None
    return {
        "magic": magic,
        "version": version,
        "capacity": capacity,
        "slot_size": slot_size,
        "head": head,
        "tail": tail,
    }


def tk_is_available():
    lib_path = os.environ.get("TK_LIB_PATH", "/usr/local/lib/libtetrakernel.so")
    return os.path.exists(lib_path)


def tk_env_summary():
    return {
        "tk_disable": os.environ.get("TK_DISABLE", "0"),
        "tk_enable": os.environ.get("TK_ENABLE", "0"),
        "tk_auto_inject": os.environ.get("TK_AUTO_INJECT", "0"),
        "tk_cache": os.environ.get("TK_CACHE", "1"),
        "ld_preload": os.environ.get("LD_PRELOAD", ""),
        "lib_available": tk_is_available(),
        "hook_version": __version__,
    }


if _should_activate():
    os.environ.setdefault("TK_ENABLE", "1")
    _hook_active = True
