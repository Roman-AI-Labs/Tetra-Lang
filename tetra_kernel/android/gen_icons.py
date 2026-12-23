#!/usr/bin/env python3
"""Generate TetraKernel claw-T icons at Android mipmap resolutions."""
import struct, zlib, os, math

def create_png(width, height, pixels):
    def chunk(chunk_type, data):
        c = chunk_type + data
        crc = struct.pack(">I", zlib.crc32(c) & 0xffffffff)
        return struct.pack(">I", len(data)) + c + crc
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    raw = b""
    for y in range(height):
        raw += b"\x00"
        for x in range(width):
            idx = (y * width + x) * 4
            raw += bytes(pixels[idx:idx+4])
    compressed = zlib.compress(raw)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) +
            chunk(b"IDAT", compressed) + chunk(b"IEND", b""))

def render_claw_t(size):
    pixels = [0] * (size * size * 4)
    def set_px(x, y, r, g, b, a=255):
        if 0 <= x < size and 0 <= y < size:
            idx = (y * size + x) * 4
            pixels[idx] = r & 0xff
            pixels[idx+1] = g & 0xff
            pixels[idx+2] = b & 0xff
            pixels[idx+3] = a & 0xff
    def draw_line(x0, y0, x1, y1, r, g, b, a=255, t=2):
        dx, dy = abs(x1-x0), -abs(y1-y0)
        sx = 1 if x0 < x1 else -1
        sy = 1 if y0 < y1 else -1
        err = dx + dy
        x, y = x0, y0
        while True:
            for th in range(-t//2, t//2+1):
                for tv in range(-t//2, t//2+1):
                    set_px(x+th, y+tv, r, g, b, a)
            if x == x1 and y == y1:
                break
            e2 = 2*err
            if e2 >= dy:
                err += dy; x += sx
            if e2 <= dx:
                err += dx; y += sy
    def fill_circle(cx, cy, rad, r, g, b, a):
        for dy in range(-rad, rad+1):
            for dx in range(-rad, rad+1):
                if dx*dx + dy*dy <= rad*rad:
                    set_px(cx+dx, cy+dy, r, g, b, a)
    cx, cy = size//2, size//2
    gs = lambda v: max(1, int(v * size / 64))
    t = max(1, gs(2))
    fill_circle(cx, cy, gs(18), 0, 210, 102, 40)
    gr = (0, 210, 102)
    dg = (0, 153, 77)
    wh = (255, 255, 255)
    for deg in range(0, 360, 3):
        rad = math.radians(deg)
        ri, ro = gs(14), gs(22)
        col = gr if deg < 180 else dg
        x1 = int(cx + ri * math.cos(rad))
        y1 = int(cy + ri * math.sin(rad))
        x2 = int(cx + ro * math.cos(rad))
        y2 = int(cy + ro * math.sin(rad))
        draw_line(x1, y1, x2, y2, *col, t=t)
    bar_y = cy - gs(4)
    draw_line(cx - gs(10), bar_y, cx + gs(10), bar_y, *wh, t=gs(3))
    draw_line(cx, cy - gs(14), cx, cy + gs(10), *wh, t=gs(3))
    for angle in [45, 135, 225, 315]:
        rad = math.radians(angle)
        tx = int(cx + gs(24) * math.cos(rad))
        ty = int(cy + gs(24) * math.sin(rad))
        fill_circle(tx, ty, gs(2), *gr, 230)
    return pixels

def main():
    sizes = {"mipmap-mdpi": 48, "mipmap-hdpi": 72, "mipmap-xhdpi": 96,
             "mipmap-xxhdpi": 144, "mipmap-xxxhdpi": 192}
    base = os.path.join(os.path.dirname(os.path.abspath(__file__)), "app/src/main/res")
    for d, px in sizes.items():
        out = os.path.join(base, d)
        os.makedirs(out, exist_ok=True)
        pix = render_claw_t(px)
        png = create_png(px, px, pix)
        for name in ["ic_tetrakernel", "ic_tetrakernel_round"]:
            p = os.path.join(out, f"{name}.png")
            with open(p, "wb") as f:
                f.write(png)
            print(f"  {p} ({px}x{px})")
    print("Done.")

if __name__ == "__main__":
    main()
