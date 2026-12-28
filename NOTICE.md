# Third-Party Notices & Attribution — TinyVoice

**TinyVoice** is an independent, offline, CPU-only cross-platform voice dictation application distributed under **GPL-3.0-or-later** (see [LICENSE](LICENSE)).

## Components & Attribution

1. **TinyASR v10** (`vendor/tinyasr`, commit `39021c5372df3d311c9968583c60331e03ab097b`)
   - License: **GPL-3.0-or-later** — see [vendor/tinyasr/LICENSE](vendor/tinyasr/LICENSE).
   - Upstream: https://github.com/dkaraush/tinyasr
   - Model files (`TelegramMessenger/TinyASR`, pinned revision `7a22af6ecb5b28aab96afb92be6b528b079a4d7d`):
     model card states `GPL-3.0`; source README states `GPL-3.0-or-later`.
     Training data attribution: **YODAS v3** (ESPnet, **CC BY 3.0** — https://creativecommons.org/licenses/by/3.0/).
     Uzbek model collaboration credit: kotib.ai.

2. **Silero VAD** (`silero_vad.onnx`, pinned revision `7a22af6ecb5b28aab96afb92be6b528b079a4d7d`)
   - License: **MIT** — https://github.com/snakers4/silero-vad

3. **Desktop & UI dependencies**
   - Built with Tauri v2 (Apache-2.0 / MIT), React (MIT), Tailwind CSS (MIT), Lucide Icons (ISC), `cpal` (Apache-2.0), `enigo` (MIT), `arboard` (MIT / Apache-2.0), `hound` (Apache-2.0), and `zbus` (MIT).

## Source Availability
When distributing TinyVoice binaries publicly under **GPL-3.0-or-later**, provide the complete corresponding source code, the pinned model catalog manifest (`catalog/tinyasr-packs.json`), build scripts (`scripts/`), this notice file, [LICENSE](LICENSE), and [vendor/tinyasr/LICENSE](vendor/tinyasr/LICENSE).
