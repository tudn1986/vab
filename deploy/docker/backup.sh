#!/usr/bin/env bash
set -euo pipefail
DEST="${1:-./vab-backups}"; KEEP="${2:-14}"; SVC="${VAB_SERVICE:-vab}"
STAMP="$(date +%Y%m%d-%H%M%S)"; mkdir -p "$DEST"
DC=(docker compose); [ -n "${VAB_COMPOSE_FILES:-}" ] && DC=(docker compose $VAB_COMPOSE_FILES)
FILES=$("${DC[@]}" exec -T "$SVC" sh -c 'ls /vab/data/*.vab 2>/dev/null' || true)
[ -n "$FILES" ] || { echo "Không có tệp dữ liệu .vab nào trong /vab/data"; exit 1; }
for f in $FILES; do
  code="$(basename "$f" .vab)"
  "${DC[@]}" exec -T "$SVC" vab-cli backup --data "$f" --out /vab/backups >/dev/null
  latest=$("${DC[@]}" exec -T "$SVC" sh -c "ls -1t /vab/backups/$code-*.vab | head -1" | tr -d '\r')
  out="$DEST/$code-$STAMP.vab"
  "${DC[@]}" cp "$SVC:$latest" "$out"
  tmp="$(mktemp -d)"; mkdir -p "$tmp/data"; cp "$out" "$tmp/data/$code.vab"
  docker run --rm --entrypoint vab-cli -v "$tmp:/t" "$("${DC[@]}" images -q "$SVC" | head -1)" verify --data "/t/data/$code.vab" >/dev/null \
    && echo "$(date -Is) $code: đã sao lưu $out và kiểm tra toàn vẹn bản sao đạt" \
    || { echo "$(date -Is) $code: BẢN SAO LƯU $out KHÔNG ĐẠT kiểm tra toàn vẹn" >&2; rm -rf "$tmp"; exit 2; }
  rm -rf "$tmp"
  ls -1t "$DEST/$code-"*.vab 2>/dev/null | tail -n +"$((KEEP + 1))" | xargs -r rm -f --
done
