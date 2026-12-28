# Questions

Record answers after each `Answer:`. A blank/bracketed answer to a blocking question stops that phase (read-only auditing may continue).

## Blocking Phase 0 / phone benchmark

**1. Which Linux distro, desktop and session (Wayland or X11)?**
Verified on the build host: Linux x86_64, Wayland desktop session, x86_64 desktop CPU.
Answer: Confirmed from host inspection (Linux Wayland).

**2. Do you speak Malayalam and English mixed in one sentence?**
TinyASR v10 takes exactly one language per recording. If mixing is essential, this engine-only design may not meet your need.
Answer: yeah sometimes. 

**3. Is Malayalam accuracy of roughly 1 wrong word in 3 to 5 usable for you?**
Published benchmarks report Malayalam WER 18.7% (FLEURS) / 33.6% (Common Voice 17), versus English 7.8% / 13.5%. Try the [web demo](https://dkaraush.github.io/tinyasr/web/) or local fixtures with your own voice.
Answer: *(unanswered — placeholder `[yes/no, after testing]` still needs your answer after testing)*

## Blocking Phase 2 (Linux desktop)

**4. Manual language switch by default, automatic as an option?**
Answer: Yes — manual language selection by default, auto language detection (TinyLID) opt-in.

**5. App name TinyVoice, and which identifier?**
Answer: `TinyVoice`, identifier `dev.shadCT.tinyvoice`.

**6. Linux build prerequisites (`sudo apt install`)?**
Do not run `sudo` automatically. User runs the install command after reviewing each package.
Answer: Pending user authorization / execution.

**7. Phone benchmark before Phase 2?**
Answer: Yes — run the Android phone benchmark (reference mid-range Android 15 arm64-v8a phone, `arm64-v8a`) over `adb` before starting Phase 2 desktop work. Currently blocked on no ADB device attached and `aarch64-linux-android` Rust target not yet added.

## Blocking Phase 3 (Android keyboard)

**8. On cancel during a long dictation, should already finished sentences stay in the field?**
Answer: No — insert only when you stop, so cancel discards everything.

**9. Minimum Android version?**
Answer: Android 10 (API 29) — `minSdk = 29`.

## Blocking Phase 4 (Windows)

**10. Do you have a Windows machine for testing?**
Answer: No Windows machine is available for this release. Build the installer on the Windows GitHub runner; physical install and shortcut QA remain pending.
## Not blocking

**11. Private use only, or will you share builds?**
Sharing builds triggers GPL-3.0-or-later corresponding-source obligations.
Answer: Public preview release requested for `shad-ct/TinyVoice` on 2026-12-28. Keep corresponding source available at the release tag.

**12. Keep transcript history on by default?**
Answer: No — history off by default. u can keep history as the user chooses, like last 5 etc.. 

**13. English pack: `en-es-it-pt` or `en-ru-uk`?**
Suggested: compare both on your own voice during benchmark testing. Currently `en-ru-uk` is downloaded locally; both packs are in `catalog/tinyasr-packs.json`.
Answer: Pending comparison on owner's voice.

**14. Are the proposed targets in `07_PHASES_TESTS_ACCEPTANCE.md` acceptable?**
Proposed baseline targets (merged from `tinyvoice-docs/05_TESTING_RELEASE.md`): laptop file RTF < 0.1, phone file RTF < 0.5, laptop manual first partial < 1 s (goal <= 600 ms warm), phone manual first partial < 2 s (goal <= 1 s warm), no upward memory trend after 50 recordings, memory drops on idle unload.
Answer: Pending confirmation (and real phone measurement).
