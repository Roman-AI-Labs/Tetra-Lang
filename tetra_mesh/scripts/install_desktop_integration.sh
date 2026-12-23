#!/usr/bin/env bash
# Install TetraMesh desktop integration (user-level only, no sudo/root).
#
# - builds the pure-Rust local launcher (works without Tauri/WebKit/npm)
# - installs the launcher binary and wrapper to ~/.local
# - generates/installs the TetraMesh × TetraKernel icon
# - writes desktop entries to ~/Desktop and ~/.local/share/applications
# - wires TetraKernel env.conf (~/.local/etc/tetrakernel/env.conf) into the
#   launcher so the installed libtetrakernel.so is discovered and kill-switches
#   are honored.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

HOME_DIR="${HOME:?HOME must be set}"
BIN_DIR="$HOME_DIR/.local/bin"
LIB_DIR="$HOME_DIR/.local/lib/tetramesh"
ICON_DIR="$HOME_DIR/.local/share/icons"
APP_DIR="$HOME_DIR/.local/share/applications"
DESKTOP_DIR="$HOME_DIR/Desktop"

mkdir -p "$BIN_DIR" "$LIB_DIR" "$ICON_DIR" "$APP_DIR" "$DESKTOP_DIR"

echo "[1/5] Building TetraMesh local launcher (release)..."
cargo build --release -p tetramesh-desktop --bin tetramesh-launcher

echo "[2/5] Installing launcher binary and wrapper..."
install -m 0755 "$ROOT/target/release/tetramesh-launcher" "$LIB_DIR/tetramesh-launcher"

cat > "$BIN_DIR/tetramesh" <<EOF
#!/usr/bin/env bash
# TetraMesh × TetraKernel launcher wrapper (installed by scripts/install_desktop_integration.sh).
set -euo pipefail

# Load local TetraKernel configuration (kill-switch + library path) when present.
TK_ENV_CONF="\${TETRAKERNEL_ENV_CONF:-\$HOME/.local/etc/tetrakernel/env.conf}"
if [[ -f "\$TK_ENV_CONF" ]]; then
  set -a
  # shellcheck disable=SC1090
  . "\$TK_ENV_CONF"
  set +a
fi

# Make the installed TetraKernel library discoverable by TetraMesh.
if [[ -z "\${TETRAMESH_TETRAKERNEL_PATH:-}" ]]; then
  if [[ -n "\${TK_LIB_PATH:-}" && -f "\${TK_LIB_PATH}" ]]; then
    export TETRAMESH_TETRAKERNEL_PATH="\$TK_LIB_PATH"
  elif [[ -f "\$HOME/.local/lib/libtetrakernel.so" ]]; then
    export TETRAMESH_TETRAKERNEL_PATH="\$HOME/.local/lib/libtetrakernel.so"
  fi
fi

BIN="\$HOME/.local/lib/tetramesh/tetramesh-launcher"
if [[ ! -x "\$BIN" ]]; then
  BIN="$ROOT/target/release/tetramesh-launcher"
fi
exec "\$BIN" "\$@"
EOF
chmod 0755 "$BIN_DIR/tetramesh"

echo "[3/5] Generating and installing icon..."
if python3 -c "import PIL" >/dev/null 2>&1; then
  python3 "$ROOT/scripts/generate_tetramesh_icon.py" "$ROOT/desktop/src-tauri/icons/icon.png" >/dev/null
  python3 - "$ROOT/desktop/src-tauri/icons/icon.png" "$ICON_DIR" <<'PY'
import sys
from pathlib import Path
from PIL import Image
src = Path(sys.argv[1])
icons = Path(sys.argv[2])
img = Image.open(src).convert("RGBA")
img.save(icons / "tetramesh.png")
for size in (256, 128, 64, 48, 32):
    d = icons / "hicolor" / f"{size}x{size}" / "apps"
    d.mkdir(parents=True, exist_ok=True)
    img.resize((size, size), Image.LANCZOS).save(d / "tetramesh.png")
print("icon installed")
PY
else
  cp "$ROOT/desktop/src-tauri/icons/icon.png" "$ICON_DIR/tetramesh.png"
  echo "Pillow unavailable; installed existing icon.png"
fi

echo "[4/5] Writing desktop entries..."
cat > "$APP_DIR/tetramesh.desktop" <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=TetraMesh
GenericName=PhaseLink Distributed Compute
Comment=TetraMesh PhaseLink Dashboard integrated with TetraKernel
Exec=$BIN_DIR/tetramesh
Icon=$ICON_DIR/tetramesh.png
Terminal=false
Categories=Utility;
Keywords=TetraMesh;TetraKernel;PhaseLink;Distributed;Compute;
StartupNotify=true
StartupWMClass=TetraMesh
EOF
cp "$APP_DIR/tetramesh.desktop" "$DESKTOP_DIR/TetraMesh.desktop"
chmod 0755 "$APP_DIR/tetramesh.desktop" "$DESKTOP_DIR/TetraMesh.desktop"

# Compatibility symlink so existing docs paths also find the installed library.
if [[ -f "$HOME_DIR/.local/lib/libtetrakernel.so" && ! -e "$HOME_DIR/.local/share/tetramesh/libtetrakernel.so" ]]; then
  mkdir -p "$HOME_DIR/.local/share/tetramesh"
  ln -s "$HOME_DIR/.local/lib/libtetrakernel.so" "$HOME_DIR/.local/share/tetramesh/libtetrakernel.so"
fi

echo "[5/5] Refreshing desktop metadata..."
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gio >/dev/null 2>&1; then
  gio set "$DESKTOP_DIR/TetraMesh.desktop" metadata::trusted true >/dev/null 2>&1 || true
fi

echo
echo "TetraMesh desktop integration installed:"
echo "  Launcher:       $BIN_DIR/tetramesh"
echo "  Desktop entry:  $DESKTOP_DIR/TetraMesh.desktop"
echo "  App menu entry: $APP_DIR/tetramesh.desktop"
echo "  Icon:           $ICON_DIR/tetramesh.png"
echo
echo "Kernel status:"
"$BIN_DIR/tetramesh" --print-kernel || true
