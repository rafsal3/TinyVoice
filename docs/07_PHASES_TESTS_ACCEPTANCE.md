# Build phases, acceptance criteria and QA

Treat these as gates, not dates. Implement and commit each in sequence; continue automatically until all feasible work done. Record evidence/commands and blockers in BUILD_HANDOFF.md. Do not skip actual device interactions.

| Phase | Scope | Exit gate |
|---|---|---|
| 0 — Audit/spike | Pin Handy and TinyASR, compare PR, licenses, real decode (laptop **and phone**) | Laptop CLI passed (`258f40c`); **phone benchmark over `adb` required before Phase 2** |
| 1 — Shared core | TinyASR adapter, 38-pack catalog, install receipts, resumable downloader, isolated worker, file progress, stress | Laptop core/smoke passed (`15cfeb7`, 26/26 unit tests, 17/17 smoke checks, 50-cycle stress +1.09% host RSS) |
| 2 — Linux desktop | Rebrand (`dev.shadCT.tinyvoice`), remove unneeded Handy code, wire `ProcessWorker`, tray/hotkeys, overlay off by default, models/settings/history(off)/file | Installed `.deb` on Linux Wayland dictates into separate apps; live partial + insert only on stop; copy fallback; no focus theft |
| 3 — Android IME | JNI bridge (`core/tinyvoice-jni`), Kotlin IME (`minSdk = 29`), permissions, settings, model downloads, file transcribe | `arm64-v8a` APK works in other apps on reference Android phone; visible live strip, `insert only on stop`, sensitive fields disabled, lifecycle tests pass |
| 4 — Windows desktop | Native input/hotkeys, tray/overlay, MSI/NSIS installer | Windows installer smoke, Unicode dictation, cancel, elevated-target error UX, idle unload; mark physical tests `pending` if no Windows machine |
| 5 — Polish & release | UI/accessibility, reliability, performance, offline, licenses (GPL-3.0-or-later + Handy MIT notice), docs & packaging | Complete QA matrix, checksums, real-device evidence, source, launch commands, blockers honest |

## Automated tests
Use real tiny fixtures (licensed or synthetic speech generated locally), never personal recordings by default. Use fake engine only for deterministic state tests, not end-to-end acceptance. Keep test audio hashes and attribution. Unit/integration IDs:
- CORE-01 catalog schema every pack + asset integrity; corrupt hash, truncated gzip, unsupported version fail cleanly, no network on local decode.
- CORE-02 capture resampling 48/44.1/16 kHz stereo/mono, float/PCM16; duration and signal; queue saturation explicit error; no lost first words on load.
- CORE-03 engine multilingual pack load + explicit language, stream one English and one Malayalam fixture, parse partial/final events, no duplicated text, silent/noisy input doesn't invent text. Compare normalized reference and report WER/CER as measurements independent of upstream benchmarks.
- CORE-04 language detection: confirmed v10 single code, LID restricted to allowed installed candidates, no speech/low-conf fallback; no language silently mismatched. Mixed-language test exploratory not release promise.
- CORE-05 fake-clock idle deadline, immediate unload, 30s/60s, never unload on active dictation, rapid start/stop race, switch, crash/timeout cleanup, no stale event, shutdown. Real resource handles drop. Test keep loaded/OS pressure.
- CORE-06 worker isolation, restart after malformed model/error, loss of IPC, wrong generation, retry. No unintended commit. JNI lifecycle and native errors translated to Kotlin.
- CORE-07 secure downloader: resume only valid remote range, hash mismatch, disk full, canceled download, wrong URL, offline, atomic rename and previously installed good pack kept. Mock HTTP local tests separate; no remote model audio uploads.
- CORE-08 file decode common formats, cancel, long audio boundaries, progress monotonic, transcript not duplicated, source file unchanged.
- DESK-01 hotkey presses/releases, repeats, rebind conflict, simultaneous tray+shortcut, focus tracking, copy-only, error fallback.
- DESK-02 clipboard/restoration race preserving changed user clipboard; Unicode Malayalam, emoji, multiline; no shell interpretation, no auto-submit.
- DESK-03 settings migration, app IDs distinct, model manager states, history toggle and retention/clear.
- MOB-01 Android IME manifest + picker onboarding; real InputConnection and editor generation with test hosting app; cancel and composing region ownership; password/no-learning restrictions; rotation/lifecycle/permission revocation.
- MOB-02 JNI ABI arm64/x86_64, native ref ownership, invalid calls, memory pressure after recording, no unbounded buffers.
- RELEASE-01 build package install, launcher resource location, separate directories and upgrade preserve preferences, offline tests, licenses and checksums.

## Device/system matrix (record actual result)
| Test | Linux Wayland | Linux X11 | Windows 11 x64 | Android 15 arm64 |
|---|---|---|---|---|
| Clean install/onboarding + model download | required target | verify available | required | required |
| English + Malayalam offline dictation | required | verify available | required | required |
| Live partial while speaking | required | verify available | required | required |
| Final inserts once in third-party app | required | verify available | required | required |
| Cancellation, focus/app switch | required | verify available | required | required |
| Unload 60/30 secs and reload | required | verify available | required | required |
| Mic denial/revoke and lock/sleep | required | verify available | required | required |
| Unicode terminal/chat draft, no submit | required | verify available | required | IME draft only |
| Android password and keyboard switch | n/a | n/a | n/a | required |
| Windows elevated target blocked | n/a | n/a | required | n/a |

Also verify GNOME Wayland when available; document supported compositor/backends separately. A CI build or emulator is not physical hardware validation; write Pending with exact next command and missing environment. User may perform final Windows test.

## Measurable performance targets (proposed; confirm in QUESTIONS.md)
Merged baseline targets (`tinyvoice-docs/05_TESTING_RELEASE.md` + stricter engineering goals):
- Real-time factor (file mode): **< 0.1 laptop**, **< 0.5 phone**.
- Time to visible first partial after speech start (manual language): **< 1 s laptop** (stretch goal <= 600 ms warm), **< 2 s phone** (stretch goal <= 1 s warm); cold p50 <= 2 s desktop / <= 3 s mobile (buffer speech during load).
- Stop-to-final on 5–10 s speech: warm p50 <= 800 ms desktop, <= 1,500 ms mobile.
- Memory: no upward trend after 50 recordings (desktop verified at +1.09% host RSS and 0 KiB worker after exit). On Android, measure PSS before/loaded/after idle unload via `adb dumpsys meminfo`.
- Record pack, threads, beam, build profile, and exact device with every measurement. Compare `en-es-it-pt` vs `en-ru-uk` on owner's voice when testing.

Measure wall clock with monotonic time after warm/cold state on x86_64 Linux desktop and reference mid-range Android 15 arm64-v8a phone. CPU-first (no discrete GPU dependency). Capture p50/p95 over at least 20 short utterances and benchmark 1/2/4 threads.
- Memory: measure whole app + worker RSS/PSS (baseline, loaded, active, idle after timer and 10s grace). Model weight memory is not total app memory. Aim to free >=80% of measured model-related growth where observable. Desktop worker exit is preferred; Android may retain allocator pages but all native handles must be freed. Record actual memory and no monotonic growth >10% of loaded settling footprint after 50 cycles (investigate if exceeded).
- No CPU-intensive activity in idle unloaded state; no microphone stream while idle; no unbounded audio/clipboard buffers. 10-minute long dictation memory capped by chunk/retention strategy. Battery test 10min active and 10min idle; no exact promised battery number until measured.
- Accessibility: functional keyboard navigation, screen-reader controls, dark/light high contrast, compact overlay doesn't steal focus; Android touch targets 48dp.

## Manual release script
1. Use clean test app data + downloaded model. Open installed launcher, enable recognizer; unplug network or use firewall test profile. Notepad/Kate/browser draft: type sample externally using real mic. Verify live text, release and insertion exactly once, no enter/send. Repeat with Malayalam.
2. Start, speak, cancel: target unchanged, no hidden mic, no saved audio/history by default. Switch focus before stop: no unintended insertion. Test manual copy if blocked. Kill worker during active recording: UI recover with no paste.
3. Wait unload timeout, inspect state and actual memory, begin immediately after expiry and verify cold-start speech preserved. Repeat 50 times using fixture harness; verify no active mic/worker leak.
4. Android: enable and select IME, use real third-party editable field, dictate then stop. Tap switch keyboard, try sensitive field, revoke mic, close keyboard mid-decode, rotate, lock. Verify no late commit. Model selection English/Malayalam, PSS measure and offline.
5. Package/install/update/uninstall under separate ID, preserve data by default, check logs for crashes, no model alternatives or remote APIs in UI/network/manifest.

Keep a machine-readable results file with ID, status pass/fail/pending, command, environment, revision, timestamp, log/evidence path, reason. Release summary counts only executed passing tests. Include known limitations and next actions.
