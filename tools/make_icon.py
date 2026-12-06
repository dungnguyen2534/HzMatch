"""Generates assets/hzmatch.ico and assets/hzmatch.png (run: python tools/make_icon.py).

Design: dark squircle, white monitor outline, a cyan->violet sine wave on the screen
(the wave = frequency / Hz). Rendered at 1024 px and downsampled for crisp edges.
"""
import math
from PIL import Image, ImageDraw

S = 1024

def lerp(a, b, t):
    return tuple(int(x + (y - x) * t) for x, y in zip(a, b))

def gradient(size, c1, c2, horizontal=False):
    g = Image.new("RGBA", (size, size))
    d = ImageDraw.Draw(g)
    for i in range(size):
        c = lerp(c1, c2, i / (size - 1)) + (255,)
        d.line([(i, 0), (i, size)] if horizontal else [(0, i), (size, i)], fill=c)
    return g

def render(size, detail=True):
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # Background squircle: deep slate/indigo.
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([16, 16, S - 16, S - 16], radius=230, fill=255)
    img.paste(gradient(S, (39, 39, 72), (15, 17, 32)), (0, 0), mask)
    d = ImageDraw.Draw(img)
    white = (245, 247, 255, 255)
    # Monitor.
    stroke = 58 if detail else 80
    x0, y0, x1, y1 = 170, 220, S - 170, 700
    d.rounded_rectangle([x0, y0, x1, y1], radius=70, outline=white, width=stroke)
    d.rounded_rectangle([S / 2 - 40, y1, S / 2 + 40, 800], radius=10, fill=white)
    d.rounded_rectangle([S / 2 - 170, 790, S / 2 + 170, 850], radius=30, fill=white)
    # Sine wave on the screen, cyan -> violet.
    wave = Image.new("L", (S, S), 0)
    wd = ImageDraw.Draw(wave)
    pad = stroke + 95
    left, right = x0 + pad, x1 - pad
    cy, amp = (y0 + y1) / 2, (y1 - y0) / 2 - pad - 5
    r = (68 if detail else 92) / 2
    # Dense round-brush stroke = perfectly smooth curve.
    for i in range(2001):
        t = i / 2000
        x = left + (right - left) * t
        y = cy - amp * math.sin(t * 2 * math.pi * 1.5)
        wd.ellipse([x - r, y - r, x + r, y + r], fill=255)
    img.paste(gradient(S, (34, 211, 238), (167, 139, 250), horizontal=True), (0, 0), wave)
    return img.resize((size, size), Image.LANCZOS)

sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
imgs = [render(z, detail=z > 32) for z in sizes]
imgs[-1].save("assets/hzmatch.ico", sizes=[(z, z) for z in sizes], append_images=imgs[:-1])
render(512).save("assets/hzmatch.png")
# Preview strip of small sizes for checking legibility.
strip = Image.new("RGBA", (16 + 24 + 32 + 48 + 50, 48), (240, 240, 240, 255))
x = 5
for z in (16, 24, 32, 48):
    strip.paste(render(z, detail=z > 32), (x, 48 - z), render(z, detail=z > 32))
    x += z + 10
strip.resize((strip.width * 4, strip.height * 4), Image.NEAREST).save("target/icon_preview.png")
