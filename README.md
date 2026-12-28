# TinyVoice

Private, offline, cross-platform voice dictation (`dev.shadCT.tinyvoice`) powered exclusively by **TinyASR v10** (CPU-only).

## Platforms
1. **Linux desktop** (`src/`, `src-tauri/`): Lean Tauri v2 + React shell backed by `core/tinyvoice-core`'s isolated worker process (`60s` default idle exit reclaims 100% of worker RSS), packaged as a single `.deb` (`~6.2 MiB`), with:
   - Interactive keyboard shortcut recorder (`Meta` / `Win` supported) + automatic live KDE `kglobalaccel` registration & Wayland `--toggle-dictation` launcher.
   - Native Wayland auto-paste via `org.freedesktop.portal.RemoteDesktop` (keyboard-only, one-time approval, zero `sudo` / `input` group) plus `wtype` / `dotool` / `ydotool` / X11 fallbacks.
   - **20 live draggable floating overlays** with visual preview picker in Settings, real live transcription preview, and voice-reactive bars.
   - Idle unload configurable in **minutes** (`1–60 min`).
2. **Android voice keyboard** (`android/`, `core/tinyvoice-jni/`): Native Kotlin `InputMethodService` (`minSdk = 29`, `arm64-v8a` / `x86_64`), direct-buffer audio capture, big-core pinning (`low_cpu = true`), `insert only on stop`, `30s` idle unload.
3. **Windows desktop** (`src/`, `src-tauri/`): Tauri MSI/NSIS packaging config ready (pending physical Windows build/QA).

## Repository layout
- `core/tinyvoice-core/` — shared Rust engine adapter, pinned 38-pack catalog, install receipts, resumable downloader, bounded audio normalizer, TinyLID, and process-isolated worker.
- `core/tinyvoice-cli/` — offline CLI for live/file decode, download, install, LID, stdio worker, and stress testing.
- `core/tinyvoice-bench/` — desktop and Android (`adb`) TinyASR v10 benchmark harness.
- `core/tinyvoice-jni/` — panic-safe C ABI staticlib for Android JNI.
- `android/` — Android Studio / Gradle Kotlin IME and Settings app.
- `catalog/tinyasr-packs.json` — pinned official TinyASR manifest (`7a22af6ecb5b28aab96afb92be6b528b079a4d7d`).
- `vendor/tinyasr/` — pinned TinyASR v10 source snapshot (`39021c5372df3d311c9968583c60331e03ab097b`).
- `src/` & `src-tauri/` — desktop UI (React + Tailwind v4) and Rust shell (Tauri v2).
- `assets/icons/` — finalized **Waveform Spark** icon kit (**Mono Titanium** primary + **Light Ink** companion: SVG, PNG `16–1024px`, Windows `.ico`, Android adaptive mipmaps, tray states).
- `docs/spec/` & `docs/notes/` — version-controlled specs, `QUESTIONS.md`, and phase notes.
- `scripts/` — catalog generator, icon generator, smoke tests, phone benchmark, and Android APK builder.

## Key defaults
- Audio stays on device; no cloud API, no telemetry, no account.
- Linux KDE shortcut: `Super+O` by default. Settings shows **Active globally** only after KDE confirms the binding is active; a conflict appears below the shortcut recorder so you can choose another combination.
- Manual language selection by default (TinyLID auto-detection opt-in for file transcribe).
- History **off** by default; no audio persisted.
- Insert only on stop (cancel discards everything).
- Decompression cap: `128 MiB` with SHA-256 verification and `.receipt.json` install seals.

## KDE shortcut troubleshooting

Run TinyVoice once after installing an update so it can register its launcher with KDE. In Settings, check the **Active globally** badge or the error below the shortcut recorder. A saved key combination alone does not mean KDE is dispatching it. The tray remains available for starting and stopping dictation while you change a conflicting binding.

## GitHub Actions

The workflow template is in `docs/workflows/build-tinyvoice.yml`. To enable it from GitHub's website, create `.github/workflows/build-tinyvoice.yml` on the repository's `main` branch and paste in the template. It runs core checks, builds unsigned Android APKs and Windows CLI binaries, and can also be run manually from the Actions tab. No repository secrets are required for these unsigned builds.

## Common commands
```bash
# Build Linux desktop .deb (requires Tauri Linux -dev packages)
pnpm install
pnpm tauri build --bundles deb

# Core tests & catalog verification
cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline
python3 scripts/generate-tinyasr-catalog.py --check
bash scripts/phase1-smoke.sh

# Regenerate icons
python3 scripts/generate-icons.py

# Android APK (arm64-v8a)
bash scripts/build-android.sh
```

## License & notices
Combined distribution license: **GPL-3.0-or-later**. See [LICENSE](LICENSE), [NOTICE.md](NOTICE.md), and [vendor/tinyasr/LICENSE](vendor/tinyasr/LICENSE).
