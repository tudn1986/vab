#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."
DOCKER=0; NATIVE=0; FULL=0; KEEP_IMAGE=0; CHECK=0
for a in "$@"; do case "$a" in --docker) DOCKER=1;; --native) NATIVE=1;; --full) FULL=1;; --keep-image) KEEP_IMAGE=1;; --check) CHECK=1;; *) echo "Tham số lạ: $a"; exit 2;; esac; done
OUT="BUILD-STATUS.md"
source_hash() {
  { if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then git ls-files -z -co --exclude-standard | xargs -0 -r ls -1d 2>/dev/null
    else find . -type d \( -name target -o -name dist -o -name node_modules -o -name .git -o -name build-logs -o -name __pycache__ \) -prune -o -type f ! -name '*.log' -print | sed 's|^\./||'; fi
  } | grep -vE '^(BUILD-STATUS[^/]*\.md$|build-logs/)' | LC_ALL=C sort | tr '\n' '\0' | xargs -0 sha256sum | sha256sum | cut -c1-64
}
SOURCE="$(source_hash)"
if [ "$CHECK" = 1 ]; then
  [ -f "$OUT" ] || { echo "HỎNG: chưa có $OUT; chạy scripts/build-verify.sh --docker --native"; exit 1; }
  grep -qF -- "- Mã băm mã nguồn: $SOURCE" "$OUT" || { echo "HỎNG: $OUT không phải của mã nguồn này ($SOURCE); chạy lại scripts/build-verify.sh --docker --native"; exit 1; }
  grep -qF -- "- Kết luận: ĐẠT TOÀN BỘ" "$OUT" || { echo "HỎNG: $OUT còn bước HỎNG; không phát hành bản này"; exit 1; }
  echo "ĐẠT: $OUT đúng mã nguồn này, mọi bước đạt"; exit 0
fi
[ $((DOCKER + NATIVE)) -gt 0 ] || { sed -n 2,8p "$0"; exit 2; }
HOST="$(hostname -s 2>/dev/null || echo host)"; DAY="$(date +%Y%m%d)"
VERSION="$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p}' Cargo.toml | head -1)"
COMMIT="$(git rev-parse --short HEAD 2>/dev/null || echo 'không có git (giải nén từ gói)')"
RESULTS=(); FAILED=0; PRODUCTS=()
note() { RESULTS+=("| $1 | $2 | $3 |"); [ "$2" = "ĐẠT" ] || FAILED=1; }
run() { # run <tên bước> <lệnh...>  — ghi log vào build-logs/
  local name="$1"; shift; mkdir -p build-logs; local log="build-logs/$(echo "$name" | tr ' /' '__').log"
  echo ">>> $name"; if "$@" >"$log" 2>&1; then note "$name" "ĐẠT" "$log"; return 0; else note "$name" "HỎNG" "$log (đuôi: $(tail -3 "$log" | tr '\n' ' ' | cut -c1-240))"; return 1; fi
}
free_port() { python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])' 2>/dev/null || echo $((20000 + RANDOM % 20000)); }

if [ "$DOCKER" = 1 ]; then
  IMG="vab-server:verify-$DAY"
  if ! command -v docker >/dev/null; then note "docker có sẵn" "HỎNG" "không thấy lệnh docker"
  elif run "docker build" docker build -t "$IMG" .; then
    PORT="$(free_port)"; NAME="vab-verify-$$"; VOL="vab-verify-$$"
    docker volume create "$VOL" >/dev/null
    PRODUCTS+=("ảnh Docker $(docker image inspect -f '{{.Id}}' "$IMG")")
    if run "docker run" docker run -d --name "$NAME" -p "127.0.0.1:$PORT:8080" -v "$VOL:/vab" "$IMG" --allow-host "127.0.0.1:$PORT" --setup-from-lan; then
      run "smoke qua HTTP (container)" bash scripts/smoke.sh "http://127.0.0.1:$PORT"
      docker stop -t 60 "$NAME" >/dev/null 2>&1
      st="$(docker inspect -f '{{.State.Status}}' "$NAME" 2>/dev/null)"; ec="$(docker inspect -f '{{.State.ExitCode}}' "$NAME" 2>/dev/null)"
      [ "$st" = "exited" ] && [ "$ec" = "0" ] && note "container thoát sạch sau docker stop" "ĐẠT" "exit $ec" || note "container thoát sạch sau docker stop" "HỎNG" "trạng thái $st, mã $ec"
      run "có bản sao lưu khi thoát" sh -c "docker run --rm --entrypoint ls -v $VOL:/vab $IMG /vab/backups | grep -q '\.vab$'"
      docker start "$NAME" >/dev/null 2>&1; sleep 5
      run "khởi động lại cùng volume, health ok" sh -c "curl -fsS http://127.0.0.1:$PORT/api/v1/health | grep -q '\"status\":\"ok\"'"
      run "HEALTHCHECK của ảnh báo healthy" sh -c "for i in \$(seq 1 20); do [ \"\$(docker inspect -f '{{.State.Health.Status}}' $NAME)\" = healthy ] && exit 0; sleep 3; done; exit 1"
      run "vab-cli verify trong container" sh -c "docker exec $NAME sh -c 'for f in /vab/data/*.vab; do vab-cli verify --data \$f || exit 1; done'"
      docker rm -f "$NAME" >/dev/null 2>&1
    fi
    docker volume rm "$VOL" >/dev/null 2>&1
    [ "$KEEP_IMAGE" = 1 ] || docker rmi "$IMG" >/dev/null 2>&1
    if [ -f docker-compose.yml ]; then run "docker compose config hợp lệ" docker compose config -q; run "docker compose (TLS) config hợp lệ" env VAB_DOMAIN=vab.test docker compose -f docker-compose.yml -f deploy/docker/docker-compose.tls.yml config -q; fi
  fi
fi

if [ "$NATIVE" = 1 ]; then
  command -v cargo >/dev/null || { [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"; }
  if ! command -v cargo >/dev/null; then note "cargo có sẵn" "HỎNG" "cài rustup trước (https://rustup.rs); toolchain ghim tự tải theo rust-toolchain.toml"
  else
    run "cargo build --release" cargo build --release --locked -p vab-server -p vab-cli
    BIN="target/release/vab"
    if [ -x "$BIN" ]; then
      PRODUCTS+=("vab $(sha256sum "$BIN" | cut -c1-64)" "vab-cli $(sha256sum target/release/vab-cli | cut -c1-64)")
      ROOT="$(mktemp -d)"; PORT="$(free_port)"
      "$BIN" --root "$ROOT" --port "$PORT" --no-browser >"build-logs/vab-native.log" 2>&1 &
      PID=$!
      run "smoke tệp chạy thật" bash scripts/smoke.sh "http://127.0.0.1:$PORT" --shutdown
      for _ in $(seq 1 30); do kill -0 "$PID" 2>/dev/null || break; sleep 0.5; done
      kill -0 "$PID" 2>/dev/null && { kill "$PID"; note "tiến trình thoát sau shutdown" "HỎNG" "phải kill"; } || note "tiến trình thoát sau shutdown" "ĐẠT" ""
      ls "$ROOT"/backups/*.vab >/dev/null 2>&1 && note "có bản sao lưu khi thoát" "ĐẠT" "" || note "có bản sao lưu khi thoát" "HỎNG" "$ROOT/backups trống"
      rm -rf "$ROOT"
    fi
    if [ "$FULL" = 1 ]; then
      run "cargo fmt --check" cargo fmt --all -- --check
      run "cargo clippy" cargo clippy --locked --workspace --all-targets -- -D warnings
      run "cargo test" cargo test --locked --workspace --no-fail-fast
      TESTS="$(awk '/^test result:/{p+=$4; f+=$6; i+=$8} END{printf "%d đạt, %d lỗi, %d bỏ qua", p, f, i}' build-logs/cargo_test.log)"
    fi
  fi
fi

{
  echo "# BUILD-STATUS (scripts/build-verify.sh sinh từ lần dựng, không sửa tay)"
  echo
  echo "- Phiên bản VAB: $VERSION; commit: $COMMIT"
  echo "- Mã băm mã nguồn: $SOURCE"
  for p in "${PRODUCTS[@]}"; do echo "- Sản phẩm: $p"; done
  [ -z "${TESTS:-}" ] || echo "- Kiểm thử lõi: $TESTS"
  echo "- Dựng lúc: $(date '+%Y-%m-%d %H:%M %z'), máy $HOST"
  echo "- Máy: $(uname -srm); $(. /etc/os-release 2>/dev/null && echo "$PRETTY_NAME")"
  echo "- Docker: $(docker --version 2>/dev/null || echo 'không có'); Rust: $(rustc --version 2>/dev/null || echo 'không có')"
  echo "- Kết luận: $([ "$FAILED" = 0 ] && echo 'ĐẠT TOÀN BỘ' || echo 'CÓ BƯỚC HỎNG — gửi kèm thư mục build-logs/')"
  echo
  echo "| Bước | Kết quả | Chi tiết |"; echo "| --- | --- | --- |"
  printf '%s\n' "${RESULTS[@]}"
} >"$OUT"
echo; cat "$OUT"; echo; echo "Đã ghi $OUT (gửi lại tệp này; nếu có bước HỎNG gửi thêm thư mục build-logs/)"
exit "$FAILED"
