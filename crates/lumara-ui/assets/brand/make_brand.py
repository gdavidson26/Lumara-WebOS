"""Rebuilds Lumara's brand images from the two source files.

Usage (from the repository root, Python 3 with Pillow and NumPy):

    python crates/lumara-ui/assets/brand/make_brand.py

Reads  source/lumara-mark.webp      the small L on a transparent background
       source/lumara-logo-full.webp the L and the LUMARA wordmark on dark art
Writes every derived file in this folder (see README.md), the LG launcher icons
in platforms/webos/icons, and refreshes the
splash image inlined in both HTML shells (between the LUMARA-SPLASH markers),
so the shells always match the source art.
"""

import base64
import re
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
SHELLS = [
    ROOT / "crates/lumara-app/index.html",
    ROOT / "crates/lumara-app/tv/index.html",
]
# Lumara's dark background, behind the iOS icon (iOS fills transparency black).
DARK = (11, 12, 16, 255)


def load_mark() -> Image.Image:
    mark = Image.open(HERE / "source/lumara-mark.webp").convert("RGBA")
    # The export leaves a faint haze (alpha < 16) around the mark; clear it so
    # small icons don't get a grey smudge and the crop is tight.
    px = np.asarray(mark).copy()
    px[px[:, :, 3] < 16] = 0
    mark = Image.fromarray(px, "RGBA")
    return mark.crop(mark.getchannel("A").getbbox())


def square(img: Image.Image, pad: float, size: int, bg=(0, 0, 0, 0)) -> Image.Image:
    """Centres `img` on a square canvas with `pad` (share of the side) each side."""
    side = int(max(img.size) * (1 + 2 * pad))
    canvas = Image.new("RGBA", (side, side), bg)
    canvas.alpha_composite(img, ((side - img.width) // 2, (side - img.height) // 2))
    return canvas.resize((size, size), Image.LANCZOS)


# Where the L and the wordmark sit in the full logo art (left, top, right, bottom).
# The percentages on .lm-boot-mark and .lm-boot-word in both HTML shells are
# these boxes divided by the art's size.
SPLASH_PARTS = {"mark": (588, 207, 964, 585), "word": (349, 630, 1197, 734)}


def splash_layers(full: Image.Image) -> None:
    """Splits the splash into three layers for the animation that leaves it.

    `plate` is the art without the logo; `mark` and `word` are the logo's two
    parts on transparent backgrounds. Stacked, they look the same as the flat
    splash, so the app can swap one for the other unseen (see boot.rs).
    """
    art = np.asarray(full).astype(float)
    plate = art.copy()
    # Fill each box from its edges: the art behind the logo is a smooth, dark
    # gradient, so blending the four sides inwards rebuilds it.
    for x0, y0, x1, y1 in SPLASH_PARTS.values():
        r = plate[y0 - 1 : y1 + 1, x0 - 1 : x1 + 1].copy()
        h, w = r.shape[:2]
        u = np.linspace(0, 1, w)[None, :, None]
        v = np.linspace(0, 1, h)[:, None, None]
        sides = (1 - u) * r[:, :1] + u * r[:, -1:] + (1 - v) * r[:1] + v * r[-1:]
        corners = (
            (1 - u) * (1 - v) * r[0, 0]
            + u * (1 - v) * r[0, -1]
            + (1 - u) * v * r[-1, 0]
            + u * v * r[-1, -1]
        )
        plate[y0:y1, x0:x1] = np.clip((sides - corners)[1:-1, 1:-1], 0, 255)
    plate_file = HERE / "lumara-splash-plate.webp"
    Image.fromarray(plate.round().astype("uint8")).save(plate_file, quality=90, method=6)
    # Behind a page on a TV: as faint as `.lm-backdrop-brand` is elsewhere, but
    # solid, so the TV has nothing to blend.
    page = np.asarray(DARK[:3]) + (plate - np.asarray(DARK[:3])) * 0.5
    Image.fromarray(page.round().astype("uint8")).save(
        HERE / "lumara-page-plate.webp", quality=90, method=6)
    # Work from the saved file, so the parts make up for its compression.
    plate = np.asarray(Image.open(plate_file).convert("RGB")).astype(float)
    stacked = plate.copy()
    for name, (x0, y0, x1, y1) in SPLASH_PARTS.items():
        want, behind = art[y0:y1, x0:x1], plate[y0:y1, x0:x1]
        light = np.clip(want - behind, 0, None).max(2)
        alpha = np.where(light < 3, 0, np.clip(light / 235 * 1.35, 0, 1))[..., None]
        color = np.where(alpha > 0, (want - behind * (1 - alpha)) / np.maximum(alpha, 1e-3), 0)
        part = np.dstack([np.clip(color, 0, 255), alpha * 255]).round().astype("uint8")
        file = HERE / f"lumara-splash-{name}.webp"
        Image.fromarray(part, "RGBA").save(
            file, quality=92, alpha_quality=100, method=6, exact=True
        )
        saved = np.asarray(Image.open(file).convert("RGBA")).astype(float)
        a = saved[..., 3:] / 255
        stacked[y0:y1, x0:x1] = saved[..., :3] * a + behind * (1 - a)
    off = np.abs(stacked - art)
    print(f"splash layers: mean difference {off.mean():.2f}, 99.9% under {np.percentile(off, 99.9):.0f}")
    if off.mean() > 1:
        raise SystemExit("the splash layers no longer add up to the splash")


def webos_icons(mark: Image.Image) -> None:
    """LG launcher icons: 80 px and 130 px, plus a set marked DEV for test builds."""
    out = ROOT / "platforms/webos/icons"
    out.mkdir(parents=True, exist_ok=True)
    for name, size in (("icon", 80), ("largeIcon", 130)):
        icon = square(mark, 0.16, size, DARK)
        icon.save(out / f"{name}.png", optimize=True)
        band = round(size * 0.27)
        draw = ImageDraw.Draw(icon)
        draw.rectangle((0, size - band, size, size), fill=(232, 176, 74, 255))
        draw.text((size / 2, size - band / 2), "DEV", fill=DARK, anchor="mm",
                  font=ImageFont.load_default(round(band * 0.8)))
        icon.save(out / f"{name}-dev.png", optimize=True)


def main() -> None:
    mark = load_mark()
    webos_icons(mark)
    square(mark, 0.04, 1024).save(HERE / "lumara-mark-1024.png", optimize=True)
    square(mark, 0.04, 512).save(HERE / "icon-512.png", optimize=True)
    square(mark, 0.04, 192).save(HERE / "icon-192.png", optimize=True)
    square(mark, 0.03, 32).save(HERE / "favicon-32.png", optimize=True)
    square(mark, 0.02, 256).save(HERE / "favicon.ico", sizes=[(16, 16), (32, 32), (48, 48)])
    square(mark, 0.16, 180, DARK).save(HERE / "apple-touch-icon.png", optimize=True)
    height = 96
    width = round(mark.width * height / mark.height)
    mark.resize((width, height), Image.LANCZOS).save(HERE / "lumara-mark-96.png", optimize=True)

    # The logo above the sign-in screens: 48 px there, up to 3x on phones.
    mark.resize((round(mark.width * 192 / mark.height), 192), Image.LANCZOS).save(
        HERE / "lumara-mark-192.webp", quality=92, method=6)

    full = Image.open(HERE / "source/lumara-logo-full.webp").convert("RGB")
    splash_layers(full)
    # Re-encoded for the web: about 22 KB and visually identical (PSNR > 50 dB).
    full.save(HERE / "lumara-splash.webp", quality=88, method=6)
    # TV launch screens want 1920x1080: scale to the width, crop the middle.
    scaled = full.resize((1920, round(full.height * 1920 / full.width)), Image.LANCZOS)
    top = (scaled.height - 1080) // 2
    scaled.crop((0, top, 1920, top + 1080)).save(HERE / "lumara-splash-1920x1080.png", optimize=True)

    uri = "data:image/webp;base64," + base64.b64encode(
        (HERE / "lumara-splash.webp").read_bytes()
    ).decode("ascii")
    marker = re.compile(r"(/\* LUMARA-SPLASH \*/ url\(\")[^\"]*(\"\))")
    for shell in SHELLS:
        text = shell.read_text(encoding="utf-8")
        new, n = marker.subn(lambda m: m.group(1) + uri + m.group(2), text)
        if n != 1:
            raise SystemExit(f"{shell}: expected one LUMARA-SPLASH marker, found {n}")
        shell.write_text(new, encoding="utf-8", newline="\n")
    print("brand images and HTML shells updated")


if __name__ == "__main__":
    main()
