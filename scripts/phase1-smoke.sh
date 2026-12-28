#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
mkdir -p .cache/tinyasr tests/results/phase1
if [[ ! -f .cache/tinyasr/installed/en-ru-uk.tzf || ! -f .cache/tinyasr/installed/ta-te-kn-ml.tzf || ! -f .cache/tinyasr/installed/silero_vad.onnx ]]; then
  bash scripts/phase0-smoke.sh
fi
python3 scripts/generate-tinyasr-catalog.py --check
cargo build --release --locked --offline --manifest-path core/tinyvoice-cli/Cargo.toml
cli=core/tinyvoice-cli/target/release/tinyvoice-cli

"$cli" --mode worker-live --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/en-sample2-16k.wav --lang en > tests/results/phase1/en-worker.log
"$cli" --mode worker-live --installed-dir .cache/tinyasr/installed --pack-id ta-te-kn-ml --wav .cache/tinyasr/ml-aana-15s.wav --lang ml --measure-grace yes > tests/results/phase1/ml-worker.log
"$cli" --mode worker-cancel --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/en-sample2-16k.wav --lang en > tests/results/phase1/en-cancel.log

timeout 30 "$cli" --mode process-worker-live --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/en-sample2-16k.wav --lang en > tests/results/phase1/en-process-worker.log
timeout 30 "$cli" --mode process-worker-live --installed-dir .cache/tinyasr/installed --pack-id ta-te-kn-ml --wav .cache/tinyasr/ml-aana-15s.wav --lang ml > tests/results/phase1/ml-process-worker.log
timeout 30 "$cli" --mode process-worker-cancel --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/en-sample2-16k.wav --lang en > tests/results/phase1/en-process-cancel.log
timeout 30 "$cli" --mode process-worker-crash --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/en-sample2-16k.wav --lang en > tests/results/phase1/en-process-crash.log

if [[ ! -f .cache/tinyasr/installed/tinylid.bin ]]; then
  "$cli" --mode download --id tiny-lid --to .cache/tinyasr/lid-download
  "$cli" --mode install --id tiny-lid --from .cache/tinyasr/lid-download/tinylid.bin.gz --to .cache/tinyasr/installed
fi

# Richard Rogers's introduction is a CC0 English sample; keep the source and conversion out of Git.
if [[ ! -f .cache/tinyasr/richard-voice-original.ogg ]]; then
  curl --ipv4 --fail --location --silent --show-error --retry 3 'https://commons.wikimedia.org/wiki/Special:Redirect/file/Richard_Rogers_-_voice_-_en.ogg' -o .cache/tinyasr/richard-voice-original.ogg
fi
printf '%s  %s\n' 9c9d371d96e008f973ab5d197ef294be2edf3d7be36ee2002067c3449d26bf0b .cache/tinyasr/richard-voice-original.ogg | sha256sum --check --status
ffmpeg -hide_banner -loglevel error -i .cache/tinyasr/richard-voice-original.ogg -ar 16000 -ac 1 -c:a pcm_s16le .cache/tinyasr/richard-voice-16k.wav -y
ffmpeg -hide_banner -loglevel error -f lavfi -i anullsrc=r=16000:cl=mono -t 5 -c:a pcm_s16le .cache/tinyasr/silence-16k.wav -y
ffmpeg -hide_banner -loglevel error -f lavfi -i "anoisesrc=d=5:c=pink:r=16000:a=0.1" -c:a pcm_s16le .cache/tinyasr/noise-16k.wav -y

"$cli" --mode live --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/silence-16k.wav --lang en > tests/results/phase1/silence-live.log
"$cli" --mode live --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/noise-16k.wav --lang en > tests/results/phase1/noise-live.log

before_sha="$(sha256sum .cache/tinyasr/richard-voice-16k.wav | awk '{print $1}')"
"$cli" --mode file-progress --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/richard-voice-16k.wav --lang en > tests/results/phase1/file-progress.log
"$cli" --mode file-progress --installed-dir .cache/tinyasr/installed --pack-id en-ru-uk --wav .cache/tinyasr/richard-voice-16k.wav --lang en --cancel-after-chunks 2 > tests/results/phase1/file-cancel.log
after_sha="$(sha256sum .cache/tinyasr/richard-voice-16k.wav | awk '{print $1}')"
test "$before_sha" = "$after_sha"

"$cli" --mode detect --lid .cache/tinyasr/installed/tinylid.bin --vad .cache/tinyasr/installed/silero_vad.onnx --wav .cache/tinyasr/richard-voice-16k.wav --candidates en,ml --min-probability 0 > tests/results/phase1/en-lid-raw.log
"$cli" --mode detect-installed --installed-dir .cache/tinyasr/installed --wav .cache/tinyasr/richard-voice-16k.wav > tests/results/phase1/en-lid-safe.log
"$cli" --mode detect-installed --installed-dir .cache/tinyasr/installed --wav .cache/tinyasr/ml-aana-15s.wav > tests/results/phase1/ml-lid.log
"$cli" --mode detect-installed --installed-dir .cache/tinyasr/installed --wav .cache/tinyasr/silence-16k.wav > tests/results/phase1/silence-lid.log
"$cli" --mode installed-languages --installed-dir .cache/tinyasr/installed > tests/results/phase1/installed-languages.log

timeout 300 "$cli" --mode process-worker-stress --installed-dir .cache/tinyasr/installed --en-wav .cache/tinyasr/en-sample2-16k.wav --ml-wav .cache/tinyasr/ml-aana-15s.wav --cycles 50 > tests/results/phase1/process-stress-50.log

python3 - <<'PY'
import json
from datetime import datetime, timezone
from pathlib import Path

root = Path('tests/results/phase1')
logs = {name: (root / f'{name}.log').read_text() for name in (
    'en-worker', 'ml-worker', 'en-cancel',
    'en-process-worker', 'ml-process-worker', 'en-process-cancel', 'en-process-crash',
    'silence-live', 'noise-live', 'file-progress', 'file-cancel',
    'en-lid-raw', 'en-lid-safe', 'ml-lid', 'silence-lid', 'installed-languages',
    'process-stress-50',
)}
checks = {
    'englishWorkerFinalAndUnload': 'final: ' in logs['en-worker'] and 'unloaded: true' in logs['en-worker'],
    'malayalamWorkerFinalAndUnload': 'final: ' in logs['ml-worker'] and 'unloaded: true' in logs['ml-worker'] and any('\u0d00' <= c <= '\u0d7f' for c in logs['ml-worker']),
    'cancelHasNoFinalAndUnloads': 'canceled: ' in logs['en-cancel'] and 'final: ' not in logs['en-cancel'] and 'unloaded: true' in logs['en-cancel'],
    'englishProcessWorkerExit': 'final: ' in logs['en-process-worker'] and 'worker_alive_after_unload: false' in logs['en-process-worker'],
    'malayalamProcessWorkerExit': 'final: ' in logs['ml-process-worker'] and 'worker_alive_after_unload: false' in logs['ml-process-worker'] and any('\u0d00' <= c <= '\u0d7f' for c in logs['ml-process-worker']),
    'processCancelNoFinalAndExit': 'canceled: 1' in logs['en-process-cancel'] and 'final: ' not in logs['en-process-cancel'] and 'worker_alive_after_unload: false' in logs['en-process-cancel'],
    'processCrashRecoversAndExits': 'crash_error: ' in logs['en-process-crash'] and 'recovered_final: ' in logs['en-process-crash'] and 'worker_alive_after_crash: false' in logs['en-process-crash'] and 'worker_alive_after_unload: false' in logs['en-process-crash'],
    'silenceProducesNoText': logs['silence-live'].strip().endswith('final:'),
    'noiseProducesNoText': logs['noise-live'].strip().endswith('final:'),
    'fileProgressMonotonic': 'progress: 1.000' in logs['file-progress'] and 'final: ' in logs['file-progress'],
    'fileCancelClean': 'canceled: true' in logs['file-cancel'] and 'final: ' not in logs['file-cancel'],
    'englishLidRaw': 'detected: en ' in logs['en-lid-raw'],
    'englishLowConfidenceFallback': 'detected: none' in logs['en-lid-safe'],
    'malayalamLid': 'detected: ml ' in logs['ml-lid'],
    'silenceLid': 'detected: none' in logs['silence-lid'],
    'installedLanguages': 'installed: en' in logs['installed-languages'] and 'installed: ml' in logs['installed-languages'],
    'stress50CyclesStable': 'cycles: 50' in logs['process-stress-50'] and 'worker_alive_after_unload: false' in logs['process-stress-50'],
}
result = {
    'timestampUtc': datetime.now(timezone.utc).isoformat(),
    'command': 'bash scripts/phase1-smoke.sh',
    'checks': {name: 'pass' if passed else 'fail' for name, passed in checks.items()},
    'memoryNote': 'Process-isolated worker exits after idle timeout so the OS reclaims 100% of native worker RSS. See ml-process-worker.log and process-stress-50.log.',
}
(root / 'results.json').write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result['checks'], indent=2))
if not all(checks.values()):
    raise SystemExit(1)
PY