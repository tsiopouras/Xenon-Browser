#!/usr/bin/env python3
"""Draws the supporter pack's app icons into xenon/pages/icons (needs rsvg-convert)."""
import pathlib, subprocess

def grad(a, b, i="g"): return f'<linearGradient id="{i}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>'
def line(d, colour, width, more=""): return f'<path d="{d}" stroke="{colour}" stroke-width="{width}" stroke-linecap="round" fill="none" {more}/>'
def x(a="#fff", b="#fff", thin='stroke-opacity=".55"'): return line("M21 21l22 22", a, 6) + line("M43 21L21 43", b, 2.4, thin)
def tile(fill, inside, defs=""): return f'<defs>{defs}</defs><rect width="64" height="64" rx="18" fill="{fill}"/>{inside}'
pixels = "".join(f'<rect x="{12 + c * 5}" y="{12 + r * 5}" width="5" height="5" fill="{"#fff" if r == c else "#8ef0c0"}"/>' for r in range(8) for c in range(8) if c in (r, 7 - r))
stars = "".join(f'<circle cx="{a}" cy="{b}" r="{r}" fill="#fff" opacity="{o}"/>' for a, b, r, o in [(12, 14, 1, .9), (52, 12, 1.3, .7), (33, 9, .8, .6), (9, 34, .9, .6), (55, 33, .8, .9), (14, 53, 1.2, .7), (33, 56, .8, .8), (51, 52, 1, .6)])
ICONS = {
    "night": tile("#0d0b14", stars + x()),
    "paper": tile("#f6f3ec", x("#17181c", "#17181c")),
    "ocean": tile("url(#g)", '<path d="M0 44c10-6 18 5 32 0s20-6 32 0v2a18 18 0 01-18 18H18A18 18 0 010 46z" fill="#fff" opacity=".18"/>' + x(), grad("#43b7f0", "#0b4fa8")),
    "sunset": tile("url(#g)", '<circle cx="32" cy="38" r="17" fill="#ffd37a" opacity=".55"/>' + x(), grad("#ff8a5c", "#8a2387")),
    "mint": tile("url(#g)", x("#06382f", "#06382f"), grad("#a8f0d4", "#3cc4a0")),
    "rose": tile("url(#g)", x(), grad("#ff9ebb", "#c2255c")),
    "gold": tile("url(#h)", f'<rect x="3" y="3" width="58" height="58" rx="15.5" fill="none" stroke="url(#g)" stroke-width="1.5"/>' + line("M21 21l22 22", "url(#g)", 6) + line("M43 21L21 43", "url(#g)", 2.4), grad("#ffe9a8", "#c08a2b") + grad("#2a2216", "#0f0c07", "h")),
    "neon": tile("#0a0714", "".join(line("M21 21l22 22", "#ff4fd8", w, f'opacity="{o}"') + line("M43 21L21 43", "#35e0ff", w * .7, f'opacity="{o}"') for w, o in [(14, .12), (9, .22), (4, 1)])),
    "pixel": tile("#14261f", pixels),
    "ring": f'<defs>{grad("#A47BF0", "#5A2BB0")}</defs><circle cx="32" cy="32" r="28.5" fill="#fff"/><circle cx="32" cy="32" r="28.5" fill="none" stroke="url(#g)" stroke-width="5"/>' + line("M22 22l20 20", "url(#g)", 6) + line("M42 22L22 42", "#5A2BB0", 2.4, 'stroke-opacity=".6"'),
    "ribbon": tile("#efe9ff", line("M20 20l24 24", "url(#g)", 11) + line("M44 20L20 44", "url(#h)", 11, 'opacity=".88"'), grad("#7c4df0", "#5A2BB0") + grad("#ff8ac2", "#f0567a", "h")),
    "planet": tile("url(#h)", stars + '<circle cx="32" cy="32" r="15" fill="url(#g)"/><ellipse cx="32" cy="32" rx="25" ry="7" transform="rotate(45 32 32)" fill="none" stroke="#fff" stroke-width="3"/><path d="M42.600 21.400L21.400 42.600" stroke="#fff" stroke-opacity=".55" stroke-width="2.4" stroke-linecap="round"/>', grad("#c9a6ff", "#6a35c9") + grad("#1d1440", "#090613", "h")),
}
out = pathlib.Path(__file__).parent.parent / "xenon/pages/icons"
for name, body in ICONS.items():
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{body}</svg>'
    subprocess.run(["rsvg-convert", "-w", "256", "-h", "256", "-o", out / f"{name}.png"], input=svg.encode(), check=True)
