# Product and functional requirements

## Vision
TinyVoice should feel like a personal voice-to-text keyboard: press a shortcut or tap the microphone, speak naturally, see an evolving transcript, release/stop, and have final punctuation-aware text placed at the intended cursor. It is not a chatbot, call recorder, screen recorder, meeting surveillance tool, cloud account, or assistant that executes spoken commands. Save user time while typing in editors, ChatGPT, terminals, documents and messages.

## Platforms
| Surface | Primary interaction | Required result |
|---|---|---|
| Linux KDE Wayland / X11 | Global shortcut, tray, compact non-activating overlay | Insert final Unicode into focused supported application, else manual copy |
| Windows 10/11 x64 | System shortcut, tray, non-activating overlay | Same; respect elevation boundaries |
| Android 10+ (verify SDK; target current SDK at build) | Enable and select voice IME, tap mic in keyboard | Use InputConnection in third-party text field, not just settings app |

Linux on Adel's Ubuntu/KDE Wayland is first-class, not a late afterthought. Android arm64 is equally required; Windows build/test must be planned from day one. macOS/iOS optional future work, not required here.

## P0 (release requirements)
- Fresh onboarding with privacy explanation, mic permission, model download, shortcut/keyboard enablement, test field, completion. No signup.
- Model list only TinyASR. Show languages, exact download size, installed state, progress, cancel/retry/delete/switch, disk usage, active model, auto language detection availability, installation errors and offline state. Download per language pack, not all by default.
- English and Malayalam quick picks; Hindi and other upstream-supported languages discoverable. User can pin favorite packs/languages. Selection is separate from pack; Auto limited to installed packs and chosen allowed languages. Never advertise universal code-switching.
- Hotkey hold-to-talk and toggle mode (desktop), cancel shortcut, tray record/stop/settings, mic/device selector, input level test. On mobile tap-to-start/stop and keyboard switcher.
- Recording view: mic signal, elapsed time, partial transcription, stable/final text distinctly displayed, cancel, stop, transcribing state, copied/inserted result and fallback action.
- Real live streaming while speaking; finalized output uses full-context refinement. Default desktop inserts once after stop. Optional progressive commit only safe with stable segment/focus tracking, OFF by default. Mobile can use composing text when supported; its default preview in IME surface + final commit is safest.
- Offline/no networking once model installed. No account/API key/server. Network only opt-in model download, optional update check and explicit source links. No cloud postprocessing.
- Model unload idle setting: default 60 seconds; 15 s, 30 s, 1/2/5/10 minutes, immediate and keep loaded choices. Mobile defaults 30 seconds with background/trim behavior. Downloaded model stays on disk. Mic closes immediately independently of model retention.
- History: no audio by default, local text history off until enabled, then bounded retention and per-entry copy/delete, clear all; no credential fields. A temporary latest session stays available for explicit copy if insertion fails. No silent disk persistence of mic input.
- File transcription: browse audio through OS picker, WAV required; common MP3/M4A/OGG supported via verified local decoder. Progress/cancel, optional local text export; Android use Storage Access Framework. Retain source audio untouched.
- Text output: native punctuation/capitalization; Unicode-safe text; optional deterministic whitespace cleanup, append space, replace user-approved literal glossary after decoding. Do not hallucinate or change semantics, auto-execute terminal commands, or auto-send a chat.
- Settings, help, diagnostics, accessibility/keyboard nav/high contrast/light dark/system theme. Single instance desktop. Autostart opt-in. Release uninstall does not delete user models/history without consent.
- Reliable errors: mic busy/denied/disconnected, silent input, unsupported language, missing model, corrupt files, disk full, focus lost, input injection failure, permission restrictions, worker crash, invalid audio, cancellation.

## P1 polish after P0 passes
Personal shortcut presets, favorite languages, configurable overlay position and typography, local JSON/TXT/SRT export when real timestamps exist, file queue sequentially processed, quick keyboard shift to previous IME, custom text expansion limited to explicit mappings, local app-specific formatting/paste preference with user control. Do not collect window contents just to identify apps. No LLM rewriting or second ASR.

## Parity assessment
Inventory actual Handy version's controls. Retain appropriate mature features (tray, shortcuts, recordings, history, devices, automatic unloading, overlay, direct/copy/paste and terminal behavior). Disable features incompatible with TinyASR (other engines, GPU selection when not supported, translation unless TinyASR implements it, AI postprocess providers, unavailable scores, unsupported timestamps). Remove dead dependencies, UI and tests rather than hide broken screens. Maintain a parity.md table: upstream feature, keep/adapt/remove, reason, test ID.
