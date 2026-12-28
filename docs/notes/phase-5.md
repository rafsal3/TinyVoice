# Phase 5 Notes — Packaging, Notices, Checksums & Truthful Matrix

## Completed
- `implementation/NOTICE.md`: GPL-3.0-or-later combined distribution notice, TinyASR (`39021c5372df3d311c9968583c60331e03ab097b`), Hugging Face models (`7a22af6ecb5b28aab96afb92be6b528b079a4d7d`), Silero VAD (MIT), YODAS v3 (CC BY 3.0), kotib.ai Uzbek collaboration credit, and Handy MIT notice (`implementation/LICENSE` preserved verbatim).
- Original TinyVoice branding/icons (`dev.shadCT.tinyvoice`) across both Android (`ic_tinyvoice.xml`) and Desktop (`src-tauri/icons/*.png`, `icon.ico`). `sponsor-images/` skipped.
- `implementation/.github/workflows/build-tinyvoice.yml`: reproducible CI for core tests/clippy, Android `arm64-v8a` + `x86_64` unsigned APKs, and Windows x64 `tinyvoice-cli.exe` / `tinyvoice-bench.exe`.
- `implementation/tests/results/artifacts-sha256.txt`: exact SHA-256 digests of built artifacts.
- `implementation/docs/release-matrix.md`: truthful `pass`/`pending` QA matrix across Linux Wayland, Linux X11, Windows 11 x64, and Android 15 `arm64-v8a`.
- No external publishing, no remote `git push`, no secrets or signing keys committed, no `.apk`/`.a`/models/audio committed.

## Honest remaining blockers before public release
1. **Linux desktop `.deb` & `src-tauri` engine swap:** user runs `sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev libgtk-layer-shell-dev libasound2-dev librsvg2-dev patchelf cmake`, then Phase 2 swaps `transcribe-cpp` → `tinyvoice-core::process_worker::ProcessWorker`, builds `.deb`, and tests Linux Wayland paste/focus/hotkeys.
2. **Android manual interactive QA:** test live dictation in Notes/browser/chat/password field + rotation/lock/revoke/30s PSS on the reference Android phone; optionally run `scripts/build-android.sh --all-abis` for `x86_64` emulator and sign release APK with a key kept outside Git.
3. **Windows native validation:** no Windows host in this session; CI workflow covers `tinyvoice-core`/`cli`/`bench` on `windows-latest`, and full MSI/NSIS + hardware tests wait for Phase 2 + Windows access.
4. **Open `docs/QUESTIONS.md` items:** mixed Malayalam+English, Malayalam accuracy acceptability (after testing with your voice), private vs public sharing (GPL source release if public), Windows machine availability.
5. **Measured accuracy/latency expansion:** WER/CER on independently transcribed speech + 20-utterance p50/p95 with live mic + `en-es-it-pt` vs `en-ru-uk` comparison.

## Plain analogy
Releasing honestly is like handing over a house inspection report: green checkmarks only where we actually turned the tap on and saw water run, and clear "not inspected yet" tags anywhere the inspector couldn't get inside yet.
