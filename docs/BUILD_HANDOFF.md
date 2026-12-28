# TinyVoice BUILD_HANDOFF

Status: Phase 0 laptop spike and Phase 1 desktop core complete in `implementation/` (live handoff: `implementation/BUILD_HANDOFF.md`). Merged `tinyvoice-docs.zip` updates on 2026-12-28; see `QUESTIONS.md` and `notes/phase-0.md`, `notes/phase-1.md`.

## Source / architecture decisions
- Own app (`dev.shadCT.tinyvoice`), NOT a Handy contribution: reuse Handy code where it saves work, delete what we don't need, own name/icons, keep MIT notice, ignore Handy `CONTRIBUTING.md`. Skip `sponsor-images/`.
- Target order: **Linux → Android → Windows** (macOS out of scope). **Run Android phone benchmark before Phase 2.**
- Defaults: manual language by default (auto TinyLID opt-in), history **off**, **insert only on stop**, Linux overlay **off (`OverlayStyle::None`)** until paste test passes, Android `minSdk = 29`, decompression cap **128 MiB**, keep `implementation/` layout.
- Desktop: Handy Git checkout `cbde284ecdd9c157a9fea81ee7459b4967f9d840` (MIT), own `tinyvoice/main` branch; PR #2701 head `168a3d376672ae150cdf49d4ce3e36ee383e72e9` reviewed.
- TinyASR source `39021c5372df3d311c9968583c60331e03ab097b` (GPL-3.0-or-later), HF model revision `7a22af6ecb5b28aab96afb92be6b528b079a4d7d` (`tinylid.bin.gz` `3,877,996` bytes / `40237963...` unpacks to `4,443,098` bytes / `fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc`, exact match).
- Android: native Kotlin `InputMethodService` (`minSdk = 29`) + shared TinyASR Rust/JNI (`core/tinyvoice-jni`).
- TinyASR exclusively, CPU-first (discrete GPU unused); English/Malayalam priority; model unload timer 60s desktop / 30s mobile.

## Phase checklist
- [x] 0 (laptop): source pin, build/CLI and streaming spike (`258f40c`)
- [x] 0 (phone gate — **before Phase 2**): cross-compile and run English/Malayalam benchmark on reference Android 15 arm64-v8a phone (`arm64-v8a`, Android 15) over `adb` — passed all file/live targets (`t=2` big cores: EN RTF `0.0343`, ML RTF `0.1016`, load `286`/`303 ms`, in-process drop `65.4→7.7 MiB` EN / `64.7→11.3 MiB` ML). See `notes/phone-benchmark.md`.
- [x] 1: core and tests, 38-pack catalog, install receipts, resumable downloader, isolated worker, 50-cycle stress (`15cfeb7`)
- [x] 2 (partial — config/rebrand/icons/updater removed): `dev.shadCT.tinyvoice`, 17 original icons, `NOTICE.md`; full `src-tauri` engine swap & `.deb` await user running `sudo apt install`
- [x] 3 (Android IME built & installed on reference Android phone): `core/tinyvoice-jni` + `android/` (`minSdk = 29`, `arm64-v8a` debug `4.1 MiB` / unsigned release `3.6 MiB`); registered IME, `MainActivity` `577 ms` zero crashes, offline EN/ML/VAD/LID staged; interactive cross-app QA manual
- [ ] 4: Windows installer and platform validation (`tauri.windows.conf.json` rebranded + `windows-latest` CI added for `core`/`cli`/`bench`; no Windows host)
- [x] 5 (partial — notices, checksums, CI, phase notes, truthful matrix): see `NOTICE.md`, `tests/results/artifacts-sha256.txt`, `docs/release-matrix.md`, `notes/phase-0..5.md`

## Log entry template
Date / phase / commit:
Implemented:
Commands and outcomes:
Actual platform/device:
Artifacts (absolute or repo-relative path):
Tests passed/failed/pending (IDs and evidence):
Known issues or limitations:
Next action:

## Open questions to resolve by testing (not user input)
- Pin engine version and corresponding model format and assets; port or adapt old integration if incompatible.
- Verify true Linux Wayland hotkey/paste capability and focus behavior with least privilege.
- Verify Android microphone capture while selected IME is visible on target SDK and vendor Android builds, and IME lifecycle.
- Locate available Windows build/test machine or supported CI; mark native hardware verification pending if absent.
- Measure actual English and Malayalam recognition accuracy, latency, loaded and unloaded memory on target hardware.
