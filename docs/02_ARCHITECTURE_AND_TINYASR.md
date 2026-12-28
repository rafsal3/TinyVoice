# Technical architecture and TinyASR

## Base and source choices
Desktop: fork current stable compatible Handy revision, keep Tauri 2/Rust/React/TypeScript patterns and platform integrations; begin with actual PR #2701 patch/worktree at the pinned revision or transplant reviewed TinyASR modules into newer fork. Compare baseline and patch, choose simplest maintainable solution in an ADR. Retain upstream history/credits. Desktop should ship a distinct program named TinyVoice. Keep shared core platform-agnostic Rust, Android Kotlin + native library/JNI. A real shared model/session implementation must be used by desktop and Android, not duplicate recognition logic. Desktop worker process isolates engine crash; Android use owned native engine in a dedicated coroutine/worker thread, optionally isolated service if tested and justified.

Actual layout inside `implementation/` (kept as-is):
```text
implementation/
  src/                     # Handy React frontend (rebranded to TinyVoice)
  src-tauri/               # Handy Tauri/Rust shell (swap engine, delete unneeded)
  core/
    tinyvoice-core/        # shared TinyASR v10 adapter, catalog, downloader, IPC, ProcessWorker
    tinyvoice-cli/         # offline decode, download, LID, worker-stdio, stress tool
  vendor/tinyasr/          # pinned TinyASR v10 source snapshot (39021c5372df3d311c9968583c60331e03ab097b)
  catalog/
    tinyasr-packs.json     # 38 packs + 2 required + 1 optional companion (HF 7a22af6e...)
  scripts/
  tests/fixtures/
  BUILD_HANDOFF.md
  # Upcoming Phase 3:
  android/                 # native Kotlin InputMethodService + Compose settings
  core/tinyvoice-jni/      # thin JNI bridge sharing tinyvoice-core
```
Depend on TinyASR by pinned Git commit (`39021c5372df3d311c9968583c60331e03ab097b`), not crate version `0.1.0` (both the old multi-language API and current v10 source declare `0.1.0`). Keep the **128 MiB** decompression cap in `pack.rs`.

## Verified facts, hashes, and tuning notes (2026-12-28)
- Official Hugging Face download source revision: `7a22af6ecb5b28aab96afb92be6b528b079a4d7d` (`TelegramMessenger/TinyASR`).
  - `tinylid.bin.gz` (pinned HF source): `3,877,996` bytes, SHA-256 `40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876`. Verified unpacked `tinylid.bin`: `4,443,098` bytes, SHA-256 `fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc`. (The alternate `tinyvoice-docs.zip` listed `3,878,012` bytes / `3c5a84e8...`, not our HF download source.)
  - `en-es-it-pt.tzf.gz`: `32,201,841` bytes, SHA-256 `7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20` (compare against `en-ru-uk` on owner's voice in benchmarking).
- **Handy `src-tauri` engine-swap surface:** `transcribe-cpp` appears across `engine_supervisor/` (worker, supervisor, protocol), `managers/transcription*`, `catalog/`, `language_detection/`, `audio_toolkit/vad/silero.rs`, and `cpu_engine.rs`. Evaluate TinyASR's public `Vad` or Handy's `earshot` for recording VAD.
- **CPU-only / tuning notes:**
  - The discrete GPU is not used: TinyASR has no GPU backend.
  - Set threads explicitly with `set_threads` (start at 4 on the laptop).
  - Pass a monotonic clock in `Options.clock` so live re-decodes pace themselves predictably.
  - On Android: pin the worker thread calling TinyASR to the fastest/big CPU cores (`cpu_capacity`), match thread count to those cores, set `Options.low_cpu = true`, and compile TinyASR with optimization even in debug builds.
  - Manual language selection is the default (partials start immediately); auto TinyLID is opt-in (delays first partials while buffering and loading the matching pack).
  - Insert only on stop (`live_insert` off by default), so cancel removes everything cleanly.
TinyASR ships per-pack INT4 models (compressed around 30–38 MiB), CPU SIMD, streaming and final full-context decoding. The 31.9 MiB English pack includes Russian/Ukrainian; 37 MiB South Indian pack includes Tamil/Telugu/Kannada/Malayalam. Benchmark and memory from upstream are not guarantees on Adel's hardware. Test them. PR #2701 adds optional TinyASR integration but was rejected; branch build requires pinned Silero VAD resource. It describes 38 packs at its revision. Current upstream may differ. Generate manifest from the pinned source; no hand-invented URLs or languages.
- Current header v10 declares one language per recognizer, not "auto" or comma-separated codes. Previous PR handled auto differently. Inspect selected version. For v10 use TinyLID (part of same library), collect short initial speech buffer, detect among eligible available languages, load correct pack, replay buffer and keep language fixed for utterance. On low confidence/no speech, let user choose/fallback to last explicit language with clear indicator. Do not fake automatic multilingual code-switching. For code switching test real mixed speech; optional split at stable pause is experimental.
- C API uses 16 kHz mono float PCM [-1,1]; verify exact chunking, functions and return ownership in pinned tinyasr.h and tinylid.h. Actual v10 header includes tinyasr_version, tinyasr_session_new, tinyasr_file_new, tinyasr_set_threads and tinyasr_free. Don't invent symbols. Returned JSON/string memory is library-owned and must be copied before next call; serialize per-object calls. Use RAII ownership with Drop for models, sessions and file context; native model outlives every session. Decode errors propagate as typed errors; avoid unguarded panics/FFI unwinding.
- Use TinyASR's required Silero VAD asset and optional companion LID/paragraph model only. Treat helper assets as part of TinyASR pipeline, not user-selectable competing recognizers. No transcribe.cpp/Whisper fallback. If v10 differs from fork, port and run tests instead of blindly relying on PR.

## Signal path
OS capture -> bounded input ring -> sample format normalization/downmix -> stateful resampler 16 kHz -> TinyASR session stream -> partial/stable + progress events -> optional final file/full-context refinement -> deterministic text normalization -> preview / one commit -> platform insertion. Mic callback only pushes frames, no allocating large memory or synchronous model calls. Preserve timestamps/sample offsets and don't trim meaningful initial words; start buffering during cold load, bounded with explicit maximum. On silence stop with 'No speech heard' and no output. VAD guides boundaries but do not cut soft speech aggressively; validate. Process max 10-minute default dictation limit, visibly warn and offer continuation. Long or file transcribe use chunked decoding with bounded overlap and deduplication according to upstream API; use temp files only when necessary in app-private dir and remove on completion/cancel/startup recovery.

Proposed internal contracts (illustrative, not claims about upstream API):
```rust
trait SpeechEngine {
    fn load(&mut self, model: &VerifiedPack, opts: EngineOptions) -> Result<(), AsrError>;
    fn begin(&mut self, session: SessionId, lang: Language) -> Result<(), AsrError>;
    fn feed(&mut self, session: SessionId, mono16k: &[f32]) -> Result<Vec<TranscriptEvent>, AsrError>;
    fn finish(&mut self, session: SessionId) -> Result<FinalTranscript, AsrError>;
    fn cancel(&mut self, session: SessionId);
    fn unload(&mut self) -> Result<(), AsrError>;
}
```
Data model: SessionId UUID, generation monotonic, sequence id, immutable stable segments + replaceable partial segment, model id/version, detected language, optional confidence/timestamps (real values only). Final transcript is canonical; reconciliation must NOT append full-text re-decode to partial text. Never expose audio buffers through UI IPC. Event throttle max 10/s, final event unthrottled. Typed actions Start, Feed, Stop, Cancel, Retry, SwitchPack, IdleTimeout, MemoryPressure, Shutdown; events state/level/partial/final/error/insertion_status.

## State machine & concurrency
IdleUnloaded -> Loading -> Listening -> Finalizing -> Delivering -> IdleLoaded -> Unloading -> IdleUnloaded. Separate Download states; downloaded is not loaded. Error returns to idle with explicit recovery. Cancellation invalidates generation, releases microphone promptly, drops in-flight session result, and never calls insertion. One active session across keyboard, desktop tray, and file jobs; reject conflict or queue file jobs, do not switch loaded pack mid-session. Event/session guards ignore late worker events. Hotkey repeat debounced; stop exactly once. Mic device removed transitions to error with buffered text only for explicit manual salvage. Shut down closes capture and joins worker.
### Idle unloading spec
Set monotonic deadline on last finalized/cancelled/failed session or explicit preload completion, only when no active session/file/download into loaded resource. Timer default Linux/Windows 60s, Android 30s. Pause/reschedule at new start; race-safe generation token under worker ownership; stale timer cannot free active session. Unload order: stop audio, cancel/join pending callbacks, drop session/file resources, free recognizer/LID/paragraph resources (or exit dedicated worker), clear large PCM and decoder caches; leave downloaded disk assets. Model status and actual worker RSS/PSS tracked in diagnostics. OS memory allocator may retain pages; worker shutdown is strongest desktop release. Mobile use trim-memory / background policies, obey foreground capture controls; never free in active session. Keep Loaded setting still releases on app shutdown/OS pressure. UI says Unloaded only when handles actually freed. Unit tests fake clock, no sleep-based flaky timer tests; integration tests measure RSS before/loaded/after and repeat 50 cycles.
