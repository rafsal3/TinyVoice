# Phase 0 Notes — Why it works

## What Phase 0 built
We pinned exact commits of Handy (`cbde284ecdd9c157a9fea81ee7459b4967f9d840`), TinyASR (`39021c5372df3d311c9968583c60331e03ab097b`), and the official Hugging Face model repository (`7a22af6ecb5b28aab96afb92be6b528b079a4d7d`), vendored TinyASR source (v10) under `implementation/vendor/tinyasr`, and ran real English and Malayalam streaming + file decodes with licensed speech fixtures on the Linux laptop.

## Plain analogies
- **Pinning a Git commit instead of version `0.1.0`:** like ordering a specific printing of a textbook by ISBN + print run instead of saying "Edition 1." Both the older multi-language TinyASR and the newer single-language v10 TinyASR call themselves `0.1.0`, so only the commit SHA guarantees we compile the exact API we audited.
- **One language per session (TinyASR v10):** like telling a stenographer before the meeting starts whether to write English or Malayalam. Because English (`en-ru-uk`) and Malayalam (`ta-te-kn-ml`) live in different `.tzf` model files, switching languages means loading the matching pack.
- **Silero VAD (Voice Activity Detection):** like a smart mic gate that listens for human speech vs silence or fan noise, so TinyASR knows where sentences pause and avoids inventing words during silence.

## Rejected alternative
We looked at basing the fork directly on Handy PR #2701's branch. We rejected it because its merge base was behind Handy `main` and its adapter targeted TinyASR's older multi-language API. Instead, we kept newer Handy `main` and called TinyASR v10 directly.

## Pending from Phase 0
- Android phone benchmark over `adb` (reference mid-range Android 15 arm64-v8a phone) — required before Phase 2.
- `tinylid.bin.gz` hash reconciliation: confirmed the pinned Hugging Face file (`3,877,996` bytes, SHA-256 `40237963...`) unpacks to `4,443,098` bytes with SHA-256 `fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc` (exact match).
