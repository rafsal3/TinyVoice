#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
mkdir -p .cache/tinyasr tests/results/phase0

fetch_verified() {
  local name="$1" hash="$2" url="$3"
  if [[ ! -f ".cache/tinyasr/$name" ]]; then
    curl --ipv4 --fail --location --silent --show-error --retry 3 "$url" -o ".cache/tinyasr/$name"
  fi
  printf '%s  %s\n' "$hash" ".cache/tinyasr/$name" | sha256sum --check --status
}

revision=7a22af6ecb5b28aab96afb92be6b528b079a4d7d
base="https://huggingface.co/TelegramMessenger/TinyASR/resolve/$revision/models"
fetch_verified en-ru-uk.tzf.gz 5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53 "$base/en-ru-uk.tzf.gz"
fetch_verified ta-te-kn-ml.tzf.gz 650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853 "$base/ta-te-kn-ml.tzf.gz"
fetch_verified silero_vad.onnx.gz 4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13 "$base/silero_vad.onnx.gz"

for file in en-ru-uk.tzf.gz ta-te-kn-ml.tzf.gz silero_vad.onnx.gz; do
  gzip -t ".cache/tinyasr/$file"
done

# CC0 English speech by Vanitha.05 and CC BY-SA 3.0 Malayalam speech by Sreeraj PS.
fetch_verified sample2-original.wav e2b03e05f08577af9ef8051cdb723e892f92e554a1b34b276898f57650f28ed8 'https://commons.wikimedia.org/wiki/Special:Redirect/file/Sample2.wav'
fetch_verified ml-aana-original.ogg 7609a3f5f3ba942d39ed9c3cfa78c5d1e8b8a4f50329953cf2e214ec41f1453d 'https://commons.wikimedia.org/wiki/Special:Redirect/file/Ml-Aana(Elephant)_Part1.ogg'
ffmpeg -hide_banner -loglevel error -i .cache/tinyasr/sample2-original.wav -ar 16000 -ac 1 -c:a pcm_s16le .cache/tinyasr/en-sample2-16k.wav -y
ffmpeg -hide_banner -loglevel error -i .cache/tinyasr/ml-aana-original.ogg -t 15 -ar 16000 -ac 1 -c:a pcm_s16le .cache/tinyasr/ml-aana-15s.wav -y

cargo build --release --locked --manifest-path core/tinyvoice-cli/Cargo.toml
cli=core/tinyvoice-cli/target/release/tinyvoice-cli
mkdir -p .cache/tinyasr/installed
for id in en-ru-uk ta-te-kn-ml silero-vad; do
  case "$id" in
    silero-vad) filename=silero_vad.onnx.gz ;;
    *) filename="$id.tzf.gz" ;;
  esac
  if [[ ! -f ".cache/tinyasr/installed/${filename%.gz}" ]]; then
    "$cli" --mode install --id "$id" --from ".cache/tinyasr/$filename" --to .cache/tinyasr/installed
  fi
done
"$cli" --model .cache/tinyasr/installed/en-ru-uk.tzf --vad .cache/tinyasr/installed/silero_vad.onnx --wav .cache/tinyasr/en-sample2-16k.wav --lang en --mode live > tests/results/phase0/en-live.log
"$cli" --model .cache/tinyasr/installed/ta-te-kn-ml.tzf --vad .cache/tinyasr/installed/silero_vad.onnx --wav .cache/tinyasr/ml-aana-15s.wav --lang ml --mode live > tests/results/phase0/ml-live.log
"$cli" --model .cache/tinyasr/installed/en-ru-uk.tzf --vad .cache/tinyasr/installed/silero_vad.onnx --wav .cache/tinyasr/en-sample2-16k.wav --lang en --mode file > tests/results/phase0/en-file.log
"$cli" --model .cache/tinyasr/installed/ta-te-kn-ml.tzf --vad .cache/tinyasr/installed/silero_vad.onnx --wav .cache/tinyasr/ml-aana-15s.wav --lang ml --mode file > tests/results/phase0/ml-file.log

python3 - <<'PY'
import json
import platform
from datetime import datetime, timezone
from pathlib import Path

root = Path('tests/results/phase0')
cases = {}
for lang in ('en', 'ml'):
    for mode in ('live', 'file'):
        name = f'{lang}-{mode}'
        path = root / f'{name}.log'
        lines = path.read_text().splitlines()
        final = [line[7:] for line in lines if line.startswith('final: ')]
        partials = [line[9:] for line in lines if line.startswith('partial: ') and line[9:]]
        passed = len(final) == 1 and bool(final[0]) and (mode == 'file' or bool(partials))
        cases[name] = {
            'status': 'pass' if passed else 'fail',
            'evidence': str(path),
            'nonemptyPartials': len(partials),
            'finalCharacters': len(final[0]) if final else 0,
        }
result = {
    'timestampUtc': datetime.now(timezone.utc).isoformat(),
    'platform': platform.platform(),
    'engineRevision': '39021c5372df3d311c9968583c60331e03ab097b',
    'modelRevision': '7a22af6ecb5b28aab96afb92be6b528b079a4d7d',
    'command': 'bash scripts/phase0-smoke.sh',
    'cases': cases,
}
(root / 'results.json').write_text(json.dumps(result, indent=2, ensure_ascii=False) + '\n')
print(json.dumps(cases, indent=2))
if any(case['status'] != 'pass' for case in cases.values()):
    raise SystemExit(1)
PY
