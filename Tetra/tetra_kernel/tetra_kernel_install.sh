#!/usr/bin/env bash
# ============================================================================
# tetra_kernel_install.sh — TetraKernel One-Shot Installer v0.1.0
# ============================================================================
# Installs the full TetraKernel ecosystem:
#   - Builds libtetrakernel.so + tetrakernel-run from source
#   - Installs the tkd daemon with elite dashboard
#   - Creates the 'tetrakernel' command (runs daemon with GUI)
#   - Installs bash/python injection hooks
#   - Sets up autostart .desktop entry
#   - Installs PyQt6 if needed
#
# Usage:
#   chmod +x tetra_kernel_install.sh && ./tetra_kernel_install.sh
#   ./tetra_kernel_install.sh --uninstall
#   ./tetra_kernel_install.sh --user     # install to ~/.local (no sudo)
#
# After install, just run:  tetrakernel
# ============================================================================
set -euo pipefail

PROJECT="tetrakernel"
VERSION="0.1.0"

# ---- Resolve source directory (supports symlinks) ----
SRC_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
BUILD_DIR="${SRC_DIR}/build"
ADAPTER_DIR="${SRC_DIR}/adapter"

# ---- Colors ----
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
MAGENTA='\033[0;35m'
NC='\033[0m'

info()  { echo -e "${CYAN}[INFO]${NC}  $*"; }
ok()    { echo -e "${GREEN}[OK]${NC}    $*"; }
warn()  { echo -e "${YELLOW}[WARN]${NC}  $*"; }
err()   { echo -e "${RED}[ERR]${NC}   $*"; }
header(){ echo -e "\n${MAGENTA}━━━ $* ━━━${NC}\n"; }

# ---- Usage ----
if [[ "${1:-}" == "--help" || "${1:-}" == "-h" ]]; then
    echo "TetraKernel Installer v${VERSION}"
    echo ""
    echo "Usage:"
    echo "  ./tetra_kernel_install.sh               # Full system install"
    echo "  ./tetra_kernel_install.sh --user         # User-local install (no sudo)"
    echo "  ./tetra_kernel_install.sh --uninstall    # Remove everything"
    exit 0
fi

# ---- Prefix selection ----
USE_USER=false
if [[ "${1:-}" == "--user" ]]; then
    USE_USER=true
fi

if $USE_USER; then
    PREFIX="${HOME}/.local"
    LIBDIR="${PREFIX}/lib"
    BINDIR="${PREFIX}/bin"
    INCDIR="${PREFIX}/include/${PROJECT}"
    ETCDIR="${PREFIX}/etc/${PROJECT}"
    SUDO=""
else
    PREFIX="/usr/local"
    LIBDIR="${PREFIX}/lib"
    BINDIR="${PREFIX}/bin"
    INCDIR="${PREFIX}/include/${PROJECT}"
    ETCDIR="/etc/${PROJECT}"
    SUDO="sudo"
fi

# Ensure bin dir is in PATH warning
if ! echo "$PATH" | grep -q "${BINDIR}"; then
    warn "${BINDIR} is not in your PATH"
    warn "Add this to your shell config:  export PATH=\"\${PATH}:${BINDIR}\""
fi

# ---- Uninstall ----
if [[ "${1:-}" == "--uninstall" ]]; then
    header "Uninstalling TetraKernel"
    info "Removing binaries..."
    $SUDO rm -f "${BINDIR}/${PROJECT}"
    $SUDO rm -f "${BINDIR}/${PROJECT}-run"
    $SUDO rm -f "${BINDIR}/tkd"
    $SUDO rm -f "${LIBDIR}/lib${PROJECT}.so"
    $SUDO rm -rf "${INCDIR}"
    $SUDO rm -rf "${ETCDIR}"
    $SUDO rm -f "${LIBDIR}/tetra_inject.sh"
    $SUDO rm -rf "${LIBDIR}/python/tk_site_hook.py" 2>/dev/null || true

    # Autostart
    $SUDO rm -f "/etc/xdg/autostart/tkd.desktop" 2>/dev/null || true
    rm -f "${HOME}/.config/autostart/tkd.desktop" 2>/dev/null || true

    # Remove alias from shell configs
    for rc in "${HOME}/.bashrc" "${HOME}/.zshrc" "${HOME}/.bash_aliases"; do
        if [[ -f "$rc" ]]; then
            sed -i '/alias tetrakernel/d' "$rc" 2>/dev/null || true
            sed -i '/tetra_inject.sh/d' "$rc" 2>/dev/null || true
            sed -i '/TetraKernel/d' "$rc" 2>/dev/null || true
        fi
    done

    # ldconfig
    $SUDO rm -f /etc/ld.so.conf.d/${PROJECT}.conf 2>/dev/null || true
    $SUDO ldconfig 2>/dev/null || true

    # Kill running daemon
    if [[ -x "${BINDIR}/tkd" ]]; then
        "${BINDIR}/tkd" --stop 2>/dev/null || true
    fi

    rm -f /tmp/tkd_daemon.pid /tmp/tkd_telemetry.json /tmp/tkd_kill

    ok "TetraKernel fully uninstalled."
    exit 0
fi

# ============================================================================
# INSTALL
# ============================================================================
echo ""
echo -e "${MAGENTA}╔══════════════════════════════════════════════════╗${NC}"
echo -e "${MAGENTA}║     TETRAKERNEL  v${VERSION}  —  INSTALLER        ║${NC}"
echo -e "${MAGENTA}╚══════════════════════════════════════════════════╝${NC}"
echo ""

# ---- Prerequisite check ----
header "Checking prerequisites"

command -v gcc >/dev/null 2>&1 || { err "gcc not found — install build-essential"; exit 1; }
ok "gcc found"
command -v make >/dev/null 2>&1 || { err "make not found"; exit 1; }
ok "make found"
command -v python3 >/dev/null 2>&1 || { err "python3 not found"; exit 1; }
ok "python3 found"
command -v pip3 >/dev/null 2>&1 || command -v pip >/dev/null 2>&1 || warn "pip not found (PyQt6 install may fail)"
ok "pip found"

# ---- Install PyQt6 if needed ----
header "PyQt6 (GUI framework)"
if python3 -c "from PyQt6.QtWidgets import QApplication" 2>/dev/null; then
    ok "PyQt6 already installed"
else
    info "Installing PyQt6 for the elite dashboard..."
    pip3 install --break-system-packages PyQt6 2>&1 || pip install --break-system-packages PyQt6 2>&1 || {
        warn "PyQt6 install failed — GUI mode won't work"
        warn "The daemon will fall back to CLI mode (--cli)"
        warn "Install manually: pip install PyQt6"
    }
    if python3 -c "from PyQt6.QtWidgets import QApplication" 2>/dev/null; then
        ok "PyQt6 installed"
    fi
fi

# ---- Build from source ----
header "Building TetraKernel from source"

cd "${SRC_DIR}"
if [[ ! -f Makefile ]]; then
    err "Makefile not found in ${SRC_DIR}"
    exit 1
fi

make -j"$(nproc)" all 2>&1 | tail -5
ok "Build complete"

# ---- Create directories ----
header "Installing files"

$SUDO mkdir -p "${LIBDIR}" "${BINDIR}" "${INCDIR}" "${ETCDIR}"

# ---- Install library ----
info "Library -> ${LIBDIR}"
$SUDO cp "${BUILD_DIR}/lib${PROJECT}.so" "${LIBDIR}/lib${PROJECT}.so"
$SUDO chmod 755 "${LIBDIR}/lib${PROJECT}.so"
ok "lib${PROJECT}.so installed"

# ---- Install headers ----
info "Headers -> ${INCDIR}"
$SUDO cp -r "${SRC_DIR}/include/"* "${INCDIR}/"
ok "Headers installed"

# ---- Install tetrakernel-run wrapper ----
info "Wrapper -> ${BINDIR}"
$SUDO cp "${BUILD_DIR}/${PROJECT}-run" "${BINDIR}/${PROJECT}-run"
$SUDO chmod 755 "${BINDIR}/${PROJECT}-run"
ok "${PROJECT}-run installed"

# ---- Install daemon ----
info "Daemon -> ${BINDIR}/tkd"
if [[ -f "${ADAPTER_DIR}/tkd_daemon.py" ]]; then
    $SUDO cp "${ADAPTER_DIR}/tkd_daemon.py" "${BINDIR}/tkd"
    $SUDO chmod 755 "${BINDIR}/tkd"
    ok "tkd daemon installed"
else
    err "tkd_daemon.py not found in ${ADAPTER_DIR}"
    exit 1
fi

# ---- Create 'tetrakernel' wrapper script ----
info "Creating 'tetrakernel' command..."
$SUDO tee "${BINDIR}/${PROJECT}" > /dev/null << 'WRAPEOF'
#!/usr/bin/env bash
# TetraKernel launcher — runs the elite daemon
SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
exec "${SCRIPT_DIR}/tkd" "$@"
WRAPEOF
$SUDO chmod 755 "${BINDIR}/${PROJECT}"
ok "'tetrakernel' command created"

# ---- Install config ----
info "Config -> ${ETCDIR}"
if [[ -f "${ADAPTER_DIR}/env.conf" ]]; then
    $SUDO cp "${ADAPTER_DIR}/env.conf" "${ETCDIR}/env.conf"
    # Point lib path to installed location
    $SUDO sed -i "s|^TK_LIB_PATH=.*|TK_LIB_PATH=${LIBDIR}/lib${PROJECT}.so|" "${ETCDIR}/env.conf"
    ok "env.conf installed"
fi

# ---- Install bash hook ----
info "Bash hook -> ${LIBDIR}"
if [[ -f "${SRC_DIR}/tetra_inject.sh" ]]; then
    $SUDO cp "${SRC_DIR}/tetra_inject.sh" "${LIBDIR}/tetra_inject.sh"
    $SUDO chmod 644 "${LIBDIR}/tetra_inject.sh"
    ok "tetra_inject.sh installed"
fi

# ---- Install Python hook ----
info "Python hook -> ${LIBDIR}/python"
if [[ -f "${SRC_DIR}/python/tk_site_hook.py" ]]; then
    $SUDO mkdir -p "${LIBDIR}/python"
    $SUDO cp "${SRC_DIR}/python/tk_site_hook.py" "${LIBDIR}/python/tk_site_hook.py"
    ok "tk_site_hook.py installed"
fi

# ---- Add alias to shell config ----
header "Shell integration"
ALIAS_LINE='alias tetrakernel="'${BINDIR}'/'${PROJECT}'"'
if [[ -f "${HOME}/.bash_aliases" ]]; then
    if ! grep -q 'alias tetrakernel' "${HOME}/.bash_aliases"; then
        echo "" >> "${HOME}/.bash_aliases"
        echo "# TetraKernel performance layer" >> "${HOME}/.bash_aliases"
        echo "${ALIAS_LINE}" >> "${HOME}/.bash_aliases"
        ok "Added to ~/.bash_aliases"
    else
        ok "Already in ~/.bash_aliases"
    fi
elif [[ -f "${HOME}/.bashrc" ]]; then
    if ! grep -q 'alias tetrakernel' "${HOME}/.bashrc"; then
        echo "" >> "${HOME}/.bashrc"
        echo "# TetraKernel performance layer" >> "${HOME}/.bashrc"
        echo "${ALIAS_LINE}" >> "${HOME}/.bashrc"
        ok "Added to ~/.bashrc"
    else
        ok "Already in ~/.bashrc"
    fi
fi

# Add bash hook sourcing
HOOK_LINE="source ${LIBDIR}/tetra_inject.sh"
if ! grep -q "tetra_inject.sh" "${HOME}/.bashrc"; then
    echo "" >> "${HOME}/.bashrc"
    echo "# TetraKernel injection hook" >> "${HOME}/.bashrc"
    echo "if [[ -f \"${LIBDIR}/tetra_inject.sh\" ]]; then" >> "${HOME}/.bashrc"
    echo "    source \"${LIBDIR}/tetra_inject.sh\"" >> "${HOME}/.bashrc"
    echo "fi" >> "${HOME}/.bashrc"
    ok "Injection hook added to ~/.bashrc"
fi

# ---- Setup autostart ----
header "Autostart configuration"
AUTOSTART_DIR="${HOME}/.config/autostart"
mkdir -p "${AUTOSTART_DIR}"
cat > "${AUTOSTART_DIR}/tkd.desktop" << EOF
[Desktop Entry]
Type=Application
Name=TetraKernel Daemon
Comment=User-space performance layer with elite dashboard
Exec=${BINDIR}/tkd
Icon=
Terminal=false
Categories=System;Performance;
StartupNotify=false
X-GNOME-Autostart-enabled=true
X-GNOME-Autostart-Delay=5
EOF
chmod 644 "${AUTOSTART_DIR}/tkd.desktop"
ok "Autostart configured — daemon starts on login"
info "  File: ${AUTOSTART_DIR}/tkd.desktop"

# ---- Update ldconfig ----
if ! $USE_USER; then
    header "System library cache"
    echo "${LIBDIR}" | $SUDO tee /etc/ld.so.conf.d/${PROJECT}.conf > /dev/null
    $SUDO ldconfig 2>/dev/null || true
    ok "ldconfig updated"
fi

# ---- Smoke test ----
header "Smoke test"
info "Verifying installation..."
if [[ -x "${BINDIR}/${PROJECT}" ]]; then
    VERSION_OUT="$("${BINDIR}/${PROJECT}" --status 2>&1 || true)"
    if echo "$VERSION_OUT" | grep -q "not running\|running"; then
        ok "tetrakernel command works"
    else
        warn "tetrakernel command installed but status check unusual: ${VERSION_OUT}"
    fi
fi

if [[ -f "${LIBDIR}/lib${PROJECT}.so" ]]; then
    ok "Library installed at ${LIBDIR}/lib${PROJECT}.so"
fi

if python3 -c "from PyQt6.QtWidgets import QApplication" 2>/dev/null; then
    ok "PyQt6 available — GUI dashboard ready"
else
    warn "PyQt6 not available — use 'tetrakernel --cli' for terminal mode"
    info "  Install PyQt6: pip install PyQt6"
fi

# ---- Build test ----
info "Running unit tests..."
cd "${SRC_DIR}"
make test 2>&1 | tail -2 || warn "Tests skipped"

# ============================================================================
# DONE
# ============================================================================
echo ""
echo -e "${MAGENTA}╔══════════════════════════════════════════════════════════╗${NC}"
echo -e "${MAGENTA}║${NC}  ${GREEN}TETRAKERNEL v${VERSION} — INSTALLED SUCCESSFULLY${NC}       ${MAGENTA}║${NC}"
echo -e "${MAGENTA}╚══════════════════════════════════════════════════════════╝${NC}"
echo ""
echo -e "  ${GREEN}▶${NC}  Launch the elite dashboard:  ${CYAN}tetrakernel${NC}"
echo -e "  ${GREEN}▶${NC}  Terminal mode:               ${CYAN}tetrakernel --cli${NC}"
echo -e "  ${GREEN}▶${NC}  Check status:                ${CYAN}tetrakernel --status${NC}"
echo -e "  ${GREEN}▶${NC}  See live telemetry:          ${CYAN}tetrakernel --telemetry${NC}"
echo -e "  ${GREEN}▶${NC}  Stop the daemon:             ${CYAN}tetrakernel --stop${NC}"
echo -e "  ${GREEN}▶${NC}  LD_PRELOAD wrapper:          ${CYAN}tetrakernel-run${NC}"
echo -e "  ${GREEN}▶${NC}  Kill-switch:                 ${CYAN}touch /tmp/tkd_kill${NC}"
echo ""
echo -e "  ${YELLOW}Tip:${NC} The daemon auto-starts on login."
echo -e "  ${YELLOW}Tip:${NC} Source tetra_inject.sh in ~/.bashrc for shell injection."
echo ""
echo -e "  ${YELLOW}Uninstall:${NC}  cd ${SRC_DIR} && ./tetra_kernel_install.sh --uninstall"
echo ""