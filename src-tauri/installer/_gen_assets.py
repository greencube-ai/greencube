"""
Generate the three GreenCube installer art assets, programmatically, so
format/bit-depth are guaranteed correct. First-draft look; Hector iterates.

Outputs (into this folder, src-tauri/installer/):
  dmg-background.png  1320x800 PNG    (drag-to-install window art)
  nsis-header.bmp     150x57  24-bit BMP3 (top banner)
  nsis-sidebar.bmp    164x314 24-bit BMP3 (welcome/finish panel)
"""
import os
from PIL import Image, ImageDraw, ImageFont, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))

# ---- GreenCube brand palette (same tokens as the site) ----
PAPER      = (245, 241, 232)   # #F5F1E8
PAPER_SOFT = (251, 248, 240)   # #FBF8F0
FOREST     = (31, 58, 46)      # #1F3A2E
NIGHT      = (21, 40, 31)      # #15281F
MOSS       = (91, 138, 110)    # #5B8A6E
SAGE       = (156, 184, 158)   # #9CB89E
GOLD       = (201, 169, 97)    # #C9A961
INK_SOFT   = (85, 85, 85)      # #555555

FONTS = "C:/Windows/Fonts"
def serif(sz, italic=False, bold=False):
    name = "georgiaz.ttf" if (italic and bold) else "georgiai.ttf" if italic else "georgiab.ttf" if bold else "georgia.ttf"
    return ImageFont.truetype(os.path.join(FONTS, name), sz)
def sans(sz, bold=False):
    for n in (("seguisb.ttf",) if bold else ("segoeui.ttf",)):
        p = os.path.join(FONTS, n)
        if os.path.exists(p):
            return ImageFont.truetype(p, sz)
    return ImageFont.truetype(os.path.join(FONTS, "segoeui.ttf"), sz)

def center_text(d, cx, y, text, font, fill, anchor="mm"):
    d.text((cx, y), text, font=font, fill=fill, anchor=anchor)

def soft_glow(size, center, radius, color, base, strength=1.0):
    """Cheap radial glow: draw small, blur, upscale, blend over base."""
    w, h = size
    small = (w // 4, h // 4)
    g = Image.new("L", small, 0)
    gd = ImageDraw.Draw(g)
    cx, cy = center[0] // 4, center[1] // 4
    r = radius // 4
    gd.ellipse([cx - r, cy - r, cx + r, cy + r], fill=int(255 * strength))
    g = g.filter(ImageFilter.GaussianBlur(r * 0.55)).resize(size, Image.BILINEAR)
    overlay = Image.new("RGB", size, color)
    return Image.composite(overlay, base, g)

def rounded_cube(d, box, stroke, width, radius):
    """The GreenCube mark: a rounded-square outline (matches the site favicon)."""
    d.rounded_rectangle(box, radius=radius, outline=stroke, width=width)

# ============================================================ #
# 1. DMG BACKGROUND — 1320x800 (2x of 660x400 logical)
# ============================================================ #
def make_dmg():
    W, H = 1320, 800
    img = Image.new("RGB", (W, H), PAPER)

    # warm gold glow top, moss glow bottom — mirrors the site hero wash
    img = soft_glow((W, H), (W // 2, 150), 760, (236, 224, 196), img, 0.45)   # gold-ish top
    img = soft_glow((W, H), (W // 2, 760), 900, (210, 224, 210), img, 0.40)   # moss-ish bottom
    # lift the very center a touch (paper-soft) for that premium sheen
    img = soft_glow((W, H), (W // 2, 360), 620, PAPER_SOFT, img, 0.55)
    d = ImageDraw.Draw(img)

    # ---- top branding band (y ~ 80-200) ----
    # cube mark + wordmark, centered
    mark = 38
    word = "GreenCube"
    wf = serif(64)
    wbb = d.textbbox((0, 0), word, font=wf)
    ww = wbb[2] - wbb[0]
    total = mark + 22 + ww
    x0 = (W - total) // 2
    cy = 118
    rounded_cube(d, [x0, cy - mark // 2, x0 + mark, cy + mark // 2], FOREST, 4, 10)
    d.text((x0 + mark + 22, cy), word, font=wf, fill=FOREST, anchor="lm")

    # tagline
    center_text(d, W // 2, 196, "Every AI is rented. This one is yours.",
                serif(30, italic=True), MOSS)

    # ---- the arrow between the two icon zones ----
    # app icon center (360,340), Applications center (960,340); clear 256 zones.
    # arrow lives in the gap: x ~520 -> 800, pointing right toward Applications.
    ay = 340
    x_start, x_tip = 524, 796
    d.line([(x_start, ay), (x_tip - 26, ay)], fill=SAGE, width=7)
    # arrow head
    d.polygon([(x_tip, ay), (x_tip - 34, ay - 22), (x_tip - 34, ay + 22)], fill=MOSS)
    # a small gold dot at the tail for a premium accent
    d.ellipse([x_start - 12, ay - 6, x_start, ay + 6], fill=GOLD)

    # ---- faint hairline footer with the domain, well below the label zone ----
    center_text(d, W // 2, 726, "greencube.app", sans(24), (138, 130, 117))

    # (icon zones at (360,340) and (960,340) deliberately left clean — the live
    #  GreenCube icon and the Applications alias render on top; Finder draws the
    #  "GreenCube"/"Applications" text labels ~y 430-470.)

    out = os.path.join(HERE, "dmg-background.png")
    img.save(out, "PNG")
    return out, img.size

# ============================================================ #
# 2. NSIS HEADER — 150x57 24-bit BMP3  (top-right banner)
# ============================================================ #
def make_header():
    W, H = 150, 57
    img = Image.new("RGB", (W, H), FOREST)
    d = ImageDraw.Draw(img)
    # subtle darker base at right so the wordmark reads on any page
    img2 = soft_glow((W, H), (16, H // 2), 120, NIGHT, img, 0.5)
    d = ImageDraw.Draw(img2)
    # Measure mark + wordmark and center the whole group so nothing clips at 150px.
    m = 18
    gap = 8
    wf = serif(17)
    word = "GreenCube"
    wbb = d.textbbox((0, 0), word, font=wf)
    ww = wbb[2] - wbb[0]
    x0 = (W - (m + gap + ww)) // 2
    my = H // 2
    rounded_cube(d, [x0, my - m // 2, x0 + m, my + m // 2], PAPER, 3, 5)
    d.text((x0 + m + gap, my), word, font=wf, fill=PAPER, anchor="lm")
    out = os.path.join(HERE, "nsis-header.bmp")
    img2.convert("RGB").save(out, "BMP")
    return out, img2.size

# ============================================================ #
# 3. NSIS SIDEBAR — 164x314 24-bit BMP3  (welcome/finish panel)
# ============================================================ #
def make_sidebar():
    W, H = 164, 314
    # paper top two-thirds, forest base third — branded split
    img = Image.new("RGB", (W, H), PAPER)
    d = ImageDraw.Draw(img)
    split = 196
    d.rectangle([0, split, W, H], fill=FOREST)
    img = soft_glow((W, H), (W // 2, 70), 150, PAPER_SOFT, img, 0.6)
    img = soft_glow((W, H), (W // 2, split), 120, (236, 224, 196), img, 0.30)
    d = ImageDraw.Draw(img)

    # cube mark centered in the paper area
    m = 46
    cx, cy = W // 2, 96
    rounded_cube(d, [cx - m // 2, cy - m // 2, cx + m // 2, cy + m // 2], FOREST, 4, 11)
    # wordmark under the mark
    center_text(d, cx, 150, "GreenCube", serif(26), FOREST)

    # tagline on the forest base
    center_text(d, cx, split + 44, "AI that's", serif(18, italic=True), PAPER)
    center_text(d, cx, split + 70, "owned,", serif(20, italic=True), GOLD)
    center_text(d, cx, split + 96, "not rented.", serif(18, italic=True), PAPER)
    # thin gold rule accent
    d.line([(cx - 26, split + 22), (cx + 26, split + 22)], fill=GOLD, width=2)

    out = os.path.join(HERE, "nsis-sidebar.bmp")
    img.convert("RGB").save(out, "BMP")
    return out, img.size

if __name__ == "__main__":
    for fn in (make_dmg, make_header, make_sidebar):
        path, size = fn()
        print(f"wrote {os.path.basename(path)}  {size[0]}x{size[1]}")
