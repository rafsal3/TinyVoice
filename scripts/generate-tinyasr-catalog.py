#!/usr/bin/env python3
"""Generate catalog/tinyasr-packs.json from pinned Hugging Face model-tree metadata.

Only compressed sizes and SHA-256 digests published in the pinned official model tree are
written here. Decompressed digests are recorded only for assets actually unpacked and hashed
from that pinned revision; remaining assets rely on install receipts after verified download.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

ENGINE_REVISION = "39021c5372df3d311c9968583c60331e03ab097b"
MODEL_REVISION = "7a22af6ecb5b28aab96afb92be6b528b079a4d7d"
API_VERSION = 10
LICENSE = "GPL-3.0"
BASE_URL = f"https://huggingface.co/TelegramMessenger/TinyASR/resolve/{MODEL_REVISION}/models/"

# Verified locally from unpacked files at MODEL_REVISION.
VERIFIED_UNPACKED = {
    "silero-vad": (
        2204103,
        "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
    ),
    "tiny-lid": (
        4443098,
        "fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc",
    ),
    "en-ru-uk": (
        38257705,
        "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
    ),
    "ta-te-kn-ml": (
        43324246,
        "f00f25e36f8c93b2fa5dc013551082da6084efc23154eab9f60aaf35500659e4",
    ),
}

# Verified directly in loaded TinyASR v10 model headers (Models::langs()).
HEADER_VERIFIED_PACKS = {"en-ru-uk", "ta-te-kn-ml"}

# Explicit language overrides where upstream docs/headers require variant codes.
# tinyasr.h and src/lid/mod.rs explicitly require ku-Kurmanji / ku-Sorani for ku.tzf.
LANGUAGE_OVERRIDES = {
    "ku": ["ku-Kurmanji", "ku-Sorani"],
}

COMPANION_IDS = {
    "silero_vad.onnx.gz": ("required", "silero-vad"),
    "tinylid.bin.gz": ("required", "tiny-lid"),
    "tinypar.tpar.gz": ("optional", "tiny-par"),
}

DISPLAY_NAMES = {
    "am": "Amharic",
    "ar": "Arabic",
    "be": "Belarusian",
    "bg-sr-hr-bs-sl-mk": "South Slavic (Bulgarian, Serbian, Croatian, Bosnian, Slovenian, Macedonian)",
    "bn": "Bengali",
    "el": "Greek",
    "en-es-it-pt": "English, Spanish, Italian, Portuguese",
    "en-fa": "English, Persian",
    "en-km": "English, Khmer",
    "en-ru-uk": "English, Russian, Ukrainian",
    "fa": "Persian",
    "fr-de": "French, German",
    "gu-bn-pa-si-or-as": "Gujarati, Bengali, Punjabi, Sinhala, Odia, Assamese",
    "he": "Hebrew",
    "hi-mr-ur": "Hindi, Marathi, Urdu",
    "hu-fi-et": "Hungarian, Finnish, Estonian",
    "id-ms": "Indonesian, Malay",
    "ja": "Japanese",
    "ka-hy": "Georgian, Armenian",
    "kk-ky": "Kazakh, Kyrgyz",
    "ko": "Korean",
    "ku": "Kurdish (Kurmanji, Sorani)",
    "lt-lv": "Lithuanian, Latvian",
    "mn": "Mongolian",
    "my": "Burmese",
    "nl-sv-no-da-is-af": "Dutch, Swedish, Norwegian, Danish, Icelandic, Afrikaans",
    "pl-cs-sk": "Polish, Czech, Slovak",
    "ro-sq": "Romanian, Albanian",
    "ta-te-kn-ml": "Tamil, Telugu, Kannada, Malayalam",
    "tg": "Tajik",
    "th-lo": "Thai, Lao",
    "tk": "Turkmen",
    "tr-az": "Turkish, Azerbaijani",
    "tt-ba": "Tatar, Bashkir",
    "uz": "Uzbek",
    "vi": "Vietnamese",
    "yue": "Cantonese",
    "zh": "Chinese",
}

PRIORITY_ORDER = ["en-ru-uk", "ta-te-kn-ml", "hi-mr-ur"]


def build_asset(asset_id: str, filename: str, size: int, sha256: str) -> dict:
    entry = {
        "id": asset_id,
        "filename": filename,
        "bytes": size,
        "sha256": sha256,
        "url": BASE_URL + filename,
    }
    if asset_id in VERIFIED_UNPACKED:
        unpacked_bytes, unpacked_sha = VERIFIED_UNPACKED[asset_id]
        entry["unpackedBytes"] = unpacked_bytes
        entry["unpackedSha256"] = unpacked_sha
    return entry


def generate(tree_path: Path) -> dict:
    entries = json.loads(tree_path.read_text(encoding="utf-8"))
    required_assets: list[dict] = []
    optional_assets: list[dict] = []
    packs: list[dict] = []

    for item in entries:
        rel_path = item["path"]
        if not rel_path.startswith("models/"):
            continue
        filename = rel_path.removeprefix("models/")
        lfs = item.get("lfs") or {}
        sha256 = lfs.get("oid")
        size = int(item["size"])
        if not sha256 or len(sha256) != 64 or lfs.get("size") != size:
            raise ValueError(f"missing or inconsistent LFS digest for {rel_path}")

        if filename in COMPANION_IDS:
            kind, asset_id = COMPANION_IDS[filename]
            asset = build_asset(asset_id, filename, size, sha256)
            if kind == "required":
                required_assets.append(asset)
            else:
                optional_assets.append(asset)
            continue

        if not filename.endswith(".tzf.gz"):
            raise ValueError(f"unexpected model entry: {rel_path}")

        pack_id = filename.removesuffix(".tzf.gz")
        languages = LANGUAGE_OVERRIDES.get(pack_id, pack_id.split("-"))
        pack = {
            "id": pack_id,
            "filename": filename,
            "displayName": DISPLAY_NAMES.get(pack_id, pack_id),
            "languages": languages,
            "languagesSource": (
                "model_header" if pack_id in HEADER_VERIFIED_PACKS else "pack_filename"
            ),
            "bytes": size,
            "sha256": sha256,
            "url": BASE_URL + filename,
        }
        if pack_id in VERIFIED_UNPACKED:
            unpacked_bytes, unpacked_sha = VERIFIED_UNPACKED[pack_id]
            pack["unpackedBytes"] = unpacked_bytes
            pack["unpackedSha256"] = unpacked_sha
        packs.append(pack)

    required_assets.sort(key=lambda a: ["silero-vad", "tiny-lid"].index(a["id"]))
    optional_assets.sort(key=lambda a: a["id"])
    packs.sort(
        key=lambda p: (
            PRIORITY_ORDER.index(p["id"]) if p["id"] in PRIORITY_ORDER else len(PRIORITY_ORDER),
            p["id"],
        )
    )

    if len(packs) != 38 or len(required_assets) != 2 or len(optional_assets) != 1:
        raise ValueError(
            f"unexpected catalog counts: packs={len(packs)} required={len(required_assets)} optional={len(optional_assets)}"
        )

    return {
        "schemaVersion": 1,
        "engine": "tinyasr",
        "engineRevision": ENGINE_REVISION,
        "modelRevision": MODEL_REVISION,
        "apiVersion": API_VERSION,
        "license": LICENSE,
        "requiredAssets": required_assets,
        "optionalAssets": optional_assets,
        "packs": packs,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tree",
        type=Path,
        default=Path(".cache/tinyasr/model-tree.json"),
        help="Path to pinned Hugging Face model-tree JSON",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=Path("catalog/tinyasr-packs.json"),
        help="Output catalog JSON path",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Fail if existing catalog differs from generated output",
    )
    args = parser.parse_args()
    catalog = generate(args.tree)
    rendered = json.dumps(catalog, indent=2, ensure_ascii=False) + "\n"
    if args.check:
        current = args.out.read_text(encoding="utf-8")
        if current != rendered:
            raise SystemExit(f"{args.out} is out of date; re-run generate-tinyasr-catalog.py")
        print(f"catalog OK: {len(catalog['packs'])} packs, {len(catalog['requiredAssets'])} required, {len(catalog['optionalAssets'])} optional")
        return 0
    args.out.write_text(rendered, encoding="utf-8")
    print(f"wrote {args.out}: {len(catalog['packs'])} packs, {len(catalog['requiredAssets'])} required, {len(catalog['optionalAssets'])} optional")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
