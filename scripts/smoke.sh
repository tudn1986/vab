#!/usr/bin/env bash
set -euo pipefail
BASE="${1:?Dùng: scripts/smoke.sh <địa-chỉ-gốc> [--shutdown] [--insecure]}"; shift || true
SHUTDOWN=0; CURL=(curl -sS --max-time 30)
for a in "$@"; do
  case "$a" in
    --shutdown) SHUTDOWN=1 ;;
    --insecure) CURL+=(-k) ;;
    *) echo "Tham số lạ: $a" >&2; exit 2 ;;
  esac
done
fail() { echo "SMOKE HỎNG: $*" >&2; exit 1; }
get() { "${CURL[@]}" -H "Authorization: Bearer ${TOKEN:-}" "$BASE$1"; }
post() { "${CURL[@]}" -X POST -H "content-type: application/json" -H "Authorization: Bearer ${TOKEN:-}" -d "${2:-{\}}" "$BASE$1"; }

for i in $(seq 1 60); do
  if "${CURL[@]}" "$BASE/api/v1/health" 2>/dev/null | grep -q '"status":"ok"'; then break; fi
  [ "$i" = 60 ] && fail "máy chủ không trả health trong 30 giây ($BASE)"
  sleep 0.5
done
VERSION=$("${CURL[@]}" "$BASE/api/v1/health" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p')
JS=$("${CURL[@]}" "$BASE/" | grep -o '/assets/index-[A-Za-z0-9_-]*\.js' | head -1) || true
[ -n "$JS" ] || fail "giao diện VAB Web ở / không mở được"
[ "$("${CURL[@]}" -o /dev/null -w '%{http_code}' "$BASE$JS")" = 200 ] || fail "thiếu tệp $JS của VAB Web"

CODE="smoke$(date +%H%M%S)"
post /api/v1/setup/data-files "{\"code\":\"$CODE\",\"company_name\":\"Cong ty Smoke\",\"tax_code\":\"0101234567\",\"books_start_date\":\"2026-01-01\",\"admin_username\":\"admin\",\"admin_password\":\"matkhau-123\"}" | grep -q "\"code\":\"$CODE\"" || fail "không tạo được tệp dữ liệu"
TOKEN=$(post /api/v1/auth/login "{\"data\":\"$CODE\",\"username\":\"admin\",\"password\":\"matkhau-123\"}" | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')
[ -n "$TOKEN" ] || fail "đăng nhập không trả token"
V=$(post /api/v1/vouchers/save-and-post '{"voucher_type":"PT","voucher_date":"2026-03-02","posting_date":"2026-03-02","memo":"thu tien","lines":[{"debit_code":"111","credit_code":"511","amount":1500000}]}')
echo "$V" | grep -q '"status":"posted"' || fail "phiếu thu không ghi sổ được: $V"
NO=$(echo "$V" | sed -n 's/.*"voucher_no":"\([^"]*\)".*/\1/p' | head -1)
get "/api/v1/reports/trial-balance?from=2026-03-01&to=2026-03-31" | grep -q '"balanced":true' || fail "cân đối phát sinh không cân"
get /api/v1/system/verify | grep -q '"ok":true' || fail "kiểm tra toàn vẹn báo lỗi"
if [ "$SHUTDOWN" = 1 ]; then post /api/v1/system/shutdown >/dev/null || true; fi
echo "SMOKE OK: VAB ${VERSION:-?} tại $BASE, dữ liệu $CODE, phiếu $NO, cân đối phát sinh cân, toàn vẹn sổ tốt"
