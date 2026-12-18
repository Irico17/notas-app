"""Generates the Notas app icon (PNG / ICO / ICNS) into apps/desktop/assets/icons/.

Design: a rounded square in the Habitual amber with a white note sheet whose top-right
corner is folded, and three text lines. Drawn at 1024 px and downsampled.

Run from the repository root:
    uv run --with pillow python apps/desktop/scripts/make_icons.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

S = 1024
AMBER = (201, 149, 26, 255)      # --accent (habitual light)
AMBER_DARK = (168, 120, 14, 255)
PAPER = (255, 253, 247, 255)
FOLD = (238, 226, 196, 255)
INK = (201, 149, 26, 255)

OUT = Path(__file__).resolve().parent.parent / "assets" / "icons"


def draw_icon() -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # Background tile with a subtle vertical gradient.
    margin, radius = 64, 210
    tile = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    td = ImageDraw.Draw(tile)
    for y in range(S):
        t = y / S
        c = tuple(int(AMBER[i] * (1 - t) + AMBER_DARK[i] * t) for i in range(3)) + (255,)
        td.line([(0, y), (S, y)], fill=c)
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([margin, margin, S - margin, S - margin], radius=radius, fill=255)
    img.paste(tile, (0, 0), mask)

    # Note sheet with a folded top-right corner.
    x0, y0, x1, y1 = 300, 230, 724, 794
    fold = 140
    r = 36
    sheet = [(x0 + r, y0), (x1 - fold, y0), (x1, y0 + fold), (x1, y1 - r), (x1 - r, y1),
             (x0 + r, y1), (x0, y1 - r), (x0, y0 + r)]
    d.polygon(sheet, fill=PAPER)
    # rounded corners (approximate with circles)
    for cx, cy in [(x0 + r, y0 + r), (x1 - r, y1 - r), (x0 + r, y1 - r)]:
        d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=PAPER)
    d.rectangle([x0, y0 + r, x0 + r, y1 - r], fill=PAPER)
    d.rectangle([x0 + r, y0, x1 - fold, y0 + r], fill=PAPER)
    # the fold triangle
    d.polygon([(x1 - fold, y0), (x1 - fold, y0 + fold), (x1, y0 + fold)], fill=FOLD)

    # Text lines.
    lw = 42
    for i, (lx, rx) in enumerate([(370, 640), (370, 654), (370, 560)]):
        ly = 470 + i * 104
        d.rounded_rectangle([lx, ly - lw // 2, rx, ly + lw // 2], radius=lw // 2, fill=INK)
    return img


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    big = draw_icon()
    for n in (32, 128, 256):
        big.resize((n, n), Image.LANCZOS).save(OUT / f"{n}x{n}.png")
    big.resize((512, 512), Image.LANCZOS).save(OUT / "512x512.png")
    big.save(OUT / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    big.save(OUT / "icon.icns")
    print("icons written to", OUT)


if __name__ == "__main__":
    main()
