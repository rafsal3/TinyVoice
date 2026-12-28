# TinyVoice — Codex project specification

Working name only. A private, offline, cross-platform dictation application built by reusing Handy's mature open-source desktop shell, using **TinyASR as its only speech-recognition engine**. TinyVoice is our own app (not a Handy contribution): delete what we don't need, use our own name/icons (`dev.shadCT.tinyvoice`), keep Handy's MIT notice, and ignore Handy's `CONTRIBUTING.md` rules. Target order: **Linux → Android → Windows** (macOS out of scope). Android must work as a system input method, not merely inside one app.

## Start with Codex
Open this directory as a new Codex project. Paste the complete contents of **00_CODEX_MASTER_PROMPT.md** into Codex. It must read AGENTS.md and the specifications first, then build in ordered phases. If using Codex CLI:

```bash
cd ~/Downloads/TinyVoice-Spec
codex
```

If the directory received a numeric suffix to avoid overwriting existing files, use that directory instead. Implementation lives under `implementation/` (keep its layout: `core/tinyvoice-core`, `core/tinyvoice-cli`, Handy desktop fork, and upcoming `android/` + JNI bridge); do not overwrite this specification. Do not replace installed Handy or request an existing account or API key.

## Reading order
1. [AGENTS.md](AGENTS.md) — persistent implementation and explanation rules.
2. [QUESTIONS.md](QUESTIONS.md) — answered decisions and open blocking questions.
3. [00_CODEX_MASTER_PROMPT.md](00_CODEX_MASTER_PROMPT.md) — full execution prompt.
4. [01_PRODUCT_REQUIREMENTS.md](01_PRODUCT_REQUIREMENTS.md) — feature list, UX and parity checklist.
5. [02_ARCHITECTURE_AND_TINYASR.md](02_ARCHITECTURE_AND_TINYASR.md) — engine and data flow, actual API constraints, lifecycle, tuning notes.
6. [03_DESKTOP_LINUX_WINDOWS.md](03_DESKTOP_LINUX_WINDOWS.md) — native integration and packaging (Linux Phase 2, Windows Phase 4).
7. [04_ANDROID_IME.md](04_ANDROID_IME.md) — mobile system dictation, keyboard panel, permissions (Android Phase 3).
8. [05_UI_UX_AND_SETTINGS.md](05_UI_UX_AND_SETTINGS.md) — screens, overlay, interaction and defaults.
9. [06_MODELS_PRIVACY_RELEASE.md](06_MODELS_PRIVACY_RELEASE.md) — supply chain, local data and licensing.
10. [07_PHASES_TESTS_ACCEPTANCE.md](07_PHASES_TESTS_ACCEPTANCE.md) — measurable gates, proposed targets and target-device QA.
11. [08_CODEX_PHASE_PROMPTS.md](08_CODEX_PHASE_PROMPTS.md) — copy/paste prompts for every implementation phase and review.
12. [09_UPSTREAM_REFERENCES.md](09_UPSTREAM_REFERENCES.md) — primary documentation, verification notes and assumptions.
13. [BUILD_HANDOFF.md](BUILD_HANDOFF.md) — initial handoff log template (live log is `implementation/BUILD_HANDOFF.md`).
14. `notes/` — short "why it works" notes written after each completed phase (`phase-0.md`, `phase-1.md`, ...).

This is the build specification and agent prompt package, not a compiled app. Research snapshot: 2026-12-28. Check pinned upstream commits at implementation time.

## Main decisions
- Desktop fork Handy's open-source app (Tauri/Rust/React), retaining its mature native behavior. Reuse the TinyASR PR as a reference, not an officially supported release. Own and maintain the fork.
- Native Android Kotlin InputMethodService, sharing the TinyASR Rust core / native adapter.
- TinyASR recognizer packs plus TinyASR's own companion VAD/language detection/paragraph formatting as needed. No Whisper, Parakeet, Qwen, remote STT, LLM cleanup or proprietary cloud runtime.
- English, Malayalam first (manual selection by default; auto TinyLID opt-in). All 38 verified upstream language packs appear in the catalog. Language pack and script support must be accurate.
- Live revisable partial text; final refined transcription; insert only on stop so cancel discards everything; zero automatic sending of messages/commands; idle model unload by default; history off by default.
- App ID: `dev.shadCT.tinyvoice`. Minimum Android: API 29 (Android 10). Decompression cap: 128 MiB.
- Limits to know first: Malayalam WER is higher than English (published 18.7% FLEURS / 33.6% Common Voice 17 vs English 7.8% / 13.5%); TinyASR handles one language per recording (mixed speech not handled); CPU only (no GPU backend).
