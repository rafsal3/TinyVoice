# TinyVoice Icons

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
