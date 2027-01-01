#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
arch=${1:-universal}
case "$arch" in
  universal) targets="aarch64-apple-darwin x86_64-apple-darwin" ;;
  arm64) targets=aarch64-apple-darwin ;;
  x86_64) targets=x86_64-apple-darwin ;;
  *) echo "kiến trúc không hợp lệ: $arch" >&2; exit 2 ;;
esac
version=$(cargo pkgid -p vab-server); version=${version##*[#@]}
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0}
for t in $targets; do
  rustup target add "$t"
  cargo build --release --locked --target "$t" --bin vab --bin vab-cli
done
mkdir -p dist
stage="dist/build-$(date +%Y%m%d-%H%M%S)/VAB"
mkdir -p "$stage"/{data,backups,logs}
for b in vab vab-cli; do
  files=()
  for t in $targets; do files+=("target/$t/release/$b"); done
  if [ "${#files[@]}" -gt 1 ]; then lipo -create -output "$stage/$b" "${files[@]}"; else cp "${files[0]}" "$stage/$b"; fi
  chmod +x "$stage/$b"
done
for d in data backups logs; do cp "packaging/$d.README.txt" "$stage/$d/README.txt"; done
printf '#!/bin/sh\ncd "$(dirname "$0")" && exec ./vab "$@"\n' > "$stage/VAB.command"
chmod +x "$stage/VAB.command"
sed "s/@VERSION@/$version/g" packaging/HUONG-DAN-CHAY-MACOS.txt > "$stage/HUONG-DAN-CHAY.txt"
cp LICENSE NOTICE "$stage/"
python3 scripts/third-party.py "${targets%% *}" "$stage/THIRD-PARTY-NOTICES.txt"
printf 'Ma nguon cua ban VAB %s (GNU AGPL-3.0-or-later):\nhttps://github.com/tudn1986/vab/tree/v%s\n' "$version" "$version" > "$stage/MA-NGUON.txt"
commit=$(git rev-parse --short HEAD 2>/dev/null || echo "khong co .git")
printf 'VAB %s\nCommit: %s\nBuilt: %s\nToolchain: %s\n' "$version" "$commit" "$(date '+%Y-%m-%d %H:%M')" "$(rustc --version)" > "$stage/VERSION.txt"
(cd "$stage" && find . -type f ! -name SHA256SUMS.txt | sort | while read -r f; do shasum -a 256 "$f"; done > SHA256SUMS.txt)
zip="VAB-$version-macos-$arch.zip"
rm -f "dist/$zip"
(cd "$(dirname "$stage")" && zip -qry "../$zip" VAB)
(cd dist && shasum -a 256 "$zip" > "$zip.sha256")
echo "Package: dist/$zip"
