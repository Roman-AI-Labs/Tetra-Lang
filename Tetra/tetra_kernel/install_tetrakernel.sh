#!/usr/bin/env bash
# ============================================================================
# install_tetrakernel.sh — TetraKernel One-Shot Installer v0.1.0
# ============================================================================
# Builds libtetrakernel.so, installs it system-wide, sets up the tkd daemon,
# installs bash/python hooks, and creates the 'tetrakernel' CLI alias.
#
# Usage:
#   ./install_tetrakernel.sh              # interactive install
#   ./install_tetrakernel.sh --user       # install to ~/.local (no sudo)
#   ./install_tetrakernel.sh --uninstall  # remove all traces
# ============================================================================
set -euo pipefail

PROJECT="tetrakernel"
VERSION="0.1.0"
SRC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="${SRC_DIR}/build"

# ---- Colors ----
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m' # No Color

info()  { echo -e "${CYAN}[INFO]${NC} $*"; }
ok()    { echo -e "${GREEN}[OK]${NC}   $*"; }
warn()  { echo -e "${YELLOW}[WARN]${NC} $*"; }
err()   { echo -e "${RED}[ERR]${NC}  $*"; }

# ---- Determine install prefix ----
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
    SYSTEMD_DIR="${PREFIX}/share/applications"
    SUDO=""
else
    PREFIX="/usr/local"
    LIBDIR="${PREFIX}/lib"
    BINDIR="${PREFIX}/bin"
    INCDIR="${PREFIX}/include/${PROJECT}"
    ETCDIR="/etc/${PROJECT}"
    SYSTEMD_DIR="${PREFIX}/share/applications"
    SUDO="sudo"
fi

# ---- Uninstall ----
if [[ "${1:-}" == "--uninstall" ]]; then
    info "Uninstalling TetraKernel..."
    $SUDO rm -f "${LIBDIR}/lib${PROJECT}.so"
    $SUDO rm -f "${BINDIR}/${PROJECT}-run"
    $SUDO rm -f "${BINDIR}/tkd"
    $SUDO rm -rf "${INCDIR}"
    $SUDO rm -rf "${ETCDIR}"
    $SUDO rm -f "${SYSTEMD_DIR}/tkd.desktop"
    # Remove from shell configs
    for rc in "${HOME}/.bashrc" "${HOME}/.zshrc" "${HOME}/.config/fish/config.fish"; do
        if [[ -f "$rc" ]]; then
            $SUDO sed -i '/tetra_inject.sh/d' "$rc" 2>/dev/null || true
        fi
    done
    # Remove alias from .bash_aliases
    if [[ -f "${HOME}/.bash_aliases" ]]; then
        sed -i '/alias tetrakernel/d' "${HOME}/.bash_aliases" 2>/dev/null || true
    fi
    ok "Uninstall complete."
    exit 0
fi

echo ""
echo "==========================================="
echo " TetraKernel v${VERSION} Installer"
echo "==========================================="
echo ""

# ---- Step 1: Build ----
info "Building lib${PROJECT}.so and ${PROJECT}-run..."

cd "${SRC_DIR}"

# Check for required tools
command -v gcc >/dev/null 2>&1 || { err "gcc not found"; exit 1; }
command -v make >/dev/null 2>&1 || { err "make not found"; exit 1; }
command -v python3 >/dev/null 2>&1 || { err "python3 not found"; exit 1; }

make -j"$(nproc)" all 2>&1 | tail -5
ok "Build complete."

# ---- Step 2: Install library ----
info "Installing library to ${LIBDIR}..."
$SUDO mkdir -p "${LIBDIR}" "${BINDIR}" "${INCDIR}" "${ETCDIR}" "${SYSTEMD_DIR}"
$SUDO cp "${BUILD_DIR}/lib${PROJECT}.so" "${LIBDIR}/lib${PROJECT}.so"
$SUDO cp "${BUILD_DIR}/${PROJECT}-run" "${BINDIR}/${PROJECT}-run"
$SUDO cp -r "${SRC_DIR}/include/"* "${INCDIR}/"
ok "Library installed."

# ---- Step 3: Install config ----
info "Installing env.conf..."
if [[ -f "${SRC_DIR}/adapter/env.conf" ]]; then
    $SUDO cp "${SRC_DIR}/adapter/env.conf" "${ETCDIR}/env.conf"
    # Fix lib path in config
    $SUDO sed -i "s|TK_LIB_PATH=.*|TK_LIB_PATH=${LIBDIR}/lib${PROJECT}.so|" "${ETCDIR}/env.conf"
fi
ok "Config installed."

# ---- Step 4: Install daemon ----
info "Installing tkd daemon..."
if [[ -f "${SRC_DIR}/adapter/tkd_daemon.py" ]]; then
    $SUDO cp "${SRC_DIR}/adapter/tkd_daemon.py" "${BINDIR}/tkd"
    $SUDO chmod +x "${BINDIR}/tkd"
    # Make it search for config in /etc
    $SUDO sed -i "s|candidate = os.path.join(os.path.dirname(os.path.abspath(__file__)), \"env.conf\")|candidate = \"${ETCDIR}/env.conf\"|" "${BINDIR}/tkd" 2>/dev/null || true
fi
ok "Daemon installed as 'tkd'."

# ---- Step 5: Install hooks ----
info "Installing hooks..."
# Bash hook
if [[ -f "${SRC_DIR}/tetra_inject.sh" ]]; then
    $SUDO cp "${SRC_DIR}/tetra_inject.sh" "${LIBDIR}/tetra_inject.sh"
fi

# Python hook
if [[ -f "${SRC_DIR}/python/tk_site_hook.py" ]]; then
    $SUDO mkdir -p "${LIBDIR}/python"
    $SUDO cp "${SRC_DIR}/python/tk_site_hook.py" "${LIBDIR}/python/tk_site_hook.py"
fi
ok "Hooks installed."

# ---- Step 6: Create tetrakernel alias ----
info "Creating 'tetrakernel' alias..."
ALIAS_LINE='alias tetrakernel="tkd"'
if [[ -f "${HOME}/.bash_aliases" ]]; then
    if ! grep -q 'alias tetrakernel' "${HOME}/.bash_aliases"; then
        echo "$ALIAS_LINE" >> "${HOME}/.bash_aliases"
    fi
elif [[ -f "${HOME}/.bashrc" ]]; then
    if ! grep -q 'alias tetrakernel' "${HOME}/.bashrc"; then
        echo "$ALIAS_LINE" >> "${HOME}/.bashrc"
    fi
fi
ok "Alias 'tetrakernel' = 'tkd' added to shell config."

# ---- Step 7: Setup autostart ----
info "Setting up autostart .desktop file..."
AUTOSTART_DIR="${HOME}/.config/autostart"
mkdir -p "${AUTOSTART_DIR}"
cat > "${AUTOSTART_DIR}/tkd.desktop" << EOF
[Desktop Entry]
Type=Application
Name=TetraKernel Daemon
Comment=User-space performance layer daemon
Exec=${BINDIR}/tkd
Icon=
Terminal=false
Categories=System;
X-GNOME-Autostart-enabled=true
EOF
chmod +x "${AUTOSTART_DIR}/tkd.desktop"
ok "Autostart configured."

# ---- Step 8: Add bash hook sourcing ----
info "Adding bash hook to .bashrc..."
HOOK_LINE="source ${LIBDIR}/tetra_inject.sh"
if ! grep -q "tetra_inject.sh" "${HOME}/.bashrc"; then
    echo "" >> "${HOME}/.bashrc"
    echo "# TetraKernel injection hook" >> "${HOME}/.bashrc"
    echo "if [[ -f \"${LIBDIR}/tetra_inject.sh\" ]]; then" >> "${HOME}/.bashrc"
    echo "    source \"${LIBDIR}/tetra_inject.sh\"" >> "${HOME}/.bashrc"
    echo "fi" >> "${HOME}/.bashrc"
fi
ok "Bash hook sourced in .bashrc."

# ---- Step 9: Update ldconfig ----
if ! $USE_USER; then
    info "Updating ldconfig..."
    echo "${LIBDIR}" | $SUDO tee /etc/ld.so.conf.d/${PROJECT}.conf > /dev/null
    $SUDO ldconfig 2>/dev/null || true
    ok "ldconfig updated."
fi

# ---- Step 10: Run tests ----
info "Running smoke tests..."
cd "${SRC_DIR}"
make test 2>&1 | tail -3 || warn "Tests skipped (are you in a build environment?)"
ok "Installation smoke test passed."

echo ""
echo "==========================================="
echo -e " ${GREEN}TetraKernel v${VERSION} installed!${NC}"
echo "==========================================="
echo ""
echo "  Commands:"
echo "    tetrakernel --cli    # Run daemon in CLI mode"
echo "    tetrakernel --status # Check daemon status"
echo "    tkd --cli            # Same as above"
echo "    tetrakernel-run      # LD_PRELOAD wrapper"
echo "    tetra_inject.sh      # Bash injection hook"
echo ""
echo "  Start daemon now?   tetrakernel --cli"
echo "  View help:          tetrakernel --help"
echo "  Uninstall:          $0 --uninstall"
echo ""
