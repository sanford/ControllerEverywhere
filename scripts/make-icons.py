#!/usr/bin/env -S uv run --with pillow python
"""Draws every icon in assets/icon. Needs a Mac with `brew install librsvg`.

Only run it to change the drawing: what it makes is kept in git.
"""
import io, pathlib, subprocess, tempfile
from PIL import Image

OUT = pathlib.Path(__file__).parent.parent / "assets/icon"
CORAL, WHITE, GREY = "#FF6B4A", "#FFFFFF", "#7C7F88"
BODY = "M166 83C110 83 80 113 68 167L36 327C24 389 52 429 94 429C124 429 144 411 160 387C170 372 182 365 200 365H312C330 365 342 372 352 387C368 411 388 429 418 429C460 429 488 389 476 327L444 167C432 113 402 83 346 83Z"


def eyes(c, r=33):
    return "".join(f'<circle cx="{x}" cy="188" r="{r}" fill="{c}"/>' for x in (180, 332))


def smile(c, w=27):
    return f'<path d="M188 266Q256 328 324 266" fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round"/>'


def svg(inner, box="0 0 512 512"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}">{inner}</svg>'


def bars(c):
    return "".join(f'<rect x="{x}" y="152" width="50" height="150" rx="14" fill="{c}"/>' for x in (180, 282))


def app(tile=512, radius=114, scale=0.84, small=False, state="on"):
    c = GREY if state == "none" else CORAL
    r = 36 if small else 33
    face = {"on": eyes(c, r) + smile(c, 36 if small else 27), "paused": bars(c), "none": eyes(c, r) + smile(c, 36 if small else 27)}[state]
    edge, k = (512 - tile) / 2, scale * tile / 512
    return svg(f'<rect x="{edge}" y="{edge}" width="{tile}" height="{tile}" rx="{radius}" fill="{c}"/>'
               f'<g transform="translate({256 * (1 - k)},{256 * (1 - k)}) scale({k})"><path fill="{WHITE}" d="{BODY}"/>{face}</g>')


def little(state="on"):
    """For small sizes: fills the square, with a bolder face."""
    return app(scale=0.98, radius=90, small=True, state=state)


def menu_bar(state):
    """White where the icon is, black where it isn't."""
    if state == "none":
        inner = f'<path fill="none" stroke="#fff" stroke-width="34" d="{BODY}"/>' + eyes("#fff", 30) + smile("#fff", 30)
    else:
        inner = f'<path fill="#fff" d="{BODY}"/>' + (bars("#000") if state == "paused" else eyes("#000", 36) + smile("#000", 36))
    return svg('<rect width="512" height="512" fill="#000"/>' + inner, "14 14 484 484")


def draw(source, side):
    png = subprocess.run(["rsvg-convert", "-w", str(side), "-h", str(side)], input=source.encode(), stdout=subprocess.PIPE, check=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


OUT.mkdir(parents=True, exist_ok=True)
(OUT / "app.svg").write_text(app() + "\n")

sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
pictures = [draw(little() if s <= 32 else app(), s) for s in sizes]
pictures[-1].save(OUT / "app.ico", sizes=[(s, s) for s in sizes], append_images=pictures[:-1], bitmap_format="bmp")

# macOS wants a margin around the tile.
with tempfile.TemporaryDirectory(suffix=".iconset") as d:
    for s in (16, 32, 128, 256, 512):
        for by in (1, 2):
            draw(app(tile=412, radius=92, small=s * by <= 32), s * by).save(f"{d}/icon_{s}x{s}{'@2x' if by == 2 else ''}.png")
    subprocess.run(["iconutil", "-c", "icns", d, "-o", OUT / "app.icns"], check=True)

# The Mac's menu bar: how solid each dot is, one byte each, 44 by 44.
# The Windows tray: red, green, blue and how solid, 32 by 32.
for state in ("on", "paused", "none"):
    (OUT / f"tray-mac-{state}.bin").write_bytes(draw(menu_bar(state), 44).convert("L").tobytes())
    (OUT / f"tray-win-{state}.bin").write_bytes(draw(little(state), 32).tobytes())
