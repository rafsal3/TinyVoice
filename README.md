# TinyVoice

Private, offline, cross-platform voice dictation powered exclusively by **TinyASR v10** (CPU-only).

---

## Screenshots

![Dictate](screenshots/Dictate.png)
![Models](screenshots/Models.png)
![Settings 1](screenshots/Settings1.png)
![Settings 2](screenshots/Settings2.png)
![Privacy](screenshots/privacy.png)

---

## Platforms

- **Linux desktop** (`src/`, `src-tauri/`): Tauri v2 + React; `.deb` package (~6.2 MiB), 20 floating overlays, Wayland/KDE shortcuts.
- **Android** (`android/`, `core/tinyvoice-jni/`): Kotlin IME, `minSdk 29`, direct-buffer capture, insert‑only on stop, 30 s idle unload.
- **Windows** (`src/`, `src-tauri/`): MSI/NSIS config ready; physical QA pending.

---

## Installation

### Linux

```bash
# Install release .deb
sudo apt install ./tinyvoice_*.deb

# Or build from source
pnpm install
pnpm run tauri build --bundles deb
# Output: src-tauri/target/release/bundle/deb/tinyvoice_*.deb
```

Default KDE shortcut: `Super+O`. Verify **Active globally** in Settings after first run.

### Android

```bash
bash scripts/build-android.sh
```

Install the debug APK, enable TinyVoice in Android keyboard settings, and select it as the input method.

### Windows

MSI/NSIS packaging config is ready; build and test on a Windows machine.

---

## Contributing

1. Fork the repo and create a branch (`git checkout -b feature/foo`).
2. Make your changes; run `pnpm run build && cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline`.
3. Commit (`git commit -m "Add foo"`), push, and open a PR.
4. Follow the existing code style (Rustfmt, Tailwind). Add/update tests as needed.
5. Update `scripts/generate-tinyasr-catalog.py --check` if model packs change.

See `NOTICE.md` and `LICENSE` for licensing and attribution.

---

## Common commands

```bash
pnpm install
pnpm tauri build --bundles deb      # Build Linux .deb
cargo test --manifest-path core/tinyvoice-core/Cargo.toml --offline   # Core tests
python3 scripts/generate-tinyasr-catalog.py --check   # Catalog verification
python3 scripts/generate-icons.py   # Regenerate icons
bash scripts/build-android.sh   # Android APK
```

---

## License

Combined distribution license: **GPL-3.0-or-later**. See `LICENSE`, `NOTICE.md`, and `vendor/tinyasr/LICENSE`.