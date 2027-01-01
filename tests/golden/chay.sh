#!/usr/bin/env bash
# Bộ số liệu chuẩn và sổ sinh ngẫu nhiên (VAB-GOV-002).
# Dùng: bash tests/golden/chay.sh [số bộ sinh, mặc định 20]    (HAT=<hạt giống> để đổi bộ)
# Thoát khác 0 khi: đáp số đã ghi không khớp bảng tính, hoặc VAB lệch ở chỗ không có trong lech-da-biet.csv.
set -euo pipefail
cd "$(dirname "$0")/../.."
so_bo="${1:-20}"
hat="${HAT:-20261230}"
ra="$(mktemp -d)"
trap 'rm -rf "$ra"' EXIT

python3 -B tests/golden/tools/bo_mau.py --kiem
python3 -B tests/golden/tools/sinh.py --so-bo "$so_bo" --hat "$hat" --ra "$ra"

nhat_ky="$ra/chay.log"
if ! VAB_GOLDEN_DIR="$ra" cargo test --locked -p vab-testkit --test it -- golden_a:: --nocapture 2>&1 | tee "$nhat_ky"; then
  mkdir -p target/golden-lech
  sed -n 's/^LỆCH ở bộ //p' "$nhat_ky" | while read -r ten; do
    if [ -f "$ra/$ten.json" ]; then cp "$ra/$ten.json" target/golden-lech/; fi
  done
  echo "Bộ sổ lệch đã chép vào target/golden-lech/. Muốn giữ làm ca kiểm thử thì chép vào tests/golden/luu/." >&2
  exit 1
fi
