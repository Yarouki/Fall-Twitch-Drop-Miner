import math, sys
out = sys.argv[1]
SW = 11            # outline weight on the 512 grid; rib and veins are thinner
CX, CY = 262, 330  # where the leaf sits
SCALE = 176
TILT = math.radians(66)   # leaf on its side, tip to the upper right
SQUASH = 1.0              # length is not foreshortened; the turn is around the midrib (see width)

def bez(p0, p1, p2, p3, t):
    u = 1 - t
    return tuple(u**3*a + 3*u*u*t*b + 3*u*t*t*c + t**3*d for a, b, c, d in zip(p0, p1, p2, p3))

# midrib in leaf space, base (t=0) to tip (t=1); an S-bend as if the wind pushes the tip
M0, M1, M2, M3 = (0.0, 1.0), (0.22, 0.35), (-0.30, -0.45), (0.05, -1.12)
def mid(t): return bez(M0, M1, M2, M3, t)
def tangent(t):
    a, b = mid(max(0, t - 1e-3)), mid(min(1, t + 1e-3))
    dx, dy = b[0] - a[0], b[1] - a[1]
    n = math.hypot(dx, dy)
    return dx / n, dy / n
def width(t, side):
    # fuller near the base, pointed tip; the two halves differ like a real leaf
    w = math.sin(math.pi * t ** 0.85) ** 0.9
    # three-quarter view: the leaf is turned around its midrib, so the near half
    # keeps most of its width and the far half (with its veins) looks narrower
    return w * (0.64 * 0.94 if side > 0 else 0.56 * 0.58)

def to_canvas(x, y):
    y *= SQUASH
    xr = x * math.cos(TILT) - y * math.sin(TILT)
    yr = x * math.sin(TILT) + y * math.cos(TILT)
    return CX + xr * SCALE, CY + yr * SCALE

def edge(side, n=90):
    pts = []
    for i in range(n + 1):
        t = i / n
        mx, my = mid(t)
        tx, ty = tangent(t)
        nx, ny = -ty * side, tx * side
        w = width(t, side)
        pts.append((mx + nx * w, my + ny * w))
    return pts

def poly(points, closed=False):
    c = [to_canvas(*p) for p in points]
    d = "M" + " L".join(f"{x:.1f},{y:.1f}" for x, y in c)
    return d + (" Z" if closed else "")

outline = edge(+1)[6:] + list(reversed(edge(-1)))[1:]
rib = [mid(i / 60) for i in range(61)]
stem = [(0.0 + 0.06 * s * s, 1.0 + 0.32 * s) for s in [i / 12 for i in range(13)]]

veins = []
for i, t in enumerate([0.24, 0.42, 0.60, 0.76]):
    for side in (+1, -1):
        tt = t + (0.05 if side < 0 else 0.0)   # alternate, not mirrored
        if tt > 0.86:
            continue
        mx, my = mid(tt)
        tx, ty = tangent(tt)
        nx, ny = -ty * side, tx * side
        reach = width(tt, side) * (0.70 - 0.08 * i)
        # vein leaves the rib, curves toward the tip
        pts = []
        for k in range(16):
            s = k / 15
            along = 0.95 * reach * s ** 1.6
            out_ = reach * s
            pts.append((mx + nx * out_ + tx * along, my + ny * out_ + ty * along))
        veins.append(pts)

# vertical air lines above the leaf, uneven like gusts
# wind lines trail straight up from just above the leaf's top edge, spread over its width
canvas_outline = [to_canvas(*q) for q in outline]
xs = [x for x, _ in canvas_outline]
left, right = min(xs), max(xs)
GAP = 26
air = []
for frac, length in [(0.26, 92), (0.48, 150), (0.70, 118)]:
    x = left + (right - left) * frac
    top = min(y for px, y in canvas_outline if abs(px - x) < 6)
    bottom = top - GAP
    air.append((round(x), round(bottom - length), round(bottom)))
# each wind line fades out at its top end; one gradient per line because a
# zero-width line has no bounding box for a shared gradient to stretch over
air_defs = "".join(
    f'<linearGradient id="air{i}" gradientUnits="userSpaceOnUse" x1="0" y1="{a}" x2="0" y2="{b}">'
    f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="0"/>'
    f'<stop offset="1" stop-color="#FFFFFF" stop-opacity="0.9"/></linearGradient>'
    for i, (x, a, b) in enumerate(air))
air_d = "".join(f'<path d="M{x},{a} L{x},{b}" stroke="url(#air{i})"/>' for i, (x, a, b) in enumerate(air))

outline_d = poly(outline)
rib_d = poly(rib)
stem_d = poly(stem)
vein_d = ''.join(f'<path d="{poly(v)}"/>' for v in veins)
svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <defs>{air_defs}</defs>
  <g fill="none" stroke="#FFFFFF" stroke-linecap="round" stroke-linejoin="round">
    <path d="{outline_d}" stroke-width="{SW}"/>
    <path d="{stem_d}" stroke-width="{SW}"/>
    <path d="{rib_d}" stroke-width="{SW*0.8:.1f}"/>
    <g stroke-width="{SW*0.6:.1f}">{vein_d}</g>
    <g stroke-width="{SW*0.42:.1f}">{air_d}</g>
  </g>
</svg>
'''
open(out, "w").write(svg)
