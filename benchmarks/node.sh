#!/usr/bin/env bash
# node.sh — 4D Tesseract Node runner (Linux + Android/Termux).
#
# Compiles benchmarks/tetra/tesseract_node.tetra with the repo's Tetra compiler
# (tetra_c) and renders its structured stdout frame data into an ANSI/Braille/
# ASCII terminal frame.
#
# ALL 4D geometry, XW/ZW/YW + XY/XZ rotations, geometric-algebra rotors,
# perspective projection, and node phase/state ticks run INSIDE Tetra. This
# script only maps the emitted node_screen[200] coordinates into terminal
# cells and draws edges + a telemetry caption; it performs no 4D math.
#
# Usage: node.sh [--fps N] [--braille] [--ascii] [--no-color] [--once] [--help]
set -u
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." 2>/dev/null && pwd)"
TETRA_SRC="$SCRIPT_DIR/tetra/tesseract_node.tetra"

FPS=15; RENDER="ascii"; COLOR=1; ONCE=0
usage(){ cat <<'EOF'
node.sh — 4D Tesseract Node runner (Linux + Android/Termux)
  --fps N     target frames/sec (default 15)
  --braille   render with Braille sub-cell dots
  --ascii     render with plain ASCII/ANSI blocks (default)
  --no-color  disable ANSI colors (also honors NO_COLOR)
  --once      render exactly one frame and exit (smoke test)
  --help      show this help
All 4D rotation/projection/node-state math runs inside the Tetra program.
EOF
}
while [ $# -gt 0 ]; do
  case "$1" in
    --fps) FPS="${2:-15}"; shift 2;; --fps=*) FPS="${1#*=}"; shift;;
    --braille) RENDER="braille"; shift;; --ascii) RENDER="ascii"; shift;;
    --no-color) COLOR=0; shift;; --once) ONCE=1; shift;;
    --help|-h) usage; exit 0;;
    *) echo "node.sh: unknown option '$1' (try --help)" >&2; exit 2;;
  esac
done
[ -n "${NO_COLOR:-}" ] && COLOR=0

# Terminal size with safe fallbacks.
term_cols(){ tput cols 2>/dev/null || echo "${COLUMNS:-80}"; }
term_lines(){ tput lines 2>/dev/null || echo "${LINES:-24}"; }
COLS="$(term_cols)"; LINES="$(term_lines)"
case "$COLS" in (*[!0-9]*|'') COLS=80;; esac
case "$LINES" in (*[!0-9]*|'') LINES=24;; esac
[ "$COLS" -lt 20 ] && COLS=20; [ "$LINES" -lt 8 ] && LINES=8
GRID_W=$((COLS))
if [ "$RENDER" = "braille" ]; then GRID_H=$(( (LINES-1)*4 )); else GRID_H=$((LINES-1)); fi

# Cursor/echo hygiene with a TRAP (restores on exit / Ctrl+C).
cleanup(){
  printf '\033[0m' 2>/dev/null || true
  printf '\033[?25h' 2>/dev/null || true
  stty echo 2>/dev/null || true
  [ -n "${_TMPDIR:-}" ] && [ -d "$_TMPDIR" ] && rm -rf "$_TMPDIR" 2>/dev/null
  return 0
}
trap cleanup EXIT INT TERM HUP
printf '\033[?25l' 2>/dev/null || true
stty -echo 2>/dev/null || true
_TMPDIR="$(mktemp -d 2>/dev/null || echo "${TMPDIR:-/tmp}/tnode.$$")"; mkdir -p "$_TMPDIR" 2>/dev/null || true

# Locate or build the Tetra compiler.
find_tetra_c(){
  for c in "$PROJECT_DIR/target/release/tetra_c" "$PROJECT_DIR/target/debug/tetra_c" \
           "$PROJECT_DIR/target/release/tetra" "$PROJECT_DIR/target/debug/tetra"; do
    [ -x "$c" ] && { echo "$c"; return 0; }
  done
  return 1
}
err(){ printf 'node.sh: %s\n' "$*" >&2; }
TETRA_C="$(find_tetra_c || true)"
if [ -z "$TETRA_C" ] && command -v cargo >/dev/null 2>&1; then
  err "tetra_c not found; building (cargo build --release --bin tetra_c)..."
  (cd "$PROJECT_DIR" && cargo build --release --bin tetra_c >/dev/null 2>&1)
  TETRA_C="$(find_tetra_c || true)"
fi
[ -n "$TETRA_C" ] || { err "could not locate or build tetra_c"; exit 1; }
[ -f "$TETRA_SRC" ] || { err "missing Tetra source: $TETRA_SRC"; exit 1; }

# Compile Tetra -> Rust -> native binary.
GEN_RS="$_TMPDIR/tesseract_node.rs"
"$TETRA_C" "$TETRA_SRC" "$GEN_RS" >/dev/null 2>"$_TMPDIR/tetra_c.err" \
  || { err "tetra_c failed:"; sed 's/^/  /' "$_TMPDIR/tetra_c.err" >&2; exit 1; }
BIN="$_TMPDIR/tesseract_node"
build_bin(){
  if command -v rustc >/dev/null 2>&1; then
    rustc -O --edition 2021 -A unused -A unused_parens "$GEN_RS" -o "$BIN" >/dev/null 2>"$_TMPDIR/rustc.err" \
      && return 0
    sed 's/^/  /' "$_TMPDIR/rustc.err" >&2; return 1
  fi
  if command -v cargo >/dev/null 2>&1; then
    local cr="$_TMPDIR/crate"; mkdir -p "$cr/src"
    printf '[package]\nname="tesseract_node"\nversion="0.1.0"\nedition="2021"\n[profile.release]\nopt-level=3\n' >"$cr/Cargo.toml"
    cp "$GEN_RS" "$cr/src/main.rs"
    (cd "$cr" && cargo build --release >/dev/null 2>"$_TMPDIR/cargo.err") || { sed 's/^/  /' "$_TMPDIR/cargo.err" >&2; return 1; }
    cp "$cr/target/release/tesseract_node" "$BIN" 2>/dev/null && return 0
  fi
  return 1
}
build_bin || { err "could not compile generated Rust (need rustc or cargo; Termux: pkg install rust)"; exit 1; }

# AWK renderer: maps node_screen[200] coords -> terminal cells. No 4D math here.
cat > "$_TMPDIR/render.awk" <<'AWKEOF'
BEGIN{
  SPAN=200; ONCEV=(once=="1"); COLORM=(color=="1"); BRAILLE=(render=="braille")
  GW=gridw+0; GH=gridh+0; if(GW<8)GW=8; if(GH<4)GH=4
  delay=(fps+0>0)?1.0/fps:0
  ne=0
  for(a=0;a<16;a++) for(ax=1;ax<=8;ax*=2) if(int(a/ax)%2==0){ b=a+ax; if(b>a){ea[ne]=a;eb[ne]=b;ne++} }
  if(COLORM){ acol[0]="\033[38;5;45m"; acol[1]="\033[38;5;39m"; acol[2]="\033[38;5;208m"; acol[3]="\033[38;5;201m"; arst="\033[0m"; acw="\033[37m"; acd="\033[2m" }
  else { for(i=0;i<4;i++) acol[i]=""; arst=""; acw=""; acd="" }
  BLOCK="\xe2\x96\x88"
  db[0,0]=1; db[0,1]=2; db[0,2]=4; db[0,3]=64
  db[1,0]=8; db[1,1]=16; db[1,2]=32; db[1,3]=128
  inframe=0; vcount=0; expectt=""
}
function cmap(n,hi,   r){ r=int((n+0.0)*(hi+1)/SPAN); if(r<0)r=0; if(r>hi)r=hi; return r }
function setp(gx,gy,c){ if(gx>=0&&gx<GW&&gy>=0&&gy<GH) cell[gx,gy]=c }
function line(x0,y0,x1,y1,c,   gx0,gy0,gx1,gy1,dx,dy,sx,sy,er,e2){
  gx0=cmap(x0,GW-1);gy0=cmap(y0,GH-1);gx1=cmap(x1,GW-1);gy1=cmap(y1,GH-1)
  dx=gx1-gx0; if(dx<0)dx=-dx; dy=gy1-gy0; if(dy<0)dy=-dy
  sx=(gx0<gx1)?1:-1; sy=(gy0<gy1)?1:-1; er=dx-dy
  while(1){ setp(gx0,gy0,c); if(gx0==gx1&&gy0==gy1)break; e2=2*er; if(e2>-dy){er-=dy;gx0+=sx} if(e2<dx){er+=dx;gy0+=sy} }
}
function bset(gx,gy){ if(gx>=0&&gx<GW&&gy>=0&&gy<GH){ cx=int(gx/2); cy=int(gy/4); k=cx","cy; br[k]=bor(br[k], db[(gx%2),(gy%4)]) } }
function bline(x0,y0,x1,y1,   gx0,gy0,gx1,gy1,dx,dy,sx,sy,er,e2){
  gx0=cmap(x0,GW-1);gy0=cmap(y0,GH-1);gx1=cmap(x1,GW-1);gy1=cmap(y1,GH-1)
  dx=gx1-gx0; if(dx<0)dx=-dx; dy=gy1-gy0; if(dy<0)dy=-dy
  sx=(gx0<gx1)?1:-1; sy=(gy0<gy1)?1:-1; er=dx-dy
  while(1){ bset(gx0,gy0); if(gx0==gx1&&gy0==gy1)break; e2=2*er; if(e2>-dy){er-=dy;gx0+=sx} if(e2<dx){er+=dx;gy0+=sy} }
}
function bor(x,y){ return x+0 + (y+0) }   # each braille dot is a distinct power of two, so OR == sum (mawk-safe)
function flush(   out,cx,cy,xx,yy,k,c,stat,cw,ch,i){
  out=""
  if(BRAILLE){
    for(e=0;e<ne;e++) bline(sx[ea[e]],sy[ea[e]],sx[eb[e]],sy[eb[e]])
    cw=int((GW+1)/2); ch=int((GH+3)/4)
    for(cy=0;cy<ch;cy++){ for(cx=0;cx<cw;cx++){ k=cx","cy; out=out ((k in br)?sprintf("%c",0x2800+br[k]):" ") } out=out"\n" }
  } else {
    for(yy=0;yy<GH;yy++) for(xx=0;xx<GW;xx++) cell[xx,yy]=-1
    for(e=0;e<ne;e++) line(sx[ea[e]],sy[ea[e]],sx[eb[e]],sy[eb[e]],col[ea[e]])
    for(i=0;i<16;i++) setp(cmap(sx[i],GW-1),cmap(sy[i],GH-1),(col[i]+1)%4)
    for(yy=0;yy<GH;yy++){ for(xx=0;xx<GW;xx++){ c=cell[xx,yy]; out=out (c<0?" ":(COLORM?acol[c%4] BLOCK:"#")) } if(COLORM)out=out arst; out=out"\n" }
  }
  stat=sprintf(" tesseract phase=%d tick=%d cycles=%d hops=%d entropy=%d cong=%d | 16v/32e",fphase,ftick,tcycles,thops,tentropy,tcong)
  printf "\033[H"; printf "%s",out; printf "%s%s%s\n",acw,acd,stat; if(COLORM)printf "%s",arst; fflush()
  if(delay>0) system("sleep " delay)
}
{ v=$1+0 }
v>=144016 && inframe==0 { inframe=1; vcount=0; expectt=""; zr=""; fphase=int((v-144016)/4)%4; ftick=(v-144016)%4; delete br; delete cell; next }
inframe && vcount<16 && zr=="" { sx[vcount]=int(v/SPAN); sy[vcount]=v%SPAN; zr="z"; next }
inframe && vcount<16 && zr=="z" { col[vcount]=int(v/4096)%4; zr=""; vcount++; next }
inframe && vcount==16 && expectt=="" {
  tet=v; expectt="x"
  tcycles=tet%16; thops=tdiv(tet,16)%8; tentropy=tdiv(tet,128)%16; tcong=tdiv(tet,2048)%8
  next
}
inframe && v==9000 && expectt=="x" { flush(); inframe=0; expectt=""; zr=""; if(ONCEV) exit; next }
function tdiv(a,b){ return int(a/b) }
AWKEOF

if ! command -v awk >/dev/null 2>&1; then
  err "awk required to render (Termux: pkg install gawk). Raw first frame:"
  "$BIN" | head -n 35; exit 0
fi
printf '\033[2J' 2>/dev/null || true
"$BIN" | awk -v fps="$FPS" -v render="$RENDER" -v color="$COLOR" -v once="$ONCE" \
  -v gridw="$GRID_W" -v gridh="$GRID_H" -f "$_TMPDIR/render.awk"
exit 0
