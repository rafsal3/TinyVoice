# Product UI, interaction and default settings

Design direction: clean understated utility aesthetic, highly legible, low-distraction. Working name **TinyVoice**, identifier `dev.shadCT.tinyvoice`, original waveform/mic icon (do not reuse Handy's name/logo/icons; `sponsor-images/` skipped). Native desktop shell and mobile settings feel related. Accent green/teal for active mic with text/icon, red only for errors, calm neutral surfaces; color isn't sole signal. Dark/light/system theme, contrast >= WCAG AA for normal text. Avoid heavy animated gradients, giant dashboard whitespace or decorative cards. No marketing landing screen.

## Desktop
- Onboarding stepper: privacy -> mic device and level -> model chooser (English 31.9 MiB / Malayalam 37 MiB approx; actual pinned catalog exact) -> shortcuts -> test in local field -> complete. Skip only safe optional settings. Download progress with bytes and retry, not fake spinner.
- Settings left rail: General, Models, Shortcuts, Audio, Output, History, Diagnostics/About. Model selection shows pack + language chips; active vs downloaded vs loaded are distinct. Search language/native name, sort installed/favorites, show error state. Delete active pack only after idle switch/unselect, explicit confirmation. Clicking downloaded model switches immediately only if idle; otherwise queue.
- Tray: Start/Stop dictation, Settings, selected language/pack, model loaded status, Pause shortcuts, Quit. No mic active on launch. Show menu shortcuts and conflict warnings.
- Overlay: width ~360–480 logical px desktop, responsive to screen; bottom center by default, adjustable top/near cursor if supported. Use line wrapping and last 2–4 lines, expandable scroll or full preview for long text. Idle overlay hidden. Listening shows waveform/input level, "Listening", language and elapsed time. Stable text dark/strong, provisional lighter but readable. Finalizing spinner + cancel, success check or "Copied — paste manually"; auto-hide success after ~1s, errors stay actionable. Focus transparent by default; clicking manual copy/cancel explicitly expected. Do not hide before mic stop acknowledgment.
- History: explicit enable setting, date, language, text snippet, copy/delete, open full, clear all confirmation. Search local only. No audio retained by default. Empty/silent never create item. Count/storage limit.
- Diagnostics: version, upstream revisions, OS/session, capabilities, effective hotkey/paste/mic, current model and state, native worker health and memory/time metrics (no private text/audio), export redacted report. Distinct model status: Not downloaded, Downloading, Installed (unloaded), Loading, Ready, Listening, Finalizing, Unloading, Error.

## Android
Settings landing shows keyboard setup checklist and current IME status, quick test field, language model and permissions; separate real IME preview and system picker. IME panel: top status + language, central 1–4 live lines (scroll), mic/stop big central control, cancel/switch/settings secondary controls; optional editing keys backspace/space/enter. Use correct IME insets and density. Large text/TalkBack, low-animation mode. If no model installed, show "Download model" opens settings and doesn't start mic. If keyboard not enabled, show setup. No app overlay covering random apps, no fake system permissions screen.

## Settings schema (contract, not rigid implementation)
| Category | Field | Default |
|---|---|---|
| Speech | selected_pack / selected_language | onboarding user picks English or Malayalam |
| Speech | auto_language | off, eligible installed packs only when enabled |
| Speech | refine_on_stop | true |
| Audio | input_device | OS default |
| Audio | silence_handling | detect speech/end-of-turn, no forced early stop |
| Audio | max_seconds | 600 |
| Model | idle_unload_secs | desktop 60; Android 30 |
| Model | threads | desktop auto capped tested 4; mobile 2 |
| Hotkeys | mode | push-to-talk if supported; otherwise toggle |
| Hotkeys | binding | configurable suggestion Ctrl+Alt+Space, verify conflicts |
| Output | method | `Shift+Insert` clipboard paste on Linux (fallback detection); clipboard paste Windows; IME `commitText` Android |
| Output | final_insert | on, **insert only on stop** (so cancel discards everything) |
| Output | live_insert | off; preview on (overlay/IME strip) |
| Output | clipboard_restore | on when safe |
| Output | trailing_space | off desktop, configurable mobile |
| Output | auto_submit | NEVER implement |
| Privacy | history_enabled | **off** |
| Privacy | retain_audio | off/not offered until deliberate scope |
| Privacy | update_check | removed (no Handy self-updater) |
| UI | theme | system |
| UI | overlay | **off (`OverlayStyle::None`) by default on Linux** until paste test passes with it on |
| UI | startup | false |
| UI | sound_feedback | off or subtle opt-in |

Settings version migration handles missing/outdated values and unknown enums; no settings reset on upgrade. Export/import settings excluding secrets/transcripts; avoid keyboard collision, validate imported paths, no executable scripts by default.
