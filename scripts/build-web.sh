#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../web"
npm ci --no-audit --no-fund
npm test
npm run build
dest=../apps/vab-server/ui-web
rm -rf "$dest"
mkdir -p "$dest"
cp -r dist/. "$dest"/
echo "ui-web: $(find "$dest" -type f | wc -l) files, $(du -sk "$dest" | cut -f1) KB"
