#!/usr/bin/env bash
# ============================================================================
# tetra_inject.sh — TetraKernel Bash Injection Hook v0.1.0
# ============================================================================
# Source this file in ~/.bashrc or /etc/profile.d to activate TetraKernel
# performance layer for all interactive shells.
#
# Usage:
#   source tetra_inject.sh
#   tetra_inject.sh --status   # print injection status
#   tetra_inject.sh --off      # disable TetraKernel for this session
#   tetra_inject.sh --on       # re-enable
# ============================================================================

# Prevent double-sourcing
if [[ -n "${TK_SOURCED:-}" ]]; then
    return 0
fi
export TK_SOURCED=1

# ---- Kill-switch check ----
_tk_check_killswitch() {
    if [[ "${TK_DISABLE:-}" == "1" ]]; then
        return 0
    fi
    if [[ "${TK_ENABLE:-}" == "0" ]]; then
        return 0
    fi
    if [[ -f /tmp/tkd_kill ]]; then
        return 0
    fi
    return 1
}

# ---- Locate library ----
_tk_find_lib() {
    local candidates=(
        "${TK_LIB_PATH:-}"
        "/usr/local/lib/libtetrakernel.so"
        "/usr/lib/libtetrakernel.so"
        "${HOME}/.local/lib/libtetrakernel.so"
    )
    for cand in "${candidates[@]}"; do
        if [[ -n "$cand" && -f "$cand" ]]; then
            echo "$cand"
            return 0
        fi
    done
    return 1
}

# ---- Injection ----
_tk_inject() {
    if _tk_check_killswitch; then
        return 1
    fi

    local lib
    lib="$(_tk_find_lib)"
    if [[ -z "$lib" ]]; then
        return 1
    fi

    # Only inject if not already preloaded
    if [[ ! "${LD_PRELOAD:-}" =~ libtetrakernel\.so ]]; then
        export LD_PRELOAD="${lib}:${LD_PRELOAD}"
    fi

    # Set configuration env vars
    export TK_LIB_PATH="${lib}"
    export TK_ENABLE="${TK_ENABLE:-1}"
    export TK_CACHE="${TK_CACHE:-1}"
    export TK_ARENA_ENABLE="${TK_ARENA_ENABLE:-1}"
    export TK_RING_ENABLE="${TK_RING_ENABLE:-1}"
    export TK_MEMO_ENABLE="${TK_MEMO_ENABLE:-1}"
    export TK_COALESCE_ENABLE="${TK_COALESCE_ENABLE:-1}"

    return 0
}

# ---- Status ----
_tk_status() {
    if [[ -n "${LD_PRELOAD:-}" && "${LD_PRELOAD}" =~ libtetrakernel\.so ]]; then
        echo "TetraKernel: INJECTED (library: ${TK_LIB_PATH:-unknown})"
        echo "  Subsystems: cache=${TK_CACHE:-?} arena=${TK_ARENA_ENABLE:-?} ring=${TK_RING_ENABLE:-?} memo=${TK_MEMO_ENABLE:-?} coalesce=${TK_COALESCE_ENABLE:-?}"
    else
        echo "TetraKernel: NOT INJECTED"
    fi
}

# ---- CLI interface ----
if [[ "${BASH_SOURCE[0]}" != "${0}" ]]; then
    # Being sourced — auto-inject
    _tk_inject
else
    # Being executed directly
    case "${1:-}" in
        --status|-s)
            _tk_status
            ;;
        --off|--disable)
            unset LD_PRELOAD
            export TK_ENABLE=0
            echo "TetraKernel disabled for this session."
            ;;
        --on|--enable)
            export TK_ENABLE=1
            _tk_inject && echo "TetraKernel enabled." || echo "TetraKernel: injection failed."
            ;;
        --help|-h)
            echo "tetra_inject.sh — TetraKernel Bash Injection Hook"
            echo "  --status, -s      Show injection status"
            echo "  --off, --disable  Disable TetraKernel"
            echo "  --on, --enable    Enable TetraKernel"
            ;;
        *)
            _tk_inject
            _tk_status
            ;;
    esac
fi
