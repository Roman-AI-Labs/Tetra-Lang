#!/usr/bin/env python3
"""Generate the TetraMesh × TetraKernel application icon.

Produces a 512x512 PNG suitable for the desktop launcher and Tauri bundle.
Uses only Pillow (available on this host); no network access.

Usage:
    python3 scripts/generate_tetramesh_icon.py [output.png]
"""
from __future__ import annotations

import math
import sys
from pathlib import Path

try:
    from PIL import Image, ImageDraw, ImageFilter
except ImportError as exc:  # pragma: no cover
    raise SystemExit(f"Pillow is required to generate the icon: {exc}") from exc

SIZE = 1024  # supersampled canvas, downsampled to 512 for crisp edges
OUT_SIZE = 512


def lerp(a: int, b: int, t: float) -> int:
    return int(round(a + (b - a) * t))


def vertical_gradient(size: int, top: tuple[int, int, int], bottom: tuple[int, int, int]) -> Image.Image:
    img = Image.new("RGB", (size, size))
    px = img.load()
    for y in range(size):
        t = y / (size - 1)
        color = (lerp(top[0], bottom[0], t), lerp(top[1], bottom[1], t), lerp(top[2], bottom[2], t))
        for x in range(size):
            px[x, y] = color
    return img


def rounded_mask(size: int, radius: int) -> Image.Image:
    mask = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(mask)
    d.rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=255)
    return mask


def draw_icon() -> Image.Image:
    # Background: deep TetraKernel navy with a subtle green undertone.
    bg = vertical_gradient(SIZE, (8, 11, 18), (10, 24, 20)).convert("RGBA")
    # Soft green glow behind the tetrahedron.
    glow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((SIZE * 0.18, SIZE * 0.16, SIZE * 0.82, SIZE * 0.80), fill=(0, 210, 102, 95))
    glow = glow.filter(ImageFilter.GaussianBlur(SIZE * 0.12))
    bg = Image.alpha_composite(bg, glow)

    # Tetrahedron geometry (projection: top, bottom-left, bottom-right, center).
    top = (SIZE * 0.50, SIZE * 0.17)
    left = (SIZE * 0.22, SIZE * 0.77)
    right = (SIZE * 0.78, SIZE * 0.77)
    center = (SIZE * 0.50, SIZE * 0.50)

    edges = [
        (top, left),
        (top, right),
        (left, right),
        (top, center),
        (left, center),
        (right, center),
    ]

    # Glowing edge layer.
    edge_glow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    ed = ImageDraw.Draw(edge_glow)
    for a, b in edges:
        ed.line((a, b), fill=(0, 210, 102, 170), width=int(SIZE * 0.030))
    edge_glow = edge_glow.filter(ImageFilter.GaussianBlur(SIZE * 0.018))
    bg = Image.alpha_composite(bg, edge_glow)

    # Crisp edges.
    crisp = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    cd = ImageDraw.Draw(crisp)
    for a, b in edges:
        cd.line((a, b), fill=(0, 230, 115, 255), width=int(SIZE * 0.016))
    # Secondary mesh edges (midpoints to center) in cyan for the "Mesh" motif.
    midpoints = [
        ((top[0] + left[0]) / 2, (top[1] + left[1]) / 2),
        ((top[0] + right[0]) / 2, (top[1] + right[1]) / 2),
        ((left[0] + right[0]) / 2, (left[1] + right[1]) / 2),
    ]
    for m in midpoints:
        cd.line((m, center), fill=(56, 189, 248, 150), width=int(SIZE * 0.006))

    # Outer orbital ring (kernel/mesh orbit) with small nodes.
    ring_r = SIZE * 0.405
    cx, cy = SIZE / 2, SIZE / 2
    for deg in range(0, 360, 2):
        # Dashed orbital arc.
        if (deg // 2) % 6 in (0, 1, 2, 3):
            rad = math.radians(deg)
            x = cx + ring_r * math.cos(rad)
            y = cy + ring_r * math.sin(rad)
            cd.ellipse((x - 3, y - 3, x + 3, y + 3), fill=(0, 210, 102, 120))
    for deg in (25, 115, 205, 295):
        rad = math.radians(deg)
        x = cx + ring_r * math.cos(rad)
        y = cy + ring_r * math.sin(rad)
        cd.ellipse((x - 13, y - 13, x + 13, y + 13), fill=(56, 189, 248, 235), outline=(8, 11, 18, 255), width=4)

    # Nodes: vertices and center.
    def node(pt: tuple[float, float], radius: float, fill: tuple[int, int, int, int], outline=(8, 11, 18, 255)):
        x, y = pt
        cd.ellipse((x - radius, y - radius, x + radius, y + radius), fill=fill, outline=outline, width=int(SIZE * 0.008))

    node(top, SIZE * 0.040, (234, 255, 244, 255))
    node(left, SIZE * 0.040, (234, 255, 244, 255))
    node(right, SIZE * 0.040, (234, 255, 244, 255))
    node(center, SIZE * 0.048, (56, 189, 248, 255))
    for m in midpoints:
        node(m, SIZE * 0.016, (0, 210, 102, 255))

    # Small inner white highlight in center node.
    cd.ellipse(
        (center[0] - SIZE * 0.014, center[1] - SIZE * 0.014, center[0] + SIZE * 0.014, center[1] + SIZE * 0.014),
        fill=(240, 255, 250, 255),
    )

    bg = Image.alpha_composite(bg, crisp)

    # Rounded-square mask and subtle inner border.
    mask = rounded_mask(SIZE, int(SIZE * 0.18))
    out = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    out.paste(bg, (0, 0), mask)

    border = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    bd = ImageDraw.Draw(border)
    bd.rounded_rectangle(
        (4, 4, SIZE - 5, SIZE - 5),
        radius=int(SIZE * 0.18),
        outline=(31, 111, 74, 255),
        width=int(SIZE * 0.010),
    )
    out = Image.alpha_composite(out, border)
    return out.resize((OUT_SIZE, OUT_SIZE), Image.LANCZOS)


def main() -> int:
    out_path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("desktop/src-tauri/icons/icon.png")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    icon = draw_icon()
    icon.save(out_path, format="PNG")
    print(f"wrote {out_path} ({icon.size[0]}x{icon.size[1]})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
