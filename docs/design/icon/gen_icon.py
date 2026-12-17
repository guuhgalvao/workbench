"""Generates the Workbench icon and mark SVGs from the geometry measured on
the approved logo ('Geometric W Cube on Gradient.png', 1254 px).

Usage: python -I gen_icon.py <output folder>"""
import math
import os
import sys

OUT = sys.argv[1]

# ---------------------------------------------------------------- geometry
# PNG coordinates, symmetric around CX.
CX = 627.5
K1 = 0.54   # slope of the top faces (about 28 degrees)
K2 = 0.675  # slope of the lower strokes of the W (about 34 degrees)

XO = CX - 331.5      # outer side of the pillars
XI = CX - 176.5      # inner side of the pillars
TOP_Y = 452.0        # pillar top, outer corner
OUT_BOTTOM = 776.0   # pillar outer side, lower end
V_TOP = 625.0        # centre notch of the W (top)
V1X = CX - 152.5     # bottom vertex of the W (left)
V1Y = 900.0

pill_top_in = TOP_Y + K1 * (XI - XO)            # 536.5
pill_bot_in = OUT_BOTTOM + K2 * (XI - XO)       # 881.6
v_meet = V_TOP + K2 * (CX - XI)                 # 744
v_bottom = V1Y - K2 * (CX - V1X)                # 795

RHOMBUS = [(CX, 264.5), (CX + 284.0, 417.5), (CX, 571.0), (CX - 284.0, 417.5)]
LEFT_PILLAR = [(XO, TOP_Y), (XI, pill_top_in), (XI, pill_bot_in), (XO, OUT_BOTTOM)]
LEFT_FACE = [(XI, v_meet), (CX, V_TOP), (CX, v_bottom), (V1X, V1Y), (XI, pill_bot_in)]


def mirror(pts):
    return [(2 * CX - x, y) for x, y in reversed(pts)]


RIGHT_PILLAR = mirror(LEFT_PILLAR)
RIGHT_FACE = mirror(LEFT_FACE)

# Corner radii (PNG px) per vertex; 0 = sharp (faces that touch).
R_RHOMBUS = [22, 22, 22, 22]
R_LEFT_PILLAR = [22, 8, 0, 34]
R_LEFT_FACE = [0, 12, 0, 20, 0]
R_RIGHT_PILLAR = list(reversed(R_LEFT_PILLAR))
R_RIGHT_FACE = list(reversed(R_LEFT_FACE))

# Background tile in PNG coordinates (measured: 92..1162 x 87..1166).
TILE_CX, TILE_CY, TILE = 627.5, 626.5, 1070.0


def rounded_path(pts, radii, tf):
    """Closed path with quadratic-rounded corners; tf maps PNG -> SVG."""
    n = len(pts)
    segs = []
    for i in range(n):
        p = pts[i]
        a = pts[i - 1]
        b = pts[(i + 1) % n]
        r = radii[i]
        if r <= 0:
            segs.append(("P", p))
            continue
        def toward(q):
            dx, dy = q[0] - p[0], q[1] - p[1]
            d = math.hypot(dx, dy)
            rr = min(r, d / 2.2)
            return (p[0] + dx / d * rr, p[1] + dy / d * rr)
        segs.append(("Q", toward(a), p, toward(b)))
    out = []
    for i, s in enumerate(segs):
        if s[0] == "P":
            x, y = tf(s[1])
            out.append(f"{'M' if i == 0 else 'L'}{x:.1f} {y:.1f}")
        else:
            (x1, y1), (cx, cy), (x2, y2) = tf(s[1]), tf(s[2]), tf(s[3])
            out.append(f"{'M' if i == 0 else 'L'}{x1:.1f} {y1:.1f}Q{cx:.1f} {cy:.1f} {x2:.1f} {y2:.1f}")
    return "".join(out) + "Z"


def transform(tile_px, tile_origin, glyph_scale=1.0, glyph_dy=0.0):
    """PNG -> SVG: the tile maps to a square of `tile_px` at `tile_origin`;
    the glyph can be scaled around the tile centre."""
    s = tile_px / TILE
    c = tile_origin + tile_px / 2

    def tf(p):
        x, y = p
        return (c + (x - TILE_CX) * s * glyph_scale,
                c + (y - TILE_CY) * s * glyph_scale + glyph_dy)
    return tf


GRADIENT = """    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#0080FF"/>
      <stop offset="0.15" stop-color="#0869FC"/>
      <stop offset="0.5" stop-color="#3B32FC"/>
      <stop offset="0.85" stop-color="#7E17FB"/>
      <stop offset="1" stop-color="#8A0FFC"/>
    </linearGradient>"""


def faces(tf, colors):
    parts = [
        (LEFT_PILLAR, R_LEFT_PILLAR, colors["left"]),
        (RIGHT_PILLAR, R_RIGHT_PILLAR, colors["right"]),
        (LEFT_FACE, R_LEFT_FACE, colors["low_left"]),
        (RIGHT_FACE, R_RIGHT_FACE, colors["low_right"]),
        (RHOMBUS, R_RHOMBUS, colors["top"]),
    ]
    return "\n".join(
        f'  <path d="{rounded_path(p, r, tf)}" fill="{c}" stroke="{c}" stroke-width="3.5" stroke-linejoin="round"/>' for p, r, c in parts
    )


FLAT = {
    "top": "#FFFFFF",
    "left": "#FFFFFF",
    "right": "#DEE0E8",
    "low_left": "#E5E6EE",
    "low_right": "#D2D5DD",
}


def icon(name, tile_px, origin, rx, glyph_scale, title):
    tf = transform(tile_px, origin, glyph_scale)
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <!-- {title}. Generated from the geometry of 'Geometric W Cube on Gradient.png'. -->
  <defs>
{GRADIENT}
  </defs>
  <rect x="{origin}" y="{origin}" width="{tile_px}" height="{tile_px}" rx="{rx}" fill="url(#bg)"/>
{faces(tf, FLAT)}
</svg>
"""
    with open(os.path.join(OUT, name), "w", encoding="utf-8", newline="\n") as f:
        f.write(svg)


def mark_tf():
    tile = 1485.0
    return transform(tile, 512 - tile / 2, 1.0, (TILE_CY - 580.0) * tile / TILE)


def write(name, body, comment, defs=""):
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <!-- {comment} -->
  <defs>
{defs}
  </defs>
{body}
</svg>
"""
    with open(os.path.join(OUT, name), "w", encoding="utf-8", newline="\n") as f:
        f.write(svg)


def mark_brand(name):
    """(A) The brand gradient of the icon across the whole W (one gradient
    in user space, so the faces continue each other), with the faces
    shaded by a white veil: the top is the lightest, the right side the
    darkest."""
    tf = mark_tf()
    defs = """    <linearGradient id="brand" gradientUnits="userSpaceOnUse" x1="150" y1="90" x2="874" y2="934">
      <stop offset="0" stop-color="#0A8BFF"/>
      <stop offset="0.45" stop-color="#3B3BFC"/>
      <stop offset="1" stop-color="#8A12FC"/>
    </linearGradient>"""
    veil = {"top": 0.55, "left": 0.32, "low_left": 0.18, "low_right": 0.06, "right": 0.0}
    parts = [
        (LEFT_PILLAR, R_LEFT_PILLAR, "left"),
        (RIGHT_PILLAR, R_RIGHT_PILLAR, "right"),
        (LEFT_FACE, R_LEFT_FACE, "low_left"),
        (RIGHT_FACE, R_RIGHT_FACE, "low_right"),
        (RHOMBUS, R_RHOMBUS, "top"),
    ]
    out = []
    for p, r, key in parts:
        d = rounded_path(p, r, tf)
        out.append(f'  <path d="{d}" fill="url(#brand)" stroke="url(#brand)" stroke-width="3.5" stroke-linejoin="round"/>')
        if veil[key]:
            out.append(f'  <path d="{d}" fill="#FFFFFF" fill-opacity="{veil[key]}" stroke="#FFFFFF" stroke-opacity="{veil[key]}" stroke-width="3.5" stroke-linejoin="round"/>')
    write(name, "\n".join(out), "Workbench mark: the W cube in the brand gradient, faces shaded with white. Used inside the app, in both themes.", defs)


os.makedirs(OUT, exist_ok=True)
# App icon: tile 960/1024 (same margin as the phase 4 icon), radius 22%.
icon("workbench-icon.svg", 960, 32, 211, 1.0, "Workbench icon")
# Small sizes (16-32 px): full-bleed tile and a bigger glyph.
icon("workbench-icon-small.svg", 1024, 0, 225, 1.16, "Workbench icon for 16-32 px")
# The mark inside the app (both themes), approved on 2026-11-19.
mark_brand("workbench-mark.svg")
print("ok")
