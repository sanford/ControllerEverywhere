#!/usr/bin/env python3
"""Draws the controller and what each part does, in docs/images.

Keep it matching `does` in crates/core/src/lib.rs, `BUTTONS` in
crates/app/src/settings.rs and the table in README.md.
"""
import pathlib

OUT = pathlib.Path(__file__).parent.parent / "docs/images"
CORAL = "#FF6B4A"
LEFT, RIGHT = 262, 918  # where the labels at each side begin

BODY = ("M600 232 H470 C410 232 372 262 354 322 C330 402 306 492 306 556 C306 616 344 640 384 632 "
        "C432 622 452 560 494 526 C510 514 528 510 550 510 H600")

# Name, what it does, the line's points from the part to its label.
SIDES = [
    ("Left trigger", "Slow the pointer", [(400, 168), (374, 142), (LEFT, 142)]),
    ("LB", "Back", [(382, 214), (LEFT, 214)]),
    ("Left stick", "Move the pointer", [(436, 320), (LEFT, 320)]),
    ("D-pad", "Arrow keys", [(494, 438), (LEFT, 438)]),
    ("Right trigger", "Click, or hold to drag", [(800, 168), (826, 142), (RIGHT, 142)]),
    ("RB", "Forward", [(818, 214), (RIGHT, 214)]),
    ("Y", "Nothing yet. Typing is next", [(779, 267), (RIGHT, 267)]),
    ("B", "Right-click", [(824, 320), (RIGHT, 320)]),
    ("A", "Click, or hold to drag", [(779, 374), (RIGHT, 374)]),
    ("X", "Enter", [(718, 342), (718, 392), (754, 428), (RIGHT, 428)]),
    ("Right stick", "Scroll. Press to middle-click", [(684, 450), (734, 500), (RIGHT, 500)]),
]


def label(x, y, name, does, anchor):
    return (f'<text x="{x}" y="{y - 3}" text-anchor="{anchor}" class="n">{name}</text>'
            f'<text x="{x}" y="{y + 19}" text-anchor="{anchor}" class="d">{does}</text>')


def draw(ink, soft, body, edge, part, letter):
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="660" viewBox="0 0 1200 660" role="img" aria-label="What each part of the controller does">'
         f'<style>text{{font-family:system-ui,-apple-system,"Segoe UI",Helvetica,Arial,sans-serif}}'
         f'.n{{font-size:20px;font-weight:700;fill:{ink}}}.d{{font-size:18px;fill:{soft}}}'
         f'.b{{font-size:21px;font-weight:700;fill:{letter};text-anchor:middle}}'
         f'.p{{fill:{part}}}.l{{fill:none;stroke:{CORAL};stroke-width:2.5;stroke-linecap:round;stroke-linejoin:round}}</style>']
    half = [f'<path d="M378 204 C384 172 402 154 432 152 L488 149 C502 149 509 157 510 170 L511 186 H436 C410 186 392 192 378 204 Z" class="p"/>',
            f'<path d="M362 300 C366 226 392 192 436 192 H502 C518 192 526 204 526 240 V300 Z" class="p"/>',
            f'<path d="{BODY}" fill="{body}" stroke="{edge}" stroke-width="3"/>']
    for flip in ("", ' transform="matrix(-1 0 0 1 1200 0)"'):
        o.append(f"<g{flip}>{''.join(half)}</g>")
    for x, y in ((436, 320), (672, 438)):
        o.append(f'<circle cx="{x}" cy="{y}" r="46" class="p"/><circle cx="{x}" cy="{y}" r="31" fill="none" stroke="{body}" stroke-width="3"/>')
    o.append('<path d="M514 394 h28 v30 h30 v28 h-30 v30 h-28 v-30 h-30 v-28 h30 Z" class="p" stroke-linejoin="round"/>')
    for x in (560, 640):
        o.append(f'<circle cx="{x}" cy="320" r="15" class="p"/>')
    o.append(f'<path d="M553 316h9v8h-9zM558 313h9v8" fill="none" stroke="{letter}" stroke-width="1.8"/>'
             f'<path d="M633 315h14M633 320h14M633 325h14" stroke="{letter}" stroke-width="2"/>')
    for x, y, c in ((760, 278, "Y"), (802, 320, "B"), (760, 362, "A"), (718, 320, "X")):
        o.append(f'<circle cx="{x}" cy="{y}" r="22" class="p"/><text x="{x}" y="{y + 7.5}" class="b">{c}</text>')
    lines = [p for _, _, p in SIDES]
    lines += [[(560, 305), (560, 128), (520, 88)], [(640, 305), (640, 128), (680, 88)],
              [(560, 335), (560, 362), (640, 362), (640, 335)], [(600, 362), (600, 536)]]
    for pts in lines:
        o.append('<polyline class="l" points="' + " ".join(f"{x},{y}" for x, y in pts) + '"/>')
    for n, _, p in SIDES:
        if n not in ("Y", "B", "A", "X"):  # those lines stop at the edge, clear of the letter
            o.append(f'<circle cx="{p[0][0]}" cy="{p[0][1]}" r="5.5" fill="{CORAL}"/>')
    for n, d, p in SIDES:
        left = p[-1][0] == LEFT
        o.append(label(LEFT - 12 if left else RIGHT + 12, p[-1][1], n, d, "end" if left else "start"))
    o.append(label(510, 54, "View", "Escape", "middle"))
    o.append(label(700, 54, "Menu", "Start menu, or Spotlight", "middle"))
    o.append(label(600, 562, "View + Menu", "Pause and resume", "middle"))
    return "".join(o) + "</svg>\n"


(OUT / "controls-light.svg").write_text(draw("#17181C", "#5B5F66", "#F1F2F4", "#D3D6DB", "#3A3D44", "#FFFFFF"))
(OUT / "controls-dark.svg").write_text(draw("#FFFFFF", "#A9AFB8", "#2B2F36", "#464B54", "#8D939D", "#17181C"))
