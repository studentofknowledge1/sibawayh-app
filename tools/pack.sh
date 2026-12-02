#!/usr/bin/env bash
# Packs data/*.db into target/packed, unless it is already packed from these very dbs (the sha256s in
# its manifest.json). Run by the installer's build before bundling (src-tauri/tauri.bundle.json), so a release never
# ships a stale pack.
set -euo pipefail
cd "$(dirname "$0")/.."
out=target/packed
fresh=1
for db in lexicon.db books.db; do
  sum=$(sha256sum "data/$db" | cut -d' ' -f1)
  grep -q "\"source_sha256\": \"$sum\"" "$out/manifest.json" 2>/dev/null || fresh=0
done
if [[ $fresh == 1 ]]; then
  echo "target/packed: packed from these dbs"
else
  CARGO_BUILD_JOBS=6 cargo run --release --locked -q -p sibawayh-db --bin sibawayh-pack -- data "$out"
fi
