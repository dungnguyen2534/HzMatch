"""Generates assets/autohz.ico (run: python tools/make_icon.py)."""
from PIL import Image, ImageDraw, ImageFont

def render(size):
    s = 1024
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # Rounded square with a vertical gradient (cyan -> indigo).
    grad = Image.new("RGBA", (s, s))
    gd = ImageDraw.Draw(grad)
    top, bot = (0, 200, 255), (88, 60, 230)
    for y in range(s):
        t = y / (s - 1)
        gd.line([(0, y), (s, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(top, bot)) + (255,))
    mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(mask).rounded_rectangle([24, 24, s - 24, s - 24], radius=220, fill=255)
    img.paste(grad, (0, 0), mask)
    font = ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf", 560)
    text = "Hz"
    bb = d.textbbox((0, 0), text, font=font)
    w, h = bb[2] - bb[0], bb[3] - bb[1]
    d.text(((s - w) / 2 - bb[0], (s - h) / 2 - bb[1] - 10), text, font=font, fill=(255, 255, 255, 255))
    return img.resize((size, size), Image.LANCZOS)

sizes = [16, 20, 24, 32, 40, 48, 64, 256]
imgs = [render(z) for z in sizes]
imgs[-1].save("assets/autohz.ico", sizes=[(z, z) for z in sizes], append_images=imgs[:-1])
render(256).save("assets/autohz.png")
