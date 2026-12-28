# TinyVoice build backlog

This is the live work queue. Update it when work starts, finishes, or is blocked. `BUILD_HANDOFF.md` records commands, evidence, commits, and platform results.

## Doing now

- [ ] Review the CI run triggered by the published release README and record any failures.

## Done

- [x] Read the complete specification and implementation rules (2026-12-28).
- [x] Verify local Linux CPU, session, available toolchains, and Android device visibility.
- [x] Create a separate Git checkout of Handy for TinyVoice work; keep upstream history and the original specification untouched.
- [x] Phase 0: pin and audit Handy, PR #2701, TinyASR v10 source, official model revision, key native integration points, and license notices.
- [x] Phase 0: compile TinyASR CPU library, verify downloaded English/Malayalam-group packs and VAD, and run real live/file decode in both languages with licensed speech.
- [x] Phase 1 started: validate catalog revisions, hashes, URLs and uniqueness; verify SHA-256 before bounded gzip installation; preserve an existing installed file on failure.
- [x] Phase 1 started: shared live/file decode functions enforce one explicit language, bounded normalized input and cancellation checks; transcript reconciliation handles partial replacement and Unicode. CLI runs through this shared core.
- [x] Phase 1 started: monotonic idle policy covers 60s desktop, 30s Android, active-session protection and stale generations in fake-clock tests.
- [x] Phase 1 started: explicit HTTPS download fetches only pinned catalog assets, verifies byte count and SHA-256, bounds redirects to Hugging Face hosts, supports cancellation and never replaces an existing file. A real VAD download passed on Linux.
- [x] Phase 1 started: single owned native worker with bounded audio/control/event queues, generation-checked start/feed/stop/cancel, finalization after accepted audio, partial coalescing, and real native handle drop on idle.
- [x] Phase 1 started: verified TinyLID companion asset and conservative language selection. Real Malayalam speech selects `ml`; one English fixture selects `en` below the current confidence threshold, so safe auto mode requests an explicit language. Silence selects none.
- [x] Phase 1 smoke: English and Malayalam worker final text, cancellation without a final, idle unload event, and English/Malayalam/silence LID behavior passed on Linux. In-process RSS remained high after native handle drop, including after 10 seconds.
- [x] Phase 1 started: streaming 16/44.1/48 kHz mono/stereo PCM16/float32 conversion to 16 kHz mono with bounded chunks, duration validation, and chunk-boundary tests. CLI file decode passed with real 48 kHz stereo PCM16 and 44.1 kHz stereo float32 WAVs.
- [x] Phase 1 started: record exact decompressed hashes/sizes for the two priority packs, VAD and LID. Verify decompressed content before activation and before listing/selecting an installed language. Auto TinyLID uses only verified installed languages and companions; the real 8-check smoke passed.
- [x] Phase 1 core complete (desktop CLI/Linux): `ipc.rs` bounded binary+JSON framing, `process_worker.rs` isolated worker with lazy spawn, deadlock-free lock discipline, SIGKILL crash recovery, and full OS RSS reclamation (0 KiB worker after exit).
- [x] Phase 1 catalog complete: `scripts/generate-tinyasr-catalog.py` generates all 38 pinned packs, 2 required companions (`silero-vad`, `tiny-lid`), and 1 optional companion (`tiny-par`) from Hugging Face revision `7a22af6ecb5b28aab96afb92be6b528b079a4d7d`, paired with atomic `.receipt.json` verification in `pack.rs`.
- [x] Phase 1 downloader hardened: validated `Range`/`If-Range`/`Content-Range`/`ETag` resume, `200`/`416`/bad-range fallback, Unix `statvfs` disk-space guard, `.lock` writer guard, cancel cleanup, and 5 local mock-HTTP tests + untrusted-redirect test.
- [x] Phase 1 smoke & stress: 26/26 core unit tests pass, clippy `-D warnings` clean, 17/17 checks pass (silence/noise empty, monotonic `file-progress`, clean file cancel, EN/ML process worker exit, crash recovery, 50-cycle alternating EN/ML stress with +1.09% host RSS growth and 0 lingering worker PIDs).
- [x] Phone benchmark gate (before Phase 2): `core/tinyvoice-bench` built for `x86_64-unknown-linux-gnu` and `aarch64-linux-android` (NDK `28.2.13676358`, API 29) and run on reference Android 15 arm64-v8a phone (`arm64-v8a`, Android 15). `threads=2` pinned to big cores (`cpu6..7`, `capacity=1024`) beat 1 and 4 threads: EN RTF `0.0343` (vs laptop `0.0222`), ML RTF `0.1016` (vs laptop `0.0698`), EN/ML load `286`/`303 ms`, in-process drop `65.4→7.7 MiB` EN / `64.7→11.3 MiB` ML. Logs in `tests/results/phone-bench/` and `tests/results/laptop-bench/`; notes in `../docs/notes/phone-benchmark.md`.
- [x] KDE Wayland shortcut root cause reproduced: TinyVoice had a registered `Super+I` key but KDE reported the component inactive. A user-approved live `SetPresent` rebind made KDE report active, and the owner confirmed the physical key starts/stops dictation.
- [x] v0.1.5 Linux `.deb` built and inspected: version, architecture, launcher, resources, and runtime dependencies checked; SHA-256 recorded in `BUILD_HANDOFF.md`.
- [x] Source fix published as `7271e24` with KDE registration, observable errors, a conflict-free tested default, version bump, and troubleshooting notes.
- [x] Push the KDE shortcut source fix to `shad-ct/TinyVoice` `main`. The original local history is preserved on `backup/full-history`.
- [x] Pull the owner's `.github/workflows/main.yml` from GitHub; `Build TinyVoice` is active and its first push run started.
- [x] Fix the catalog CI check in `b83e39c`: track the 41-entry pinned metadata snapshot and verify `--check` passes in a clean worktree with no `.cache` file.
- [x] GitHub's latest `Build TinyVoice` run passed all existing core, Android, and Windows CLI jobs; README already embeds the owner's TinyVoice screenshots from `screenshots/`.
- [x] Build and inspect the 0.1.6 Linux DEB locally; package metadata and bundled launcher/binary match the release version.
- [x] Generate a dedicated Android release signing key, keep it ignored by Git, and make a private backup outside the repository.
- [x] Publish `v0.1.6-beta.1` on GitHub Releases with the Linux DEB, Windows NSIS setup EXE, signed Android APK, and matching SHA-256 checksums.
- [x] Replace build-from-source installation instructions with direct release downloads and platform-specific first-run steps in README.

## To do next

- [ ] Validate the new `dev.shadCT.tinyvoice` package after installation with the owner's approval for changes outside the project. Preserve the currently working older `dev.adeldevs.tinyvoice` data and shortcut until migration is explicitly chosen.
- [ ] Test the cross-built NSIS installer on a physical Windows PC when one is available; archive checks cannot verify installation or global shortcuts.
- [ ] Preserve both private backups of the Android release signing key and password; future APKs must use the same key.
- [ ] Review the next `Build TinyVoice` run and address any CI failures reported by GitHub.
- [ ] Re-test fresh install and first-run global shortcut, tray toggle, and model selection on KDE Wayland after v0.1.5 is installed; the current `/usr/bin/tinyvoice` still uses the older app ID.
- [ ] Finish Android cross-app IME manual QA and Windows native build/QA on available devices.
- [ ] Add an NSIS installer job to GitHub Actions when the owner updates `main.yml` through GitHub or authorizes a CLI token with `workflow` scope. The existing workflow still only builds the Windows CLI.
- [ ] Clear the pre-existing desktop Clippy lint backlog (`cargo clippy -- -D warnings` currently reports 15 lints outside the shortcut change).
- [x] Phase 2 (partial, no `sudo`): rebranded desktop configs (`tauri.conf.json`, `tauri.windows.conf.json`, `capabilities/*.json`, `package.json`) to `TinyVoice` / `dev.shadCT.tinyvoice` / `0.1.0`, removed Handy updater and `transcribe-libs` mappings, generated 17 original TinyVoice desktop icons.
- [x] Phase 3 (Android IME built & installed): `core/tinyvoice-jni` (`arm64-v8a` staticlib, panic-safe C ABI, big-core pinning, `low_cpu=true`, direct buffers) + `android/` (`minSdk = 29`, `TinyVoiceImeService`, `MainActivity` 6 tabs, `ModelRepository` with cached listing & SHA-256 verification). Built debug `4.1 MiB` & unsigned release `3.6 MiB`, installed on reference Android phone, registered in `ime list -a -s`, launched cleanly (`577 ms`, zero crashes), offline EN/ML/VAD/LID staged.
- [x] Phase 4/5 artifacts: `NOTICE.md`, `docs/release-matrix.md`, `tests/results/artifacts-sha256.txt`, and `../docs/notes/phase-2..5.md`; the owner added `.github/workflows/main.yml` through GitHub.

## Working method

1. Pin and inspect upstream source and assets before adapting code.
2. Make small commits at verified checkpoints, run focused tests and record exact commands/results in `BUILD_HANDOFF.md`.
3. Keep model downloads and build outputs out of Git. Do not publish or install over Handy.
4. Mark a gate complete only after its specified real behavior has been observed. Record unavailable platforms as pending with the next test command.

## Current blockers and decisions

- Android IME interaction checks remain pending even though the phone benchmark and APK install were recorded earlier.
- No Windows host is available in this Linux session; native Windows validation is pending.
- The v10 API/branch decision is recorded in `docs/adr/0001-pinned-base-and-tinyasr.md`.
- The installed `/usr/bin/tinyvoice` is from the older `dev.adeldevs.tinyvoice` build, while this repository's current app ID is `dev.shadCT.tinyvoice`. Do not overwrite or migrate user models/settings without an explicit choice.
- The KDE shortcut is working in the current user session after the approved rebind. Source 0.1.5 still needs a fresh installed-app validation; no system package was replaced during this work.
