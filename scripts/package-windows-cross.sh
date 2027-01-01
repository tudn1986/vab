#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
t=x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo_home=${CARGO_HOME:-$HOME/.cargo}
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$PWD=/vab"
export CFLAGS_x86_64_pc_windows_gnu="${CFLAGS_x86_64_pc_windows_gnu:-} -ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$PWD=/vab"
version=$(cargo pkgid -p vab-server); version=${version##*[#@]}
cargo build --release --locked --target $t --bin vab --bin vab-cli
mkdir -p dist
stage="dist/build-$(date +%Y%m%d-%H%M%S)/VAB"
mkdir -p "$stage"/{data,backups,logs}
cp target/$t/release/vab.exe "$stage/VAB.exe"
cp target/$t/release/vab-cli.exe "$stage/vab-cli.exe"
for d in data backups logs; do cp "packaging/$d.README.txt" "$stage/$d/README.txt"; done
sed "s/@VERSION@/$version/g" packaging/HUONG-DAN-CHAY.txt > "$stage/HUONG-DAN-CHAY.txt"
cp LICENSE NOTICE "$stage/"
python3 scripts/third-party.py "$t" "$stage/THIRD-PARTY-NOTICES.txt"
printf 'Ma nguon cua ban VAB %s (GNU AGPL-3.0-or-later):\r\nhttps://github.com/tudn1986/vab/tree/v%s\r\n' "$version" "$version" > "$stage/MA-NGUON.txt"
mkdir -p "$stage/icons"
cp apps/vab-server/icons/vab-*.ico "$stage/icons/"
printf '@echo off\r\nstart "" "%%~dp0VAB.exe" --background %%*\r\necho VAB dang chay ngam. Dung: Dung-VAB.cmd\r\ntimeout /t 3 >nul\r\n' > "$stage/Chay-ngam-VAB.cmd"
printf '@echo off\r\n"%%~dp0VAB.exe" --stop\r\npause\r\n' > "$stage/Dung-VAB.cmd"
printf '@echo off\r\necho Bieu tuong: 1 Xanh VAB, 2 So cai, 3 Bieu do, 4 Dong xu, 5 Ban tinh, 6 Con dau\r\nset /p N=Chon so (1-6): \r\n"%%~dp0VAB.exe" --shortcut %%N%%\r\npause\r\n' > "$stage/Doi-bieu-tuong-VAB.cmd"
commit=${VAB_COMMIT:-$(git rev-parse --short HEAD 2>/dev/null || echo "khong co .git")}
printf 'VAB %s\r\nCommit: %s\r\nBuilt: %s\r\nToolchain: %s (%s)\r\n' "$version" "$commit" "$(date '+%Y-%m-%d %H:%M')" "$(rustc --version)" "$t" > "$stage/VERSION.txt"
(cd "$stage" && find . -type f ! -name SHA256SUMS.txt -printf '%P\n' | sort | while read -r f; do printf '%s  %s\r\n' "$(sha256sum "$f" | cut -d' ' -f1)" "${f//\//\\}"; done > SHA256SUMS.txt)
zip="VAB-$version-win64-portable.zip"
rm -f "dist/$zip"
(cd "$(dirname "$stage")" && zip -qr "../$zip" VAB)
(cd dist && sha256sum "$zip" > "$zip.sha256")
echo "Package: dist/$zip"
