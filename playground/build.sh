#!/usr/bin/env bash
# Builds the playground into playground/dist: the page, and beside it
# assets/<hash>/ holding the wasm package (web target), Shawline Mono, the
# corpus programs and examples/ sheets, gallery.json, and the scripts and
# style, plus node/, the wasm package's
# Node target for test.mjs. Serve it with `python3 -m http.server -d playground/dist`.
#
# The hash is of the assets' contents, so a browser holding a cached page
# fetches only files of that page's own build, never an app.js of one build
# beside the wasm of another.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
dist="$here/dist"
staging="$dist/assets/staging"
target="$root/target/wasm32-unknown-unknown/release"

rm -rf "$dist"
mkdir -p "$staging/examples"

# Size over speed: the playground's programs are tiny, the download isn't.
CARGO_PROFILE_RELEASE_OPT_LEVEL=z \
CARGO_PROFILE_RELEASE_LTO=true \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  cargo build --manifest-path "$root/Cargo.toml" -p shawline-wasm \
    --target wasm32-unknown-unknown --release

wasm-bindgen --target web --no-typescript --out-dir "$staging/pkg" "$target/shawline_wasm.wasm"
wasm-bindgen --target nodejs --no-typescript --out-dir "$dist/node" "$target/shawline_wasm.wasm"
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz "$staging/pkg/shawline_wasm_bg.wasm" -o "$staging/pkg/shawline_wasm_bg.wasm"
fi

cargo run --quiet --manifest-path "$root/Cargo.toml" -p shawline-font --example build -- "$staging/ShawlineMono.ttf"

# Every valid corpus program (01–79, corpus/README.md), each ASCII twin
# listed after its canonical program, plus a manifest for the picker.
names=()
for f in "$root"/corpus/[0-7][0-9]-*.shaw; do
  case "$f" in *.fmt.shaw | *-ascii.shaw) continue ;; esac
  for g in "$f" "${f%.shaw}-ascii.shaw"; do
    [ -e "$g" ] || continue
    cp "$g" "$staging/examples/"
    names+=("\"$(basename "$g" .shaw)\"")
  done
done
# Then the sheets in examples/, after the corpus as in the gallery.
for f in "$root"/examples/*.shaw; do
  cp "$f" "$staging/examples/"
  names+=("\"$(basename "$f" .shaw)\"")
done
(IFS=,; echo "[${names[*]}]") > "$staging/examples/index.json"
cp "$here/gallery.json" "$staging/"

cp "$here"/style.css "$here"/app.js "$here"/tour.js "$here"/drafts.js "$here"/docs.js "$here"/gallery.js "$here"/links.js "$here"/poster.js \
  "$here"/flight.js "$here"/layer.js "$here"/worker.js "$here"/studio.js "$here"/palette.js "$here"/view.js "$staging/"

hash="$(cd "$staging" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 | shasum -a 256 | cut -c1-12)"
mv "$staging" "$dist/assets/$hash"
sed "s#{{assets}}#assets/$hash#g" "$here/index.html" > "$dist/index.html"

echo "built $dist, assets/$hash ($(wc -c < "$dist/assets/$hash/pkg/shawline_wasm_bg.wasm" | tr -d ' ') byte wasm)"
