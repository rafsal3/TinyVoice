# Repository instructions for Codex

Follow the user's actual spec: build a real offline voice typing application on **Linux, Android, and Windows** (in that order; macOS is out of scope). TinyASR is the ONLY recognition family. Read `BUILD_HANDOFF.md`, `QUESTIONS.md`, and the numbered docs in README order before editing. Verify pinned facts against actual source: if source disagrees with a spec, the source wins — record it in `BUILD_HANDOFF.md` and update the spec.

## Product ownership & non-negotiables
- TinyVoice is our own app (`dev.shadCT.tinyvoice`), NOT a Handy contribution. Reuse Handy's code where it saves work, delete what we don't need (e.g., `sponsor-images/` skipped, other engines, updater, LLM post-processing, Apple Intelligence), use our own name and icons, keep Handy's MIT notice, and ignore Handy's `CONTRIBUTING.md` rules. Never claim upstream merged TinyASR; the upstream PR was closed. Pin revisions by commit, inspect source, validate integration.
- Stop and ask when a blocking question in `QUESTIONS.md` is unanswered (read-only auditing may continue).
- Ask before anything needing `sudo`, group membership changes, or edits outside the project. Never install system packages automatically; give the user the command and explain each package.
- Keep `implementation/` and its existing layout (`core/tinyvoice-core`, `core/tinyvoice-cli`, Handy desktop fork, upcoming `android/` + JNI bridge) and the **128 MiB** decompression cap. Keep the pinned Hugging Face `tinylid.bin.gz` hash since Hugging Face is the download source.
- Run the Android phone benchmark before starting Phase 2 desktop work.
- All runtime ASR uses TinyASR quantized packs, CPU-first. Never silently fallback to another model, cloud, existing speech APIs, or fake transcripts. TinyASR-associated VAD/LID are allowed as explicitly documented; no external LLM.
- Android must have a functioning user-selectable system keyboard/IME, with a live voice surface and text commit into OTHER apps. A standalone recorder alone is a failed deliverable.
- Protect permissions. Never request broad root/admin/Accessibility access automatically, disable platform security, send input into a different window, or record outside a deliberate user action. Never dictate into password fields when known. Never auto-submit.
- Separate data directory, identifier, installer, registry keys, shortcut names and brand from Handy. No destructive modification of existing installation or user data. No external sending or publishing without authorization.
- Implement real microphone recording, incremental/final engine decoding, actual insertion, and lifecycle. Mock data ONLY in tests, previews and documented development fixtures. No decorative buttons without functions.
- Use git, small commits and locked dependencies. Do not commit models, APK binaries, build caches, audio recordings, keys or personal data. Don't push to a remote unless asked.
- Keep BUILD_HANDOFF.md in repo current at each phase; append exact commit, commands, test results, unverified items, known bugs, next action. Keep docs in sync. Do not mark platform verified when only cross-compiled.
- Work on one phase at a time; do not start the next until its exit checks pass (except read-only prep or user-requested tasks).

## Explaining the work
The owner wants to understand the code, not only receive it:
- Before each phase, write the plan and one alternative you rejected, then wait for confirmation.
- After each phase, add a short "why it works" note to `docs/notes/phase-N.md`.
- Explain unfamiliar ideas (JNI, IME lifecycle, ring buffers, IPC deadlocks) with a plain analogy first.

## Code quality
- Rust: `cargo fmt`, `cargo clippy -- -D warnings`, no `unwrap` on runtime paths, typed errors.
- TypeScript: strict, no `any`, user-facing strings through i18next.
- Kotlin: coroutines scoped to the service lifecycle, no inference or disk work on the main thread.
- Small commits with conventional prefixes.
