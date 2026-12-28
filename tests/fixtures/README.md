# Synthetic speech fixtures

These are generated speech, not personal recordings. They are research fixtures for checking that a real TinyASR build accepts English and Malayalam audio. Recognition accuracy against these voices is exploratory; synthesized pronunciation may differ from natural speech.

Generation uses eSpeak NG (GPL-3.0-or-later) and FFmpeg on the local build machine:

```sh
espeak-ng -v en-us -s 135 -w en-original.wav 'Please write a short note about the weather tomorrow.'
ffmpeg -i en-original.wav -ar 16000 -ac 1 -c:a pcm_s16le en-weather-16k.wav
espeak-ng -v ml -s 125 -w ml-original.wav 'നാളെ രാവിലെ എനിക്ക് ഒരു ചെറിയ സന്ദേശം അയയ്ക്കൂ'
ffmpeg -i ml-original.wav -ar 16000 -ac 1 -c:a pcm_s16le ml-message-16k.wav
```

The intermediate `*-original.wav` files are omitted. The two resampled eSpeak fixtures are tracked. The synthetic English voice produced no words, and the synthetic Malayalam voice produced only a fragment in the first spike; these are retained as difficult fixtures, not passing accuracy tests.

The passing smoke test uses separate natural speech samples downloaded only when `scripts/phase0-smoke.sh` is run:

- [English Sample2.wav](https://commons.wikimedia.org/wiki/File:Sample2.wav), Vanitha.05, CC0 1.0. The test converts it to 16 kHz mono PCM16. Original SHA-256: `e2b03e05f08577af9ef8051cdb723e892f92e554a1b34b276898f57650f28ed8`.
- [Malayalam spoken article, Ml-Aana(Elephant) Part1.ogg](https://commons.wikimedia.org/wiki/File:Ml-Aana(Elephant)_Part1.ogg), Sreeraj PS (Ezhuttukari), CC BY-SA 3.0. The test uses its first 15 seconds, converted to 16 kHz mono PCM16. Original SHA-256: `7609a3f5f3ba942d39ed9c3cfa78c5d1e8b8a4f50329953cf2e214ec41f1453d`.
- [Richard Rogers voice introduction](https://commons.wikimedia.org/wiki/File:Richard_Rogers_-_voice_-_en.ogg), Vera de Kok, CC0 1.0. Phase 1 uses this longer English recording to inspect TinyLID confidence. Original SHA-256: `9c9d371d96e008f973ab5d197ef294be2edf3d7be36ee2002067c3449d26bf0b`.

The natural speech downloads and converted files stay in `.cache/` and are excluded from Git. The logs in `tests/results/phase0/` contain transcripts from these public fixtures only.
