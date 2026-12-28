#!/usr/bin/env python3
"""Generate the finalized TinyVoice icon kit from Waveform Spark:
  - Primary (default): Mono Titanium (obsidian + silver-platinum bars)
  - Light companion:   Light Ink (pure porcelain + solid deep-ink bars)

Outputs canonical masters and sized assets under assets/icons/ and syncs
desktop (src-tauri/icons, src-tauri/resources) and Android launcher PNGs.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets" / "icons"
TAURI_ICONS = ROOT / "src-tauri" / "icons"
TAURI_RES = ROOT / "src-tauri" / "resources"
ANDROID_RES = ROOT / "android" / "app" / "src" / "main" / "res"
CHROME = "/usr/bin/google-chrome"

# 5-bar diamond-peak geometry (1024x1024 canvas)
BARS = [
    (246, 438, 72, 148),
    (361, 318, 72, 388),
    (476, 198, 72, 628),
    (591, 318, 72, 388),
    (706, 438, 72, 148),
]


def bars_svg(fill: str, inset: float = 0.0, scale: float = 1.0) -> str:
    els = []
    for x, y, w, h in BARS:
        cx, cy = 512.0, 512.0
        nx = cx + (x - cx) * scale + inset
        ny = cy + (y - cy) * scale + inset
        nw = w * scale - inset * 2
        nh = h * scale - inset * 2
        nr = nw / 2
        els.append(
            f'<rect x="{nx:.1f}" y="{ny:.1f}" width="{nw:.1f}" height="{nh:.1f}" '
            f'rx="{nr:.1f}" fill="{fill}"/>'
        )
    return "".join(els)


def svg_dark_titanium(rounded: bool = False) -> str:
    bg_shape = (
        '<rect width="1024" height="1024" rx="224" fill="url(#bg)"/>'
        if rounded
        else '<rect width="1024" height="1024" fill="url(#bg)"/>'
    )
    bar_els = bars_svg("url(#bar)")
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">'
        "<defs>"
        '<radialGradient id="bg" cx="50%" cy="46%" r="68%">'
        '<stop offset="0%" stop-color="#222328"/>'
        '<stop offset="56%" stop-color="#111214"/>'
        '<stop offset="100%" stop-color="#070709"/>'
        "</radialGradient>"
        '<radialGradient id="halo" cx="50%" cy="50%" r="42%">'
        '<stop offset="0%" stop-color="#E4E4E7" stop-opacity="0.30"/>'
        '<stop offset="100%" stop-color="#E4E4E7" stop-opacity="0"/>'
        "</radialGradient>"
        '<linearGradient id="bar" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0%" stop-color="#FFFFFF"/>'
        '<stop offset="52%" stop-color="#D4D4D8"/>'
        '<stop offset="100%" stop-color="#71717A"/>'
        "</linearGradient>"
        '<filter id="glow" x="-40%" y="-40%" width="180%" height="180%">'
        '<feGaussianBlur stdDeviation="20" result="b"/>'
        '<feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge>'
        "</filter>"
        "</defs>"
        f"{bg_shape}"
        '<circle cx="512" cy="512" r="390" fill="url(#halo)"/>'
        f'<g filter="url(#glow)" opacity="0.52">{bar_els}</g>'
        f"<g>{bar_els}</g>"
        "</svg>"
    )


def svg_light_ink(rounded: bool = False) -> str:
    bg_shape = (
        '<rect width="1024" height="1024" rx="224" fill="url(#bg)"/>'
        if rounded
        else '<rect width="1024" height="1024" fill="url(#bg)"/>'
    )
    bar_els = bars_svg("url(#bar)")
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">'
        "<defs>"
        '<radialGradient id="bg" cx="50%" cy="46%" r="68%">'
        '<stop offset="0%" stop-color="#FFFFFF"/>'
        '<stop offset="58%" stop-color="#F8FAFC"/>'
        '<stop offset="100%" stop-color="#E8ECF0"/>'
        "</radialGradient>"
        '<linearGradient id="bar" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0%" stop-color="#3F3F46"/>'
        '<stop offset="55%" stop-color="#18181B"/>'
        '<stop offset="100%" stop-color="#09090B"/>'
        "</linearGradient>"
        '<filter id="sh" x="-25%" y="-25%" width="150%" height="150%">'
        '<feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="#0F172A" flood-opacity="0.16"/>'
        "</filter>"
        "</defs>"
        f"{bg_shape}"
        f'<g filter="url(#sh)">{bar_els}</g>'
        "</svg>"
    )


def svg_monochrome(color: str = "#FFFFFF", scale: float = 1.0) -> str:
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">'
        f"{bars_svg(color, scale=scale)}"
        "</svg>"
    )


def render_svg(svg_text: str, out_png: Path, size: int = 1024, transparent: bool = False) -> None:
    bg_css = "transparent" if transparent else "#000"
    with tempfile.NamedTemporaryFile("w", suffix=".html", delete=False) as tf:
        tf.write(
            "<!doctype html><html><head><style>"
            f"html,body{{margin:0;padding:0;width:{size}px;height:{size}px;overflow:hidden;background:{bg_css};}}"
            f"svg{{display:block;width:{size}px;height:{size}px;}}"
            f"</style></head><body>{svg_text}</body></html>"
        )
        html_path = Path(tf.name)
    args = [
        CHROME,
        "--headless=new",
        "--no-sandbox",
        "--disable-gpu-sandbox",
        "--disable-dev-shm-usage",
        "--hide-scrollbars",
        "--force-device-scale-factor=1",
        f"--window-size={size},{size}",
    ]
    if transparent:
        args.append("--default-background-color=00000000")
    args += [f"--screenshot={out_png}", html_path.as_uri()]
    try:
        subprocess.run(args, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    finally:
        html_path.unlink(missing_ok=True)
    with Image.open(out_png) as im:
        if im.size != (size, size):
            im = im.crop((0, 0, min(size, im.width), min(size, im.height)))
            if im.size != (size, size):
                im = im.resize((size, size), Image.Resampling.LANCZOS)
            im.save(out_png)


def rounded_copy(src: Image.Image, size: int, radius_ratio: float = 0.225) -> Image.Image:
    ss = 4
    mask_big = Image.new("L", (size * ss, size * ss), 0)
    ImageDraw.Draw(mask_big).rounded_rectangle(
        [0, 0, size * ss - 1, size * ss - 1],
        radius=int(size * ss * radius_ratio),
        fill=255,
    )
    mask = mask_big.resize((size, size), Image.Resampling.LANCZOS)
    img = src.resize((size, size), Image.Resampling.LANCZOS).convert("RGBA")
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.paste(img, (0, 0), mask)
    return out


def circle_copy(src: Image.Image, size: int) -> Image.Image:
    ss = 4
    mask_big = Image.new("L", (size * ss, size * ss), 0)
    ImageDraw.Draw(mask_big).ellipse([0, 0, size * ss - 1, size * ss - 1], fill=255)
    mask = mask_big.resize((size, size), Image.Resampling.LANCZOS)
    img = src.resize((size, size), Image.Resampling.LANCZOS).convert("RGBA")
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.paste(img, (0, 0), mask)
    return out


def make_tray_icon(size: int, bar_rgba: tuple[int, int, int, int], badge_rgba: tuple[int, int, int, int] | None = None) -> Image.Image:
    """Crisp supersampled 5-bar Waveform Spark silhouette for system trays."""
    ss = 4
    s = size * ss
    im = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    heights = [0.28, 0.56, 0.84, 0.56, 0.28]
    bar_w = s * 0.115
    gap = s * 0.068
    total_w = 5 * bar_w + 4 * gap
    x0 = (s - total_w) / 2
    cy = s / 2
    for i, hr in enumerate(heights):
        h = s * hr
        x = x0 + i * (bar_w + gap)
        y = cy - h / 2
        d.rounded_rectangle([x, y, x + bar_w, y + h], radius=bar_w / 2, fill=bar_rgba)
    if badge_rgba is not None:
        r = s * 0.125
        bx, by = s - r - s * 0.03, r + s * 0.03
        # subtle cutout gap
        d.ellipse([bx - r * 1.35, by - r * 1.35, bx + r * 1.35, by + r * 1.35], fill=(0, 0, 0, 0))
        d.ellipse([bx - r, by - r, bx + r, by + r], fill=badge_rgba)
    return im.resize((size, size), Image.Resampling.LANCZOS)


def make_status_icon(master: Image.Image, size: int, badge_rgba: tuple[int, int, int, int] | None = None) -> Image.Image:
    im = rounded_copy(master, size)
    if badge_rgba is not None:
        ss = 4
        s = size * ss
        overlay = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        d = ImageDraw.Draw(overlay)
        r = s * 0.125
        cx, cy = s * 0.80, s * 0.20
        d.ellipse([cx - r * 1.28, cy - r * 1.28, cx + r * 1.28, cy + r * 1.28], fill=(17, 18, 20, 255))
        d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=badge_rgba)
        im.alpha_composite(overlay.resize((size, size), Image.Resampling.LANCZOS))
    return im


def main() -> int:
    if not Path(CHROME).exists():
        print(f"ERROR: Chrome not found at {CHROME}", file=sys.stderr)
        return 1

    for sub in ("svg", "png", "png-light", "windows", "tray", "android"):
        d = OUT / sub
        if d.exists():
            shutil.rmtree(d)
        d.mkdir(parents=True, exist_ok=True)

    # 1. Canonical SVG masters
    dark_svg = svg_dark_titanium(rounded=False)
    dark_rounded_svg = svg_dark_titanium(rounded=True)
    light_svg = svg_light_ink(rounded=False)
    mono_svg = svg_monochrome("#FFFFFF", scale=0.82)
    (OUT / "svg" / "tinyvoice.svg").write_text(dark_rounded_svg, encoding="utf-8")
    (OUT / "svg" / "tinyvoice-dark.svg").write_text(dark_svg, encoding="utf-8")
    (OUT / "svg" / "tinyvoice-light.svg").write_text(light_svg, encoding="utf-8")
    (OUT / "svg" / "tinyvoice-monochrome.svg").write_text(mono_svg, encoding="utf-8")

    # 2. Render 1024px masters via headless Chrome
    dark_master_path = OUT / "png" / "tinyvoice-1024.png"
    light_master_path = OUT / "png-light" / "tinyvoice-light-1024.png"
    render_svg(dark_svg, dark_master_path, 1024, transparent=False)
    render_svg(light_svg, light_master_path, 1024, transparent=False)
    dark_master = Image.open(dark_master_path).convert("RGBA")
    light_master = Image.open(light_master_path).convert("RGBA")

    # Rounded square master for desktop icons
    for sz in (16, 24, 32, 48, 64, 128, 256, 512):
        rounded_copy(dark_master, sz).save(OUT / "png" / f"tinyvoice-{sz}.png")
        rounded_copy(light_master, sz).save(OUT / "png-light" / f"tinyvoice-light-{sz}.png")

    # 3. Windows ICO (multi-size from rounded dark titanium)
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    ico_path = OUT / "windows" / "icon.ico"
    rounded_copy(dark_master, 256).save(ico_path, format="ICO", sizes=ico_sizes)

    # 4. Tray & status icons (white on dark panels, obsidian ink on light panels)
    white = (244, 244, 245, 255)
    ink = (24, 24, 27, 255)
    amber = (245, 158, 11, 255)
    red = (239, 68, 68, 255)
    sky = (56, 189, 248, 255)

    tray_specs = {
        "tray_idle.png": make_tray_icon(64, ink),
        "tray_idle_dark.png": make_tray_icon(64, white),
        "tray_idle_warning.png": make_tray_icon(64, ink, amber),
        "tray_idle_warning_dark.png": make_tray_icon(64, white, amber),
        "tray_recording.png": make_tray_icon(64, ink, red),
        "tray_recording_dark.png": make_tray_icon(64, white, red),
        "tray_transcribing.png": make_tray_icon(64, ink, sky),
        "tray_transcribing_dark.png": make_tray_icon(64, white, sky),
        "tinyvoice.png": rounded_copy(dark_master, 128),
        "tinyvoice_warning.png": make_status_icon(dark_master, 128, amber),
        "recording.png": make_status_icon(dark_master, 128, red),
        "transcribing.png": make_status_icon(dark_master, 128, sky),
    }
    for name, img in tray_specs.items():
        img.save(OUT / "tray" / name)

    # 5. Android launcher & adaptive layers
    densities = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
    for dens, sz in densities.items():
        rounded_copy(dark_master, sz, 0.22).save(OUT / "android" / f"ic_launcher_{dens}.png")
        circle_copy(dark_master, sz).save(OUT / "android" / f"ic_launcher_round_{dens}.png")
    dark_master.resize((512, 512), Image.Resampling.LANCZOS).save(OUT / "android" / "play-store-512.png")
    render_svg(mono_svg, OUT / "android" / "ic_launcher_foreground.png", 432, transparent=True)
    render_svg(mono_svg, OUT / "android" / "ic_launcher_monochrome.png", 432, transparent=True)

    # 6. Sync desktop Tauri icons
    TAURI_ICONS.mkdir(parents=True, exist_ok=True)
    tauri_map = {
        "32x32.png": 32,
        "64x64.png": 64,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
        "logo.png": 512,
        "StoreLogo.png": 50,
        "Square30x30Logo.png": 30,
        "Square44x44Logo.png": 44,
        "Square71x71Logo.png": 71,
        "Square89x89Logo.png": 89,
        "Square107x107Logo.png": 107,
        "Square142x142Logo.png": 142,
        "Square150x150Logo.png": 150,
        "Square284x284Logo.png": 284,
        "Square310x310Logo.png": 310,
    }
    for fname, sz in tauri_map.items():
        rounded_copy(dark_master, sz).save(TAURI_ICONS / fname)
    shutil.copy2(ico_path, TAURI_ICONS / "icon.ico")

    # 7. Sync Tauri tray/resource icons
    TAURI_RES.mkdir(parents=True, exist_ok=True)
    for name in tray_specs:
        shutil.copy2(OUT / "tray" / name, TAURI_RES / name)

    # 8. Sync Android mipmap PNGs
    for dens, sz in densities.items():
        mdir = ANDROID_RES / f"mipmap-{dens}"
        mdir.mkdir(parents=True, exist_ok=True)
        rounded_copy(dark_master, sz, 0.22).save(mdir / "ic_launcher.png")
        circle_copy(dark_master, sz).save(mdir / "ic_launcher_round.png")

    # 9. Write kit README
    (OUT / "README.md").write_text(
        """# TinyVoice Icons

Finalized brand mark: **Waveform Spark** — 5 symmetrical rounded capsule bars in a diamond peak.

- **Primary (default):** **Mono Titanium** (`#222328 -> #070709` obsidian + `#FFFFFF -> #71717A` silver-platinum bars)
- **Light companion:** **Light Ink** (`#FFFFFF -> #E8ECF0` porcelain + `#3F3F46 -> #09090B` solid ink bars)

## Structure
- `svg/` — lossless masters (`tinyvoice.svg`, `tinyvoice-dark.svg`, `tinyvoice-light.svg`, `tinyvoice-monochrome.svg`)
- `png/` — primary Mono Titanium PNGs (`16`–`1024px`)
- `png-light/` — light Ink companion PNGs (`16`–`1024px`)
- `windows/icon.ico` — multi-resolution Windows icon (`16`–`256px`)
- `tray/` — monochrome tray icons for light/dark panels + status badge icons (`warning`, `recording`, `transcribing`)
- `android/` — `mdpi`–`xxxhdpi` launcher/round PNGs, Play Store `512px`, adaptive foreground & monochrome layers

Regenerate everything with:
```bash
python3 scripts/generate-icons.py
```
""",
        encoding="utf-8",
    )

    print("Generated finalized TinyVoice icon kit (Mono Titanium + Light Ink).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
