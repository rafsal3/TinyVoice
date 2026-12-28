# Phase 2 Notes — Linux Desktop (partial: rebrand & config done; `.deb` awaits `apt install`)

## What was completed without `sudo`
- Rebranded desktop config to **`TinyVoice` / `dev.shadCT.tinyvoice` / `0.1.0`** in `implementation/src-tauri/tauri.conf.json`, `tauri.windows.conf.json`, `capabilities/default.json`, `capabilities/desktop.json`, and `implementation/package.json`.
- Removed Handy's self-updater plugin, GitHub update endpoint, `cjpais-dev` `signCommand`, `/usr/lib/Handy` `transcribe-libs` mappings, `@handy-computer/models`, and duplicate `autostart:default` capability.
- Replaced 17 desktop icons (`src-tauri/icons/*.png` and `icon.ico`) with original TinyVoice teal microphone icons.
- Skipped `sponsor-images/` and preserved Handy's MIT `LICENSE` notice.
- Added monotonic `Options.clock` and `low_cpu`/`pin_big_cores` configuration to the shared `core/tinyvoice-core` worker (`WorkerConfig::desktop()` keeps `idle_timeout = 60s`, `threads = 4`, `low_cpu = false`).

## What remains (blocked on user running `sudo apt install`)
Because Linux `-dev` headers (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `libgtk-layer-shell-dev`, `libasound2-dev`, `librsvg2-dev`, `patchelf`, `cmake`) are not installed yet, we deliberately did **not** make uncompiled blind edits across the 6,000+ lines of `src-tauri/src/` that still reference `transcribe-cpp`. Once those `-dev` packages are installed:
1. Remove `transcribe-cpp`, `llm_client.rs`, `apple_intelligence.rs`, `managers/gguf_meta.rs`, `hf-hub`, and unused UI/translations.
2. Swap `engine_supervisor/` to call `tinyvoice_core::process_worker::ProcessWorker` and `catalog/` to read `catalog/tinyasr-packs.json`.
3. Keep Linux `overlay_style = OverlayStyle::None` default until a real paste test passes with it on; keep `ShiftInsert` paste default, history **off**, manual language default, and **insert only on stop**.
4. Build and install the `.deb` and test real English + Malayalam dictation into Kate/editor, browser, terminal (no auto-submit), and chat draft on KDE Wayland (and X11/GNOME if available).

## Plain analogy
Rebranding the app ID, icons, capabilities, and removing updater endpoints is like changing the sign, locks, and mailbox on a shop before rewiring the kitchen oven (`src-tauri` engine swap). We didn't rewire the oven blindly without the safety breaker (`cargo check` via the `-dev` packages) turned on.

## Rejected alternative
Rewriting `managers/model.rs` (3,387 lines) and `managers/transcription.rs` (2,520 lines) without `libwebkit2gtk-4.1-dev` to compile-check them. Rejected because unverified edits across 20 Rust modules hide subtle borrow/type errors until build time.

## KDE Wayland shortcut repair (0.1.5)

A key combination saved in KDE is like an address written in a directory: KDE also needs the destination marked active before it will deliver the key press. The old TinyVoice code used `setForeignShortcut`, so KDE showed `Super+I` in its list but reported the component inactive. We reproduced that on the owner’s Plasma Wayland session. Registering the same action with `setShortcut` and `SetPresent | NoAutoloading` changed `isActive` to true; the owner confirmed `Super+I` then started and stopped dictation.

The app now checks both the assigned key and active state, pauses with `setInactive`, and restores the prior binding if a new one is rejected. Settings shows the verified active state or a useful conflict error. The fresh-install default is `Super+O` because `Alt+Space` was already occupied on the tested desktop.
