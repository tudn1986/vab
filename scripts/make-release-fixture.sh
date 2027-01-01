#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
REL="${1:?bản phát hành, vd 0.3.0-alpha.3}"; SCHEMA="${2:?số cấu trúc dữ liệu, vd 37}"
BIN="${3:-target/debug/vab}"; OUT="${4:-crates/vab-testkit/tests/fixtures/releases}"
ROOT="$(mktemp -d)"; PORT=$((19000 + RANDOM % 1000))
"$BIN" --root "$ROOT" --port "$PORT" --no-browser >"$ROOT/vab.log" 2>&1 & PID=$!
trap 'kill "$PID" 2>/dev/null || true; rm -rf "$ROOT"' EXIT
B="http://127.0.0.1:$PORT"
for _ in $(seq 1 60); do curl -fsS "$B/api/v1/health" >/dev/null 2>&1 && break; sleep 0.5; done
post() { curl -fsS -X POST -H "content-type: application/json" -H "Authorization: Bearer ${T:-}" -d "$2" "$B$1"; }
post /api/v1/setup/data-files "{\"code\":\"fixture\",\"company_name\":\"Fixture Co (synthetic, release $REL)\",\"tax_code\":\"0101234567\",\"books_start_date\":\"2026-01-01\",\"admin_username\":\"admin\",\"admin_password\":\"matkhau-123\"}" >/dev/null
T=$(post /api/v1/auth/login '{"data":"fixture","username":"admin","password":"matkhau-123"}' | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')
post /api/v1/vouchers/save-and-post '{"voucher_type":"PT","voucher_date":"2026-03-02","posting_date":"2026-03-02","memo":"thu tien 1","lines":[{"debit_code":"111","credit_code":"511","amount":1500000}]}' | grep -q '"status":"posted"'
post /api/v1/vouchers/save-and-post '{"voucher_type":"PT","voucher_date":"2026-03-09","posting_date":"2026-03-09","memo":"thu tien 2","lines":[{"debit_code":"111","credit_code":"511","amount":800000}]}' | grep -q '"status":"posted"'
post /api/v1/vouchers/save-and-post '{"voucher_type":"PC","voucher_date":"2026-03-12","posting_date":"2026-03-12","memo":"chi tien","lines":[{"debit_code":"6421","credit_code":"111","amount":400000}]}' | grep -q '"status":"posted"'
curl -fsS -H "Authorization: Bearer $T" "$B/api/v1/system/verify" | grep -q '"ok":true'
post /api/v1/system/shutdown '{}' >/dev/null || true
for _ in $(seq 1 40); do kill -0 "$PID" 2>/dev/null || break; sleep 0.5; done
BK="$(ls -t "$ROOT"/backups/fixture-*.vab | head -1)"
mkdir -p "$OUT"; cp "$BK" "$OUT/$REL.vab"
VER_LINE="VAB $("$BIN" --version 2>/dev/null | head -1 || true)"
cat > "$OUT/$REL.expect.json" <<J
{
    "release": "$REL",
    "packaged_as": "VAB $REL (built on Linux from the handoff commit, debug)",
    "schema_version": $SCHEMA,
    "entries": 3,
    "total_debit": 2700000,
    "note": "Synthetic data made by the packaged build of this release in a temporary folder; no real data."
}
J
echo "fixture: $OUT/$REL.vab ($(du -k "$OUT/$REL.vab" | cut -f1) KB), schema $SCHEMA"
