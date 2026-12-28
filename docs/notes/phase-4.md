# Phase 4 Notes — Windows Desktop (config & CI ready; hardware tests pending)

## What is ready
- Rebranded `implementation/src-tauri/tauri.conf.json` (`TinyVoice`, `dev.shadCT.tinyvoice`, `0.1.0`, `msi`/`nsis` targets, `icons/icon.ico` replaced with original TinyVoice icon) and `tauri.windows.conf.json` (removed `transcribe-libs`).
- Added `.github/workflows/build-tinyvoice.yml` (`windows-cli-and-core` job on `windows-latest`) to test `tinyvoice-core` and build `tinyvoice-cli.exe` + `tinyvoice-bench.exe` natively on Windows x64.
- Kept Handy's existing Windows native modules (`src-tauri/src/paste_tx/windows.rs`, `src-tauri/nsis/installer.nsi`) ready for Phase 2's engine swap.

## What is honestly `pending` (no Windows host in this Linux session)
- Native Windows MSI/NSIS installer build (after Phase 2 removes `transcribe-cpp` from `src-tauri/Cargo.toml`).
- Real Windows 10/11 hardware verification: Unicode Malayalam/English dictation into Notepad, browser, VS Code, Terminal draft; push-to-talk vs toggle hotkeys; non-focus-stealing overlay (`WS_EX_NOACTIVATE`); UIPI elevated-target error UX (no auto-elevation); sleep/lock/mic privacy revocation; 60s idle worker exit.

## Plain analogy
Think of the CI workflow and rebranded Windows config as blueprints and factory jigs. We proved the engine core compiles on Linux and Android, and prepared the Windows build instructions — but until it actually runs on Windows hardware, every Windows device test stays marked `pending`.

## Rejected alternative
Claiming Linux cross-compilation proves Windows native behavior. Rejected because hotkeys, clipboard contention, UIPI elevation boundaries, WebView2, and audio devices can only be validated on Windows itself.
