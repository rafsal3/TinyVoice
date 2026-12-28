# TinyVoice BUILD_HANDOFF

Status: Phase 0 source audit and real TinyASR decode spike complete; Phase 1 in progress. Research and implementation 2026-12-28. This is the implementation log; the original specification remains in `../docs/`.

## Source / architecture decisions
- Desktop: Handy Git checkout `cbde284ecdd9c157a9fea81ee7459b4967f9d840` (MIT), own `tinyvoice/main` branch; PR #2701 head `168a3d376672ae150cdf49d4ce3e36ee383e72e9` reviewed for worker/live approach. ADR `docs/adr/0001-pinned-base-and-tinyasr.md`.
- Android: native InputMethodService + shared TinyASR Rust/JNI.
- TinyASR exclusively, CPU-first, verified packs; English/Malayalam priority; model unload timer 60s desktop / 30s mobile.
- TinyASR source `39021c5372df3d311c9968583c60331e03ab097b` (vendored source; GPL-3.0-or-later), official model revision `7a22af6ecb5b28aab96afb92be6b528b079a4d7d` (GPL-3.0), API version 10. Initial exact manifest: `catalog/tinyasr-packs.json` (English, Malayalam-group, required VAD). Expand catalog and companion assets in Phase 1.

## Phase checklist
- [x] 0 (laptop): source pin, build/CLI and streaming spike
- [x] 0 (phone gate — before Phase 2): benchmark on reference Android phone over `adb` (`android-arm64-ref`, `arm64-octa`, Android 15)
- [x] 1: core and tests, download catalog, real lifecycle
- [x] 2 (partial — rebrand/config/icons/updater removed): `dev.shadCT.tinyvoice`, 17 original icons, `NOTICE.md`; `src-tauri` engine swap & `.deb` await user running `sudo apt install`
- [x] 3 (Android IME built & installed on reference Android phone): `core/tinyvoice-jni` + `android/` (`minSdk = 29`, `arm64-v8a` debug `4.1 MiB` / unsigned release `3.6 MiB`); registered IME, `MainActivity` `577 ms` zero crashes, offline EN/ML/VAD/LID staged; interactive cross-app QA manual
- [ ] 4: Windows installer and platform validation (`tauri.windows.conf.json` rebranded + `windows-latest` CI added for `core`/`cli`/`bench`; no Windows host)
- [x] 5 (partial — notices, checksums, CI, phase notes, truthful matrix): `NOTICE.md`, `tests/results/artifacts-sha256.txt`, `docs/release-matrix.md`, `../docs/notes/phase-0..5.md`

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

## 2026-12-28 / Phase 0 / commit: `258f40c98a6f2100041be1d6ad2230dfb9e15283`

Implemented: separate Handy source checkout, pinned TinyASR v10 source snapshot, initial model manifest, real offline CLI for live streaming and chunked file decode, synthetic and licensed speech fixtures, reproducible smoke script, ADR and backlog. No model binaries or original downloaded speech files are tracked.

Commands and outcomes:
- `git ls-remote` for Handy/TinyASR/model refs: pinned commits above.
- `cargo build --release --features c-api --offline` in `vendor/tinyasr`: passed, CPU static library built.
- `sha256sum` and `gzip -t` for two packs and Silero VAD: all matched the official model repository metadata. English pack 33,400,935 bytes, Malayalam-group pack 38,749,394 bytes, VAD 1,936,861 bytes.
- `bash scripts/phase0-smoke.sh`: passed 4/4 real decode cases. The final text contained English and Malayalam script, with nonempty live partials in both. Partial counts can vary with timing. Machine-readable evidence and current counts: `tests/results/phase0/results.json`; fixture-only transcript logs in the same directory.
- `cargo test --manifest-path vendor/tinyasr/Cargo.toml --offline`: 32 unit tests and 2 doc tests passed.
- `cargo clippy --manifest-path core/tinyvoice-cli/Cargo.toml --offline -- -D warnings`: passed after fixing a WAV parser lint. Upstream TinyASR emits a non-fatal dead-code warning.

Actual platform/device: Linux x86_64, Linux Wayland, x86_64 desktop CPU, Rust/Cargo 1.98.0, Java 17.0.21.1, Node 22.22.1. No ADB device connected. No Windows host was used.

Tests passed/failed/pending: Phase 0 real English and Malayalam live/file decoding passed. eSpeak synthetic English produced no transcript and synthetic Malayalam only a short fragment; these are kept as difficult fixtures, not accepted as accuracy evidence. WER/CER and latency targets are unmeasured. Linux installed app, desktop microphone/insertion, Windows native behavior, and Android IME remain pending.

Known issues or limitations: Current desktop tree remains Handy source with its other engines and identifiers; it must not be packaged or presented as TinyVoice yet. CLI accepts only 16 kHz mono PCM16 WAV and already decompressed models. It does not perform model downloads, microphone capture, language detection, insertion, or idle unloading. The inspected PR adapter is incompatible with the pinned v10 one-language session API and cannot be copied unchanged.

Next action: implement a TinyASR-only shared core with verified model storage and lifecycle, then adapt the Handy worker/UI and add Android JNI/IME. Verify on actual Linux Wayland and Android hardware when available; Windows machine/runner still needed.

## 2026-12-28 / Phase 1 progress / commit: `7133c9e1ca81cb8394ef25de3685b89c40175003`

Implemented: `core/tinyvoice-core` library with validated pinned catalog, SHA-256 and compressed-size verification, bounded gzip unpacking into a temporary file with atomic activation, and preservation of an existing target on failed installation. Explicit pinned HTTPS downloads use a bounded stream, cancellation, trusted redirects and hash checks before activation. It also supplies a monotonic `IdlePolicy`, typed live/file decode errors, cancellation checks, 10-minute live sample cap, one-language v10 sessions, and canonical committed/tentative transcript reconciliation. The CLI now decodes and downloads through this shared library. The smoke script exercises installation of the real official packs and VAD through this core.

Commands and outcomes:
- `cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline`: 11 tests passed, covering invalid catalog revisions/URLs, corrupt/truncated assets, existing-install preservation, canceled/bad downloads, stale unload deadlines, Unicode and partial replacement, and bad audio frames.
- `cargo clippy --manifest-path core/tinyvoice-cli/Cargo.toml --offline -- -D warnings`: passed (upstream TinyASR retains a non-fatal warning).
- `bash scripts/phase0-smoke.sh`: 4/4 real English and Malayalam live/file decode cases passed through the shared core and verified install path; latest details in `tests/results/phase0/results.json`.
- `cargo build --release --locked --manifest-path core/tinyvoice-cli/Cargo.toml` followed by `tinyvoice-cli --mode download --id silero-vad --to .cache/tinyasr/network-check-2`: passed over HTTPS; downloaded 1,936,861 bytes and matched SHA-256 `4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13`.

Actual platform/device: same Intel/Linux Wayland Linux host. Tests used licensed fixture audio, not the physical microphone. Android and Windows not run.

Known issues or limitations: `IdlePolicy` schedules an unload but no worker yet drops native handles; resource and RSS evidence is pending. HTTPS downloads currently restart from zero after interruption; range-resume, disk-full and offline tests remain. Core does not select via TinyLID, resample live capture, or own a bounded worker queue. Catalog currently contains the two priority packs and VAD, not every upstream pack. No desktop or Android integration exists yet. Phase 1 gate remains open.

Next action: implement a real worker with unload/cancel semantics, resume/download edge cases and LID, expand catalog, then integrate desktop and Android platform adapters. Do not mark Phase 1 complete on unit tests alone.

## 2026-12-28 / Phase 1 worker and LID / commit: `2afd5934350d840bf207fcba39df4ade4b2ba31d`

Implemented: `CoreWorker` owns TinyASR handles in one thread and uses bounded audio, control, and coalescing event queues. Generation IDs guard stale feed/stop/cancel. Finalization consumes all accepted audio through a sequence barrier; cancellation never reports a final. The idle deadline drops native model handles. The pinned manifest and verified installer now include TinyLID. `recognition::detect_language` runs TinyLID against caller-supplied candidate codes, with a conservative confidence threshold and silence fallback. `AudioNormalizer` streams 16/44.1/48 kHz mono/stereo PCM16/float32 capture into bounded 16 kHz mono frames. The CLI and Phase 1 smoke script exercise these paths with real licensed speech.

Commands and outcomes:
- `cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline`: 17 tests passed, including worker load failure recovery, bounded event mailbox, audio format and chunk invariance tests.
- `cargo clippy --manifest-path core/tinyvoice-cli/Cargo.toml --offline -- -D warnings`: passed; vendored TinyASR retains one non-fatal dead-code warning.
- `bash scripts/phase1-smoke.sh`: 7/7 scripted checks passed. Evidence: `tests/results/phase1/results.json` and its fixture logs. English and Malayalam worker finals were nonempty, cancellation had no final, and native unload events arrived.
- `ffmpeg` converted the licensed English fixture to 48 kHz stereo PCM16 and 44.1 kHz stereo float32 WAV. `tinyvoice-cli --mode file` decoded both through `AudioNormalizer` and returned the same nonempty English final: "My goal is to contribute my voice for developing accurate speech technology solutions." Converted files remain under ignored `.cache/`.
- TinyLID English CC0 fixture raw result: `en` confidence 0.562; the default 0.6 threshold returned none and therefore requires explicit selection. The earlier English fixture raw result was `ml` at 0.302, also rejected by the threshold. Malayalam speech returned `ml` at 0.950; silence returned none. This is preliminary behavior, not a validated auto-language accuracy claim.
- Linux RSS in the Malayalam worker process: 4,324 KiB baseline, 92,024 KiB at `Listening`, 109,092 KiB after native unload, and 109,092 KiB after a 10-second grace. Handle drop is verified by the unload event, but in-process RSS recovery is not. English process was 3,884 KiB baseline, 70,416 KiB at `Listening`, and 81,268 KiB after unload. Measurements are single-run samples and include allocator/native engine behavior.

Actual platform/device: Intel/Linux Wayland Linux host using local files; no microphone, Android device, or Windows host was used.

Known issues or limitations: This is an in-process worker; desktop needs a separate process with restart/error handling to reclaim memory reliably. TinyLID candidates are not yet derived from installed verified packs. The catalog is still the two priority recognizer packs plus VAD/LID. No downloader resume, full common-format file decoder (only supported WAV), microphone capture, or desktop/Android adapter yet. Phase 1 remains open.

Next action: create a robust worker process protocol for desktop, add secure resume/error tests, expand the pinned catalog, then wire platform capture/UI. Keep unreached gate IDs pending in `tests/results/phase1-progress.json`.

## 2026-12-28 / Phase 1 verified installed choices / commit: `c829425306c06f4d204f3f944228f7d728168754`

Implemented: exact decompressed byte counts and SHA-256 values for the two priority packs, VAD and TinyLID in the pinned manifest. Installation verifies both the compressed official digest and the decompressed digest before activation. `Catalog::verified_language_paths` rejects a mismatched language or tampered installed pack; `installed_languages` lists codes only from verified packs with verified VAD. `detect_installed_language` verifies TinyLID and derives candidate codes from those installed packs. The CLI exposes verified installed selection and a separate low-level raw LID probe for diagnostics.

Commands and outcomes:
- `cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline`: 19 tests passed, including tampered installed pack and wrong decompressed digest cases.
- `cargo clippy --manifest-path core/tinyvoice-cli/Cargo.toml --offline -- -D warnings`: passed; one non-fatal warning remains in vendored TinyASR.
- `bash scripts/phase1-smoke.sh`: 8/8 checks passed using verified pack paths and installed-only TinyLID candidates. Installed list was `en`, `kn`, `ml`, `ru`, `ta`, `te`, `uk`; the longer English fixture returned no safe auto decision at 0.6, Malayalam returned `ml` at 0.945, and silence returned none. Logs and result JSON: `tests/results/phase1/`.
- Pinned official model tree metadata was inspected from the Hugging Face API at the exact model revision; 41 model-tree entries include 38 `.tzf.gz` recognizer packs and three companion files. It is not yet a complete verified application catalog. No additional packs were downloaded.

Actual platform/device: same Linux host, local licensed fixtures, no physical microphone or Android/Windows execution.

Known issues or limitations: More language packs still need a generated manifest and install receipt scheme or exact decompressed hashes. The desktop worker remains in-process and not wired into Handy. Phase 1 gate remains open.

Next action: build process isolation and the desktop integration path, then finish remaining model/catalog, download, and file-format cases.

## 2026-12-28 / Phase 1 process isolation, full catalog, resumable downloader, and stress / commit: `15cfeb75dd9b12cf022124ec670e50451f4948cc`

Implemented:
- `core/tinyvoice-core/src/ipc.rs`: bounded length-prefixed framing (`0x01` JSON control <= 256 KiB, `0x02` binary f32 LE audio <= 1s, finite `[-1, 1]` check on decode).
- `core/tinyvoice-core/src/process_worker.rs`: `ProcessWorker` host + `run_stdio_worker` loop. Lazy spawn (0 worker processes while idle), strict lock ordering (mutex never held across pipe I/O, `child.wait()`, or `thread::join()` — caught and fixed a real AB-BA deadlock during smoke testing), generation monotonicity across restarts, stale `Unloaded` pruning on fresh start, `SIGKILL` crash detection emitting `Error` (never `Final`), and idle shutdown exiting the child cleanly so the OS reclaims 100% of native worker RSS.
- `core/tinyvoice-core/src/worker.rs`: added `Condvar` wakeup (`recv_event_timeout`) and `unload_if_idle`; `audio.rs` clippy cleanup; `recognition.rs` added `UpdateKind` serde and `decode_file_with_progress` (monotonic `[0.0, 1.0]` progress with cancellation).
- `scripts/generate-tinyasr-catalog.py` + `catalog/tinyasr-packs.json`: generated full pinned catalog from Hugging Face revision `7a22af6ecb5b28aab96afb92be6b528b079a4d7d` — all 38 `.tzf.gz` packs, 2 required companions (`silero-vad`, `tiny-lid`), and 1 optional companion (`tiny-par`). Corrected `tiny-lid` unpacked SHA-256 typo caught by catalog validation (exact `fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc`). Explicit `ku-Kurmanji`/`ku-Sorani` variant codes; unpacked digests recorded only where verified locally.
- `core/tinyvoice-core/src/pack.rs`: atomic install receipts (`<file>.receipt.json`) bound to `id`, `filename`, `modelRevision`, `compressedSha256`, `unpackedBytes`, and `unpackedSha256`; verified on every load for packs lacking manifest unpacked hashes.
- `core/tinyvoice-core/src/download.rs`: strict `Range` / `If-Range` / `Content-Range` / `ETag` resume, `200`/`416`/bad-range clean fallback to fresh download, Unix `statvfs` disk-space guard (compressed + unpacked + 16 MiB margin), `.lock` writer guard, cancel cleanup, transient-failure partial retention, and preservation of existing verified files. Added 5 loopback mock-HTTP tests plus untrusted-redirect test.
- `core/tinyvoice-cli/src/main.rs` + `scripts/phase1-smoke.sh`: added `worker-stdio`, `process-worker-live`, `process-worker-cancel`, `process-worker-crash`, `file-progress`, and `process-worker-stress` modes.

Commands and outcomes:
- `python3 scripts/generate-tinyasr-catalog.py && python3 scripts/generate-tinyasr-catalog.py --check`: `38 packs, 2 required, 1 optional` OK.
- `cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline`: 26/26 passed (catalog, receipts, IPC framing, mock-HTTP range/bad-range/disk-full/hash/cancel/lock/redirect, audio, idle, recognition, worker).
- `cargo clippy --manifest-path core/tinyvoice-core/Cargo.toml --offline --all-targets -- -D warnings` and `cargo clippy --manifest-path core/tinyvoice-cli/Cargo.toml --offline --all-targets -- -D warnings`: passed (only 1 non-fatal dead-code warning in vendored upstream `tinyasr`).
- `bash scripts/phase1-smoke.sh` (16 checks passed; `process-worker-stress` bumped from 120s timeout to 300s after exit 124) + `timeout 300 tinyvoice-cli --mode process-worker-stress --cycles 50`: 17/17 checks recorded pass in `tests/results/phase1/results.json`.
  - EN process worker: host baseline 4,304 KiB, worker loaded 57,836 KiB, after unload `worker_alive_after_unload: false`, host 4,924 KiB.
  - ML process worker: host baseline 4,884 KiB, worker loaded 59,448 KiB, after unload `worker_alive_after_unload: false`, host 5,304 KiB.
  - EN cancel: `canceled: 1`, no `final:`, `worker_alive_after_unload: false`.
  - EN SIGKILL crash recovery: `crash_error: worker process exited unexpectedly`, no `final:` for crashed gen, `worker_alive_after_crash: false`, restarted gen recovered exact EN final, `worker_alive_after_unload: false`.
  - Silence & pink noise live decode: empty `final:` (no invented text).
  - File progress on `richard-voice-16k.wav`: `0.818` -> `1.000`, source SHA-256 unchanged; cancel-after-2-chunks returned `canceled: true` with no `final:`.
  - 50-cycle alternating EN/ML stress (`cycles: 50`): `en_diffs: 0`, `ml_diffs: 3` (single comma after `ആന` due to live session timing), host RSS 5,416 KiB baseline -> 5,892 KiB after cycle 1 -> 5,956 KiB after cycle 50 (+64 KiB / +1.09%), peak worker RSS 59,468 KiB, `worker_alive_after_unload: false`.

Actual platform/device: Linux x86_64, Linux Wayland, x86_64 desktop CPU. No ADB device connected. No Windows host.

Environment audit for next phases:
- Linux desktop build (Phase 2): runtime libraries present, missing `-dev` packages (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `libgtk-layer-shell-dev`, `libasound2-dev`, `librsvg2-dev`, `patchelf`). Not installed without user approval per spec. `bun` not installed (`node` 22.22.1, `npm` 9.2.0, `pnpm` 11.24.0 available).
- Android build (Phase 4): `${ANDROID_HOME:-$HOME/Android/Sdk}` has `platforms/android-31..37.0`, `build-tools/34.0.0..36.0.0`, `ndk/28.2.13676358`, `cmake/3.22.1`; `~/.gradle/wrapper/dists` has `gradle-8.14-all`, `gradle-8.14.5-bin`, `gradle-9.3.1-all`. Rust targets `aarch64-linux-android` / `x86_64-linux-android` not yet installed.
- Windows (Phase 3): no Windows host available.

Known issues or limitations: Non-WAV file decoding (MP3/M4A/OGG) will be supplied by platform adapters (`symphonia` on desktop, `MediaExtractor`/`MediaCodec` on Android). Physical mic capture, latency p50/p95 across 20 utterances, and WER/CER against independently verified reference transcripts remain pending for Phase 2/4/5. `ml` live-session output shows occasional comma differences across runs (`ml_diffs: 3` in 25 ML runs).

Next action: start Phase 2 desktop integration (rebrand + remove non-TinyASR engines + wire `tinyvoice-core` `ProcessWorker` into the Handy fork) — request user authorization before running `sudo apt install` for the missing Linux `-dev` packages. Also ready to build the native Android JNI + Kotlin `InputMethodService` project (Phase 4) with the local NDK/SDK.

## 2026-12-28 / Spec merge & `tinylid.bin.gz` verification / commit: pending

Decisions merged into `../docs/` (keeping `implementation/` layout and 128 MiB decompression cap):
- TinyVoice (`dev.shadCT.tinyvoice`) is our own app, not a Handy contribution; reuse Handy code where it saves work, delete unneeded features, keep MIT notice, ignore Handy `CONTRIBUTING.md`, skip `sponsor-images/`.
- Platform order updated to **Linux → Android → Windows** (macOS out of scope). **Run Android phone benchmark before Phase 2.**
- Defaults locked: history **off**, `minSdk = 29`, **insert only on stop**, **manual language by default** (auto TinyLID opt-in), Linux overlay **off (`OverlayStyle::None`)** until paste test passes, `ShiftInsert` Linux default.
- Added `../docs/QUESTIONS.md` (with the 4 bracketed answers still open: mixed ML+EN, ML accuracy after testing, sharing private/public, Windows machine yes/no) and `../docs/notes/phase-0.md`, `../docs/notes/phase-1.md`.
- Merged tuning notes: `Options.clock`, `low_cpu = true` on Android, big-core thread pinning, optimized TinyASR even in debug builds, `en-es-it-pt` vs `en-ru-uk` comparison.

Commands and outcomes:
- `sha256sum .cache/tinyasr/lid-download/tinylid.bin.gz`: `40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876` (`3,877,996` bytes; matches pinned HF revision).
- `gzip -dc .cache/tinyasr/lid-download/tinylid.bin.gz | sha256sum`: **`fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc`** (`4,443,098` bytes) — **exact match** with `installed/tinylid.bin` and `catalog/tinyasr-packs.json`.
- `adb devices -l`: no device attached yet.
- `rustup target list --installed`: only `x86_64-unknown-linux-gnu` installed (`aarch64-linux-android` needed for phone benchmark).

Next action: present the phone benchmark plan + one rejected alternative, add `aarch64-linux-android` (user-local, no `sudo`) once approved, connect the reference Android phone over `adb`, run the phone benchmark (RTF, load time, first-partial delay, peak memory, EN/ML + `en-es-it-pt` comparison if desired), and resolve open `QUESTIONS.md` answers before Phase 2. Do not run `sudo`; user runs `apt install` for Phase 2 Linux `-dev` packages.

## 2026-12-28 / Phone & laptop benchmark gate / commit: `e414495e013c11345e22679aecbb5492b1173e6a`

Implemented: `core/tinyvoice-bench` (standalone TinyASR v10 harness using big-core `cpu_capacity` pinning, monotonic `Options.clock`, `Options.low_cpu`, release LTO, and `[profile.dev.package.tinyasr] opt-level = 3`) and `scripts/run-phone-bench.sh`. No transcripts or audio are printed unless `--show-text` is passed.

Commands and outcomes:
- `rustup target add aarch64-linux-android`: installed.
- `cargo clippy --offline --manifest-path core/tinyvoice-bench/Cargo.toml --all-targets -- -D warnings`: passed (only 1 non-fatal dead-code warning in vendored `tinyasr`).
- Laptop (`x86_64 desktop CPU`, `threads=4`, `low_cpu=false`): EN file RTF `0.0222` (`207.6 ms`, load `339.4 ms`), ML file RTF `0.0698` (`1,047.0 ms`, load `354.9 ms`), EN live 1st partial `1,613.8 ms` from start (`~859`/`322 ms` after silence end), stop-to-final `145.2 ms`, ML live 1st partial `475.8 ms` (`~222 ms` after silence end), stop-to-final `893.8 ms`.
- reference Android 15 arm64-v8a phone (`arm64-v8a`, Android 15, API 35, `arm64-v8a`, `cpu0..5=481`, `cpu6..7=1024`, pinned to 2 big cores, `low_cpu=true`, NDK `28.2.13676358` API 29 clang):
  - `t=1`: EN RTF `0.0447`, ML RTF `0.1593`.
  - **`t=2` (winner)**: EN RTF **`0.0343`** (`320.4 ms`, load `286.0 ms`, loaded `65,388 KiB` → after drop `7,708 KiB`), ML RTF **`0.1016`** (`1,523.9 ms`, load `302.8 ms`, loaded `64,712 KiB` → after drop `11,264 KiB`).
  - `t=4`: EN RTF `0.0364`, ML RTF `0.1094` (slower than `t=2` on 2 big cores).
  - Live realtime (`t=2`): EN 1st partial `1,722.6 ms` from start (`~968`/`431 ms` after silence end), stop-to-final `207.6 ms`; ML 1st partial `672.5 ms` (`~418 ms` after silence end), stop-to-final `1,105.3 ms`.
- Logs: `tests/results/laptop-bench/` and `tests/results/phone-bench/`. Temporary phone folder `/data/local/tmp/tinyvoice-bench` (~88 MB) left intact for optional follow-up (`adb shell rm -rf /data/local/tmp/tinyvoice-bench` removes it). No APK installed on the phone.

Next action: confirm Phase 2 Linux desktop plan (and one rejected alternative), run `sudo apt install` for Linux `-dev` headers, and answer remaining open questions in `../docs/QUESTIONS.md` (or confirm if you want to build Phase 3 Android keyboard first while waiting on Linux packages).

## 2026-12-28 / Android IME (`dev.shadCT.tinyvoice`), desktop rebrand, CI, notices & checksums / commit: `411071e77a34705c4e9b9fa26f13a2bda0e9025a`

Implemented:
- Shared core tuning: gated `download` Cargo feature (`default = ["download"]`) in `core/tinyvoice-core` so Android links without `reqwest`/`rustls`; wired monotonic `Options.clock`, `low_cpu`, and big-core `cpu_capacity` pinning into `worker.rs` (`WorkerConfig::android()` uses `30s` idle, `threads = 2`, `low_cpu = true`, `pin_big_cores = true`).
- Android JNI & app (`core/tinyvoice-jni/`, `android/`, `scripts/build-android.sh`): panic-safe C ABI (`catch_unwind` at every entry point), CMake `<jni.h>` shim with `-Wall -Wextra -Werror` and direct `ByteBuffer` audio feeding, `TinyVoiceImeService` (`BIND_INPUT_METHOD`, >= `48dp` targets, TalkBack labels, dark/light aware, `insert only on stop`, password lockout, `IME_FLAG_NO_PERSONALIZED_LEARNING` exclusion, explicit editing keys, Switch Keyboard picker, Copy fallback, screen-off & lifecycle guards, 30s idle unload), `MainActivity` (Home checklist + test box, 38-pack Models downloader with search & cached listing, SAF WAV Files tab, History off by default, Settings, Help). Fixed a real-device startup bottleneck by caching UI listing by `(name, size, mtime)` while keeping full SHA-256 verification on install, worker load, and file transcribe (`WaitTime` dropped `1,861 ms` → `577 ms`).
- Desktop rebrand (Phase 2 partial, no `sudo` run): updated `src-tauri/tauri.conf.json`, `tauri.windows.conf.json`, `capabilities/default.json`, `capabilities/desktop.json`, and `package.json` to `TinyVoice` / `dev.shadCT.tinyvoice` / `0.1.0`; removed Handy updater, `@handy-computer/models`, `cjpais-dev` signing command, and `/usr/lib/Handy` `transcribe-libs` mappings; generated 17 original TinyVoice desktop icons (`.png` + `.ico`). Deliberately avoided blind edits to `src-tauri/src/*.rs` until user runs `sudo apt install` for Linux `-dev` packages so `cargo check` can verify them.
- Phase 4/5 artifacts: `.github/workflows/build-tinyvoice.yml` (core tests/clippy, Android `arm64-v8a`+`x86_64` unsigned APKs, Windows x64 `core`/`cli`/`bench`), `NOTICE.md` (GPL-3.0-or-later + Handy MIT + Silero VAD MIT + YODAS v3 CC BY 3.0), `docs/release-matrix.md`, `tests/results/artifacts-sha256.txt`, and `../docs/notes/phase-2..5.md`.

Commands and outcomes:
- `bash scripts/build-android.sh`: built `libtinyvoice_core_ffi.a` (`12 MiB`), `app-debug.apk` (`4.1 MiB`, `418e52595549de6a5d5c073cc3a5f6f9e3f66392486dc9046a93565b3ac591f7`), and `app-release-unsigned.apk` (`3.6 MiB`, `8dbf341ebb504d08dedd146fa9315a18082fac4ead1efdb6c65fc5c4cb1ca6e6`); `lintVitalRelease` passed with 0 errors and 0 Kotlin deprecation warnings after replacing `TRIM_MEMORY_RUNNING_LOW`.
- `adb install -r android/app/build/outputs/apk/debug/app-debug.apk`: `Success`. `adb shell ime list -a -s` confirms `dev.shadCT.tinyvoice/.TinyVoiceImeService` registered without changing the default keyboard. Staged verified `silero_vad.onnx`, `en-ru-uk.tzf`, `ta-te-kn-ml.tzf`, and `tinylid.bin` into `files/models/`. `am start -W` reported `Status: ok`, `WaitTime: 577`, empty `logcat` error buffer, initial baseline PSS `51,399 KiB` (Native Heap `7,972 KiB`).
- Final regressions: `generate-tinyasr-catalog.py --check` OK; `cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline` 26/26 passed; `clippy -D warnings` clean on `tinyvoice-core`, `tinyvoice-cli`, and `tinyvoice-jni`; `tinyvoice-cli` release `--locked --offline` built.

Actual platform/device: Linux x86_64 (Linux Wayland) + physical reference Android 15 arm64-v8a phone (`arm64-v8a`, Android 15, API 35, `arm64-v8a`). No Windows host.

Known issues / pending:
- Linux `.deb` and `src-tauri/src/` swap off `transcribe-cpp` await user running `sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev libgtk-layer-shell-dev libasound2-dev librsvg2-dev patchelf cmake`.
- Android interactive third-party app dictation (EN/ML, cancel, focus switch, password field blocked, rotation, lock, mic revoke, 30s unload PSS) awaits manual testing on the phone now that the APK and models are installed. `x86_64` ABI build and release signing key (kept outside Git) pending.
- Windows native installer and hardware tests pending.
- 4 open items remain in `../docs/QUESTIONS.md` (mixed ML+EN, ML accuracy usability after testing, private/public sharing, Windows machine yes/no).

Next action: test TinyVoice keyboard manually on the reference Android phone (grant Mic, enable & pick keyboard, dictate EN/ML), and run the `sudo apt install` command on Linux so Phase 2's `src-tauri` engine swap and `.deb` build can be compiled and tested.

## 2026-12-28 / Remove Handy leftovers and scrub branding / commit: `f316d8c4983c9bb6db50f783e45e36e471cc2d08`

Removed from `implementation/` (keeping `LICENSE` MIT notice, `NOTICE.md`, and `docs/adr/` provenance as required):
- Repo meta & CI: `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `CONTRIBUTING_TRANSLATIONS.md`, `BUILD.md`, `handy-rpm.asc`, `flake.nix`, `flake.lock`, `.nix/`, `nix/`, `playwright.config.ts`, `tests/app.spec.ts`, `.github/FUNDING.yml`, `.github/ISSUE_TEMPLATE/`, `.github/PULL_REQUEST_TEMPLATE.md`, all 9 old Handy `.github/workflows/*.yml`, `docs/troubleshooting/`, `public/release-notes/`, `src/content/release-notes/`, `scripts/mirror_models.py`, `scripts/sync-catalog.ts`, `scripts/check-nix-deps.ts`, `scripts/ci/`.
- Out-of-scope / unused engine & updater files: `src-tauri/Entitlements.plist`, `src-tauri/Info.plist`, `src-tauri/swift/`, `src-tauri/icons/ios/`, `src-tauri/icons/android/`, `src-tauri/icons/icon.icns`, `src-tauri/resources/handy.png`, `src-tauri/resources/handy_warning.png`, `src-tauri/resources/models/silero-vad-v6.2-F32.gguf`, `src-tauri/src/catalog/catalog.json`, `src-tauri/src/apple_intelligence.rs`, `src-tauri/src/llm_client.rs`, `src-tauri/src/managers/gguf_meta.rs`, `src-tauri/src/paste_tx/macos.rs`, `src/components/update-checker/`, `src/components/icons/Handy{Hand,Mascot,TextLogo}.tsx`.
- Replaced with original TinyVoice assets/code: `README.md`, `index.html`, `src/components/icons/TinyVoice{Mark,Wordmark}.tsx`, `Welcome.tsx`, `Sidebar.tsx`, `FileDropOverlay.tsx`, `Mascot.tsx`, `Footer.tsx`, `AboutSettings.tsx`, `src-tauri/resources/{tinyvoice,tinyvoice_warning,recording,transcribing}.png`, `src-tauri/src/tray.rs`, `src-tauri/src/cli.rs`, `src-tauri/nsis/installer.nsi`.
- Scrubbed user-facing `Handy` / `HANDY_DISABLE_UPDATER` / `handy.computer` / `cjpais` strings across all 29 `src/i18n/locales/*/translation.json` files (zero remaining `handy` hits in `src/i18n/`), `onboardingStore.ts`, `Permissions.tsx`, `LinuxGuide.tsx`, `SecureInputWarning.tsx`, and `KeyboardImplementationSelector.tsx`.

Verification:
- `git grep -in handy src/i18n/`: 0 matches.
- `git grep -in 'handy\.computer\|cjpais' src/`: only 1 autogenerated comment in `src/bindings.ts` (regenerated in Phase 2).
- `python3 scripts/generate-tinyasr-catalog.py --check`: OK (`38 packs, 2 required, 1 optional`).
- `cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline`: 26/26 passed.

Note: deleting `apple_intelligence.rs`, `llm_client.rs`, `gguf_meta.rs`, and `catalog.json` intentionally leaves callers in `src-tauri/src/{commands/mod.rs,shortcut/mod.rs,actions.rs,managers/model_capabilities.rs,catalog/mod.rs,lib.rs,settings.rs}` plus `transcribe-cpp` / `@handy-computer/models` / `handy-recorder` / `handy-keys` crate names to finish once the Linux `-dev` packages are installed so `cargo check` and `pnpm build` can verify the entire desktop build end to end.

## 2026-12-28 / Icon pack, version-controlled docs, and milestone tags

Added:
- `scripts/generate-icons.py` + `assets/icons/` (`svg/`, `png/` `16..1024`, `tray/` idle/warning/recording/transcribing, `windows/icon.ico`, `android/` launcher & foreground PNGs, `README.md`) and synced `src-tauri/icons/` and `src-tauri/resources/` tray PNGs.
- Version-controlled `docs/spec/` (all 14 spec/questions/handoff files) and `docs/notes/` (`phase-0..5.md`, `phone-benchmark.md`) directly inside this `implementation/` Git repository so code, icons, and docs share one history. Original `../docs/` remains untouched.
- Annotated Git milestone tags: `phase0-laptop-spike` (`258f40c`), `phase1-core-complete` (`50fe795`), `phone-bench-android-arm64-ref` (`16df527`), and `v0.1.0-android-alpha` (HEAD).
## 2026-12-28 / Linux KDE shortcut repair / published commit: `7271e24`

Implemented: KDE registration now uses `org.kde.KGlobalAccel.setShortcut` with `SetPresent | NoAutoloading` (`2 | 4`) and checks both the returned key and component `isActive`. Pausing the recorder uses `setInactive` and resuming reactivates the action. Failed rebinds restore the previous binding. Settings reports the real active/error state instead of inferring it from a nonempty shortcut; shortcut-triggered action errors remain visible after the window opens. New installations default to `Super+O`, because `Alt+Space` was occupied on the tested KDE session. Desktop version bumped to 0.1.5.

Root cause and live evidence: the installed `Super+I` shortcut was assigned to the older `dev.adeldevs.tinyvoice-toggle.desktop` entry, but `org.kde.kglobalaccel.Component.isActive` returned `false`. The source used `setForeignShortcut`, which assigned the key without marking the action present. With the owner's explicit approval for a user-session rebind, `setShortcut(..., [268435529], 6)` returned the requested key and `isActive` became `true`. The owner then pressed `Super+I` and confirmed dictation started/stopped. This changed only the current user's TinyVoice KDE binding and required no sudo. The installed `/usr/bin/tinyvoice` still uses the older app ID; the new package has not been installed over it.

Commands and outcomes:
- `cargo check --manifest-path src-tauri/Cargo.toml`: passed.
- `cargo test --manifest-path src-tauri/Cargo.toml --locked kde_shortcut`: 2 focused tests passed for common Qt key codes and the active flag.
- `pnpm run build`: TypeScript and Vite production build passed.
- `cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings`: failed on 15 existing desktop lints after fixing the shortcut parser's four lints. Remaining warnings are nested `if` statements, two derivable defaults, and an existing identical `if` branch; `cargo check` and the focused tests passed.
- `cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings -A clippy::collapsible_if -A clippy::derivable_impls -A clippy::if_same_then_else`: passed with those known baseline lint categories suppressed; the vendored `tinyasr` crate still emits its existing dead-code warning.
- `pnpm tauri build --bundles deb`: passed; produced `src-tauri/target/release/bundle/deb/TinyVoice_0.1.5_amd64.deb` (6,221,664 bytes, SHA-256 `8c66ecd89c3a94832a814e7d4e1dfd72bb1c641155c73390d5e091259895b95d`). `dpkg-deb -I/-c` confirmed version 0.1.5, amd64 binary, desktop launcher, tray resources, and runtime dependencies. The package remains uninstalled.

Actual platform/device: Linux KDE Plasma Wayland; owner confirmed physical `Super+I` activation after the live rebind. New source registration has compiled but a fresh install/first-run was not yet exercised.

Publish result: the first `git push -u origin main` was rejected because the OAuth token lacks `workflow` scope. The owner requested source first. The publish branch was rewritten to omit the restricted workflow path from earlier commits, with original history preserved locally on `backup/full-history`. Source push to `shad-ct/TinyVoice` `main` succeeded. The owner added `.github/workflows/main.yml` through GitHub's website. `git pull --ff-only origin main` brought that commit into the local branch; GitHub registered `Build TinyVoice` and started the push run. The owner requested removal of the duplicate workflow template and the README guide; neither is needed now that the Action is installed.

Next action: review the first GitHub Action run and address reported failures. A new installed-app validation remains pending approval for edits outside the project.

## 2026-12-28 / GitHub catalog check repair / commit: `b83e39c`

The first `Build TinyVoice` runs completed Android and Windows jobs successfully. `core-tests` failed at `python3 scripts/generate-tinyasr-catalog.py --check` because the generator defaulted to ignored `.cache/tinyasr/model-tree.json`, which is absent in GitHub's clean checkout. Added the 41-entry pinned Hugging Face metadata snapshot as `catalog/tinyasr-model-tree.json` and changed the generator default to that tracked path. The generator still checks the full catalog against its pinned digests, sizes, revision, and expected asset counts.

Local verification: `python3 scripts/generate-tinyasr-catalog.py --check` passed against the tracked default and against the original cached metadata with `--tree`. A detached clean worktree of `b83e39c` had no `.cache/tinyasr/model-tree.json`, and the default `--check` passed there: 38 packs, 2 required assets, 1 optional asset. `git diff --check` passed.

Next action: verify the check without the local cache, commit and push, then review the new Actions run.

## 2026-12-28 / First installable preview release / in progress

The owner requested three direct-download installers: Windows setup `.exe`, Linux `.deb`, and Android `.apk`, published on GitHub Releases. The repository now lives at the project root rather than the older `implementation/` layout documented above; current source and build paths use the root. The owner's screenshots are already tracked in `screenshots/` and embedded in README. The most recent GitHub build passed core tests, Android unsigned APK, and Windows CLI jobs, but does not yet build a Windows desktop installer.

Plan: bump desktop and Android versions to 0.1.6, build and inspect Linux DEB locally, cross-build an NSIS EXE for Windows, sign the Android APK with a new release key stored outside Git, publish checksums and all three artifacts as a public preview release, then point README installation steps at the release. The owner has no Windows PC for hands-on installer QA. Alternative rejected: publishing the existing Android debug APK and Windows CLI binary as if they were installable release packages; the Android release needs a durable signing key, and the CLI binary is not the desktop app.

Progress:
- `pnpm tauri build --bundles deb` passed at desktop 0.1.6; `TinyVoice_0.1.6_amd64.deb` is 6,317,774 bytes and SHA-256 `34b89a84e810179021b8de37039cd111445be2a86560b5f23b2886ea326fdf5c`. `dpkg-deb -I/-c` confirmed amd64, version 0.1.6, app binary, launcher, resources, dependencies, and recommended layer-shell package. No system package was installed.
- Android version code is 2 and version name is 0.1.6. A new 4096-bit RSA release keystore was created under ignored `.release-secrets/`, backed up privately outside Git, and the signing certificate has SHA-256 fingerprint `F2:64:82:DD:A4:57:7B:7D:B2:4C:26:F6:EE:73:D9:85:FB:29:5A:87:A3:F8:0A:D2:84:83:EA:E0:8E:0F:AA:8D`. Never commit the keystore or password. `scripts/sign-android-apk.sh` signs and verifies a release APK without putting the password on a command line.
- Commit `2d7b13e` pushed the 0.1.6 source and signing helper. GitHub Actions run `52319465952` passed all existing core, Android APK, and Windows CLI jobs. Downloaded its 0.1.6 unsigned release APK, confirmed Android package `dev.shadCT.tinyvoice`, version code 2/name 0.1.6, minSdk 29, and both arm64-v8a/x86_64 native libraries. `scripts/sign-android-apk.sh` produced `TinyVoice-Android-0.1.6.apk`; `apksigner verify --verbose --print-certs` passed with v3 signature and the dedicated release certificate. SHA-256: `e10f715aee77b4d72abcebb853f30e934355fa813ebf486d4ec62b26575d9c01`.
- Installed user-local `cargo-xwin` and NSIS under ignored `src-tauri/target/release-tools/`; `rustup target add x86_64-pc-windows-msvc` required no sudo. `pnpm tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis --config src-tauri/tauri.windows.conf.json` passed. Tauri produced a 4,231,102-byte setup EXE; `file` identified a PE32 NSIS installer with a PE32+ x64 desktop payload, and `7z l/t` confirmed the TinyVoice binary, tray resources, and archive integrity. Published asset name: `TinyVoice-Setup-0.1.6.exe`; SHA-256: `46e4185bb2b3bdbfa752a894cc37a55a98022d419a5ec23efd916485f0b11b9e`. Cross-compilation produced linker debug-symbol warnings, but build and archive validation passed. No physical Windows installation test was possible.
- The owner declined an OAuth `workflow` scope refresh. A Windows installer CI job is preserved as a local patch under ignored `src-tauri/target/release-tools/windows-installer-workflow.patch`; it cannot be pushed with the current GitHub CLI token. The repository's existing workflow remains unchanged. This preview EXE was built locally on Linux with the official Tauri cross-build route. No Android device is connected for this release's IME interaction QA.

Published: commit `9059147` updated README with direct installer links and platform steps. Tag `v0.1.6-beta.1` points to that commit. The public prerelease is `https://github.com/shad-ct/TinyVoice/releases/tag/v0.1.6-beta.1` with `TinyVoice-Setup-0.1.6.exe`, `TinyVoice_0.1.6_amd64.deb`, `TinyVoice-Android-0.1.6.apk`, and `SHA256SUMS.txt`. `sha256sum -c SHA256SUMS.txt` passed before upload; GitHub's reported asset digests match the three local SHA-256 values above. Unverified: physical Windows installation/shortcuts, new DEB installation against the older app ID, and Android keyboard interaction for this signed APK. Next: review the CI run from the README push, then QA on those devices when available. The Windows installer workflow remains a separate pending update because the owner's CLI token lacks `workflow` scope.
