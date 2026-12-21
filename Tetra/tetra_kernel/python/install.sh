#!/usr/bin/env bash
# ============================================================================
# install.sh — Install the TetraKernel Python site hook
#
# HARD INVARIANTS:
#   1. NEVER mutates sys.path destructively.
#   2. Only copies a .pth file into site-packages that imports tk_site_hook.
#   3. Fully reversible: delete the .pth file to uninstall.
#
# Usage:
#   ./install.sh                  # install for current user
#   ./install.sh --system         # install system-wide (requires sudo)
#   ./install.sh --uninstall      # remove the .pth file
#   ./install.sh --check          # check if hook is installed
# ============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
HOOK_SRC="${SCRIPT_DIR}/tk_site_hook.py"
PTH_NAME="tetrakernel_hook.pth"
MODE="user"
UNINSTALL=false
CHECK=false

while [[ $# -gt 0 ]]; do
    case "$1" in
        --system) MODE="system" ;;
        --uninstall) UNINSTALL=true ;;
        --check) CHECK=true ;;
        --help|-h)
            echo "Usage: $0 [--system] [--uninstall] [--check]"
            echo "  --system      Install system-wide"
            echo "  --uninstall   Remove the hook"
            echo "  --check       Check installation status"
            exit 0
            ;;
        *) echo "Unknown: $1"; exit 1 ;;
    esac
    shift
done

find_sp() {
    if [[ "${MODE}" == "system" ]]; then
        python3 -c "import sysconfig; print(sysconfig.get_path('platlib'))" 2>/dev/null || \
        python3 -c "import site; print(site.getsitepackages()[0])" 2>/dev/null || \
        echo "/usr/local/lib/python3/dist-packages"
    else
        python3 -c "import site; print(site.getusersitepackages())" 2>/dev/null || \
        echo "${HOME}/.local/lib/python3/site-packages"
    fi
}

SITE_PKGS="$(find_sp)"
PTH_FILE="${SITE_PKGS}/${PTH_NAME}"

if ${CHECK}; then
    if [[ -f "${PTH_FILE}" ]]; then
        echo "INSTALLED: ${PTH_FILE}"
    else
        echo "NOT INSTALLED (looked at ${PTH_FILE})"
    fi
    exit 0
fi

if ${UNINSTALL}; then
    if [[ -f "${PTH_FILE}" ]]; then
        rm -f "${PTH_FILE}"
        echo "Removed: ${PTH_FILE}"
    else
        echo "Nothing to uninstall (${PTH_FILE} not found)"
    fi
    exit 0
fi

if [[ "${MODE}" == "system" ]] && [[ "$(id -u)" -ne 0 ]]; then
    echo "System install requires root. Use sudo."
    exit 1
fi

mkdir -p "${SITE_PKGS}"

cat > "${PTH_FILE}" <<'EOF'
# TetraKernel site hook — imported at Python startup.
# Disable: TK_DISABLE=1 or TK_ENABLE=0.
# Uninstall: delete this file.
import tk_site_hook
EOF

cp "${HOOK_SRC}" "${SITE_PKGS}/tk_site_hook.py"

echo "Installed:"
echo "  ${PTH_FILE}"
echo "  ${SITE_PKGS}/tk_site_hook.py"
echo ""
echo "Verify: python3 -c 'import tk_site_hook; print(tk_site_hook.tk_env_summary())'"
echo "Uninstall: $0 --uninstall"
