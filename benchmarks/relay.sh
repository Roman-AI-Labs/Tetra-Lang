#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
TETRA_SRC="$SCRIPT_DIR/tetra/relay_mesh.tetra"
OUT_DIR="$SCRIPT_DIR/.relay_build"
GEN_RS="$OUT_DIR/relay_mesh.rs"
BIN_PATH="$OUT_DIR/relay_mesh_bin"
TETRA_C="$PROJECT_DIR/target/release/tetra_c"

FPS=18
USE_COLOR=1
ONCE=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --fps) FPS="${2:-18}"; shift 2 ;;
        --no-color) USE_COLOR=0; shift ;;
        --once) ONCE=1; shift ;;
        --braille|--ascii) shift ;;
        --help|-h) echo "Usage: ./benchmarks/relay.sh [--fps N] [--no-color] [--once]"; exit 0 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

cleanup() {
    printf '\033[?25h\033[0m\n'
}
trap cleanup EXIT INT TERM HUP

mkdir -p "$OUT_DIR"

if [[ ! -x "$TETRA_C" ]]; then
    (cd "$PROJECT_DIR" && cargo build --release --bin tetra_c)
fi

"$TETRA_C" "$TETRA_SRC" "$GEN_RS"
rustc -O --edition 2021 -A unused "$GEN_RS" -o "$BIN_PATH"

COLS="${COLUMNS:-$(tput cols 2>/dev/null || echo 80)}"
LINES="${LINES:-$(tput lines 2>/dev/null || echo 24)}"
if ! [[ "$COLS" =~ ^[0-9]+$ ]] || [[ "$COLS" -lt 40 ]]; then COLS=80; fi
if ! [[ "$LINES" =~ ^[0-9]+$ ]] || [[ "$LINES" -lt 12 ]]; then LINES=24; fi

DELAY="0.05"
if [[ "$FPS" =~ ^[0-9]+$ ]] && [[ "$FPS" -gt 0 ]]; then
    DELAY="$(awk -v fps="$FPS" 'BEGIN { printf "%.4f", 1.0 / fps }')"
fi

printf '\033[?25l\033[2J'

"$BIN_PATH" | awk -v cols="$COLS" -v rows="$LINES" -v use_color="$USE_COLOR" -v once="$ONCE" -v delay="$DELAY" '
function put_cell(x, y, ch, col_id,    idx) {
    if (x < 0 || x >= w || y < 0 || y >= h) return
    idx = y * w + x
    if (col_id >= cell_col[idx]) {
        cell_ch[idx] = ch
        cell_col[idx] = col_id
    }
}

function draw_line(x0, y0, x1, y1, ch, col_id,    dx, dy, sx, sy, err, e2) {
    dx = x1 - x0; if (dx < 0) dx = -dx
    dy = y1 - y0; if (dy < 0) dy = -dy
    sx = (x0 < x1) ? 1 : -1
    sy = (y0 < y1) ? 1 : -1
    err = dx - dy
    while (1) {
        put_cell(x0, y0, ch, col_id)
        if (x0 == x1 && y0 == y1) break
        e2 = 2 * err
        if (e2 > -dy) { err -= dy; x0 += sx }
        if (e2 < dx)  { err += dx; y0 += sy }
    }
}

function color_wrap(str, col_id) {
    if (!use_color) return str
    if (col_id == 0) return "\033[36m" str "\033[0m"
    if (col_id == 1) return "\033[35m" str "\033[0m"
    if (col_id == 2) return "\033[33m" str "\033[0m"
    return "\033[91m" str "\033[0m"
}

function render_frame(    y, x, idx, line, out, telem, seq, hops, cong, ga_v, ok, status_col) {
    telem = cur_telem + 0
    seq = telem % 16
    hops = int(telem / 16) % 8
    cong = int(telem / 128) % 16
    ga_v = int(telem / 2048) % 8
    ok = int(telem / 16384) % 2
    status_col = (cong >= 5) ? 3 : ((cong >= 3) ? 2 : 0)

    out = "\033[H"
    for (y = 0; y < h; y++) {
        line = ""
        for (x = 0; x < w; x++) {
            idx = y * w + x
            line = line color_wrap(cell_ch[idx], cell_col[idx])
        }
        out = out line "\033[K\n"
    }
    out = out color_wrap(sprintf("RELAY MESH  phase=%d  seq=%d  hops=%d  cong=%d  ga=%d  fold_ok=%d", cur_phase, seq, hops, cong, ga_v, ok), status_col) "\033[K"
    printf "%s\n", out
    fflush("/dev/stdout")
    if (delay > 0) system("sleep " delay)
}

BEGIN {
    h = rows - 2; if (h < 6) h = 6
    w = cols - 2; if (w < 20) w = 20
    state = 0; v_idx = 0
}

/^[0-9]+$/ {
    val = $0 + 0
    if (val >= 144016 && state == 0) {
        cur_phase = int((val - 144016) / 4) % 4
        v_idx = 0
        delete vx; delete vy; delete vcol
        for (i = 0; i < w * h; i++) { cell_ch[i] = " "; cell_col[i] = -1 }
        state = 1; next
    }
    if (state == 1) {
        px = int(val / 200); py = val % 200
        vx[v_idx] = int((px / 199.0) * (w - 1))
        vy[v_idx] = int((py / 199.0) * (h - 1))
        state = 2; next
    }
    if (state == 2) {
        vcol[v_idx] = int(val / 4096) % 4
        v_idx++
        if (v_idx >= 16) state = 3
        next
    }
    if (state == 3) { cur_telem = val; state = 4; next }
    if (state == 4 && val == 9000) {
        for (i = 0; i < 16; i++) {
            for (bit = 1; bit <= 8; bit *= 2) {
                j = (int(i / bit) % 2 == 0) ? (i + bit) : (i - bit)
                if (i < j && j < 16) draw_line(vx[i], vy[i], vx[j], vy[j], "#", vcol[i])
            }
        }
        for (i = 0; i < 16; i++) put_cell(vx[i], vy[i], "@", vcol[i])
        render_frame()
        state = 0
        if (once) exit 0
    }
}
'
