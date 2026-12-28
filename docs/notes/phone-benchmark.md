# Phone & Laptop Benchmark Notes (before Phase 2)

Measured on **2026-12-28** using `implementation/core/tinyvoice-bench` (TinyASR v10 commit `39021c5372df3d311c9968583c60331e03ab097b`, release build, `beam=4`, monotonic `Options.clock`, verified HF packs at `7a22af6ecb5b28aab96afb92be6b528b079a4d7d`). No transcripts or audio were logged.

## Plain analogies
- **Real-time factor (RTF):** how many seconds the computer takes to read 1 second of speech. `RTF = 0.034` means decoding 10 seconds of speech took ~0.34 seconds (**29× faster than real time**).
- **Big-core pinning (`cpu_capacity`):** your mid-range arm64-v8a SoC has 6 small "efficiency" cores (`capacity=481`) and 2 fast "performance" cores (`capacity=1024`). TinyASR splits math steps and waits for the slowest helper to finish — so putting 4 helpers onto 2 fast cores (or letting them spill onto slow cores) makes everyone wait on the slowest lane. Pinning strictly to the 2 big cores with **2 threads** won every test.
- **First-partial delay vs. leading silence:** a WAV file may start with quiet air before the person actually talks. We report both total wall time from stream start and time relative to `ffmpeg silencedetect` onset (`-35 dB`).

## Hardware
- **Laptop:** Linux x86_64, Linux Wayland, x86_64 desktop CPU (`threads=4`, `low_cpu=false`).
- **Phone:** reference Android phone (`android-arm64-ref`), Android 15 (API 35), `arm64-octa` (mid-range arm64-v8a SoC), `arm64-v8a`, `cpu0..5=481`, `cpu6..7=1024` (`pinned_to_big_cores=true`, `low_cpu=true`, built with NDK `28.2.13676358` API 29 clang).

## Results

### File mode (RTF — target: `< 0.1` laptop, `< 0.5` phone)
| Device | Pack / Lang | Audio (s) | Threads | Load (ms) | Decode (ms) | RTF | Peak RSS (KiB) | After Drop (KiB) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Laptop | `en-ru-uk.tzf` / `en` | 9.347 | 4 | 339.4 | 207.6 | **0.0222** | 72,768 | 71,104 (glibc) |
| Laptop | `ta-te-kn-ml.tzf` / `ml` | 15.000 | 4 | 354.9 | 1,047.0 | **0.0698** | 123,944 | 103,784 (glibc) |
| Phone | `en-ru-uk.tzf` / `en` | 9.347 | 1 | 286.8 | 417.6 | 0.0447 | 75,880 | 13,180 |
| **Phone** | **`en-ru-uk.tzf` / `en`** | **9.347** | **2** | **286.0** | **320.4** | **0.0343** | **85,300** | **7,708** |
| Phone | `en-ru-uk.tzf` / `en` | 9.347 | 4 | 284.8 | 339.8 | 0.0364 | 80,556 | 16,568 |
| Phone | `ta-te-kn-ml.tzf` / `ml` | 15.000 | 1 | 300.3 | 2,390.1 | 0.1593 | 97,772 | 13,780 |
| **Phone** | **`ta-te-kn-ml.tzf` / `ml`** | **15.000** | **2** | **302.8** | **1,523.9** | **0.1016** | **114,080** | **11,264** |
| Phone | `ta-te-kn-ml.tzf` / `ml` | 15.000 | 4 | 298.4 | 1,640.9 | 0.1094 | 121,116 | 14,180 |

### Realtime live mode (`--realtime`, manual language)
| Device | Lang | Threads | Partials | First partial from start (ms) | Audio fed at 1st partial (ms) | Stop-to-final (ms) | Peak RSS (KiB) | After Drop (KiB) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Laptop | `en` | 4 | 18 | 1,613.8 | 1,600.0 | **145.2** | 82,880 | 72,044 |
| Laptop | `ml` | 4 | 29 | **475.8** | 500.0 | 893.8 | 100,608 | 81,912 |
| Phone | `en` | 2 | 13 | 1,722.6 | 1,800.0 | **207.6** | 90,032 | 7,900 |
| Phone | `ml` | 2 | 17 | **672.5** | 700.0 | **1,105.3** | 101,240 | 15,000 |

**Leading-silence note (`ffmpeg silencedetect -35 dB`):**
- `en-sample2-16k.wav` has initial silence `0.00–0.755 s`, brief sound, then silence `0.780–1.029 s` and `1.095–1.292 s`. Subtracting `0.755 s` gives ~`859 ms` (laptop) / `968 ms` (phone); subtracting `1.292 s` gives ~`322 ms` (laptop) / `431 ms` (phone). Both pass `< 1 s` laptop / `< 2 s` phone even from stream start on the phone.
- `ml-aana-15s.wav` has initial silence `0.00–0.254 s`, giving ~`222 ms` (laptop) / `418 ms` (phone) after speech onset.

## Key takeaways for Phase 3 (Android IME)
1. **Use `threads=2` pinned to big cores (`cpu_capacity >= 0.9 * max`) + `Options.low_cpu = true`** on this device; 2 threads beat both 1 and 4 threads in every test.
2. **Android Bionic allocator reclaims ~90–95% of model RAM in-process on `drop(models)`** (`65.4 MiB → 7.7 MiB` EN, `64.7 MiB → 11.3 MiB` ML). Linux glibc did not, which is why desktop uses an isolated worker process that exits on idle.
3. **One minor note:** laptop 15 s Malayalam `stop_to_final_ms` was `893.8 ms` (vs `800 ms` stretch target for 5–10 s speech); phone `1,105.3 ms` passed the `1,500 ms` target.
4. **Still not measured:** 20-utterance p50/p95 with live microphone capture, `en-es-it-pt` comparison, WER/CER on owner's voice, and Android `dumpsys meminfo` PSS inside a real IME service.

## Rejected alternative
We skipped building the full Kotlin IME + JNI bridge just for the benchmark, because Gradle/AudioRecord/UI overhead would obscure raw TinyASR performance on mid-range arm64-v8a SoC.
