# Phase 1 Notes — Why it works

## What Phase 1 built
We built `core/tinyvoice-core` and `core/tinyvoice-cli` (`implementation/core/`):
- Full pinned 38-pack catalog (`catalog/tinyasr-packs.json`), generated deterministically by `scripts/generate-tinyasr-catalog.py`.
- SHA-256 verification before bounded decompression (128 MiB cap) plus atomic `.receipt.json` install receipts for packs lacking manifest unpacked hashes.
- Hardened downloader with validated HTTP `Range` resume, disk-space guard (`statvfs`), writer lock, cancel cleanup, and existing-file preservation (5 loopback mock-HTTP tests + redirect guard).
- Single-thread native worker (`CoreWorker`), streaming audio normalizer (`16/44.1/48 kHz`, mono/stereo, PCM16/float32), TinyLID candidate filtering restricted to verified installed packs, and monotonic file progress (`decode_file_with_progress`).
- Process-isolated desktop worker (`ipc.rs` + `process_worker.rs`) with lazy spawn, crash recovery, and full OS memory reclamation on idle exit.

## Plain analogies
- **Bounded queue / ring buffer:** like a conveyor belt with 64 trays between the microphone and the transcriber. The mic drops audio onto a tray and leaves instantly (never stalling), and if all 64 trays fill up, we raise an explicit `QueueFull` error instead of silently losing words or consuming endless RAM.
- **Generation numbers:** like ticket numbers at a deli counter. Every recording gets a new number (1, 2, 3, ...). If you cancel ticket #4 and start ticket #5, any late result labeled #4 is thrown straight into the trash so stale text can never land in your app.
- **Process isolation & RSS reclamation:** running TinyASR inside a separate helper process is like keeping a heavy power tool in a shed outside your house. Inside the same process, Linux's allocator (`glibc`) kept `107,836 KiB` reserved even after we dropped the Malayalam model. When the helper process exits after the idle timer, the OS closes the shed and reclaims **100%** of its memory (`59,448 KiB → 0 KiB`; host stayed around `5.4–5.9 MiB` across 50 alternating cycles).
- **AB-BA pipe deadlock (caught and fixed in smoke testing):** imagine two people trying to hand each other a full box through two narrow mail slots while each locks the only door before checking the slot. Our main thread held the state lock while writing audio to a full stdin pipe, while the reader thread held nothing on stdout and waited for that same lock. Splitting stdin into its own mutex and *never* holding the state lock across pipe I/O, `child.wait()`, or `thread::join()` eliminated the deadlock by construction.
- **Install receipts:** when a full pack is downloaded and its compressed SHA-256 passes, unpacking produces a `.tzf` file plus a small `.receipt.json` seal recording the exact decompressed hash and catalog revision. Every later load checks that seal so a tampered or swapped file is rejected even offline.

## Rejected alternative
We considered keeping TinyASR in-process inside the desktop app and only calling `drop(models)` on idle. Real testing on Linux disproved that: RSS stayed at `107,836 KiB` 10 seconds after unload (from a `4,880 KiB` baseline). Process isolation fixed both memory reclamation (+1.09% host RSS after 50 cold cycles) and crash safety (`SIGKILL` emits `Error`, never `Final`, and the next session spawns cleanly).

## Remaining items (not claimed done)
- Phone benchmark over `adb` (before Phase 2).
- `Options.clock` monotonic clock wiring and `low_cpu = true` toggle for Android.
- Non-WAV file decoders (MP3/M4A/OGG belong to desktop/Android platform adapters).
- Physical mic capture, WER/CER against independently verified transcripts, and 20-utterance p50/p95 latency benchmarks.
