#!/usr/bin/env -S uv run --with fonttools --with uharfbuzz python
"""Draws the icon and name side by side, in assets/logo.

The name is set in Baloo 2 Bold (Ek Type, SIL Open Font License) and saved as
shapes, so nobody needs the font. Only run it to change the drawing.
"""
import io, pathlib, urllib.request
import uharfbuzz as hb
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = pathlib.Path(__file__).parent.parent
FONT = "https://raw.githubusercontent.com/google/fonts/main/ofl/baloo2/Baloo2%5Bwght%5D.ttf"
CORAL = "#FF6B4A"
ICON, GAP, SIZE = 100, 24, 88

font = instantiateVariableFont(TTFont(io.BytesIO(urllib.request.urlopen(FONT).read())), {"wght": 700})
data = io.BytesIO()
font.save(data)
text = hb.Buffer()
text.add_str("ControllerEverywhere")
text.guess_segment_properties()
hb.shape(hb.Font(hb.Face(data.getvalue())), text)
glyphs, k, x = font.getGlyphSet(), SIZE / font["head"].unitsPerEm, ICON + GAP
base = ICON / 2 + font["OS/2"].sCapHeight * k / 2
words = ["", ""]
for info, at in zip(text.glyph_infos, text.glyph_positions):
    pen = SVGPathPen(glyphs, lambda v: f"{v:.1f}".rstrip("0").rstrip("."))
    glyphs[font.getGlyphName(info.codepoint)].draw(TransformPen(pen, (k, 0, 0, -k, x, base)))
    words[info.cluster >= len("Controller")] += pen.getCommands()
    x += at.x_advance * k

icon = (ROOT / "assets/icon/app.svg").read_text().strip().replace("<svg ", f'<svg width="{ICON}" height="{ICON}" ', 1)
(ROOT / "assets/logo").mkdir(parents=True, exist_ok=True)
for name, ink in (("light", "#17181C"), ("dark", "#FFFFFF")):
    out = f'<svg xmlns="http://www.w3.org/2000/svg" width="{x:.0f}" height="{ICON}" viewBox="0 0 {x:.0f} {ICON}">{icon}<path fill="{ink}" d="{words[0]}"/><path fill="{CORAL}" d="{words[1]}"/></svg>\n'
    (ROOT / f"assets/logo/{name}.svg").write_text(out)
start = ICON + GAP
(ROOT / "assets/logo/name-white.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{x - start:.0f}" height="{ICON}" viewBox="{start} 0 {x - start:.0f} {ICON}"><path fill="#FFFFFF" d="{words[0]}"/><path fill="#FFFFFF" d="{words[1]}"/></svg>\n')
print(f"{x:.0f} by {ICON}")
