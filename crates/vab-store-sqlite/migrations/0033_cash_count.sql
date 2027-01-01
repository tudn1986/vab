-- 0033: kiểm kê quỹ tiền mặt (Lô 77). Biên bản kiểm kê quỹ (mẫu 08a-TT): bảng kê mệnh giá, số dư theo sổ tại ngày kiểm kê, chênh lệch.
-- Chốt biên bản có chênh lệch thì sinh chứng từ PKT (thừa: Nợ quỹ / Có 3381; thiếu: Nợ 1381 / Có quỹ); hủy biên bản đã chốt đảo chứng từ.
-- Không dùng REFERENCES tới `account` / `voucher` (kiểm tra khi lưu) để tệp cũ dựng lại được như 0031, 0032.
CREATE TABLE cash_count (
  id           INTEGER PRIMARY KEY,
  year         INTEGER NOT NULL,
  seq          INTEGER NOT NULL CHECK (seq >= 1),
  count_date   TEXT NOT NULL,
  gl_account   TEXT NOT NULL CHECK (length(gl_account) BETWEEN 1 AND 20),
  status       TEXT NOT NULL CHECK (status IN ('draft','confirmed','cancelled')),
  other_amount INTEGER NOT NULL DEFAULT 0 CHECK (other_amount >= 0),
  counted      INTEGER NOT NULL CHECK (counted >= 0),
  book_balance INTEGER,
  difference   INTEGER,
  surplus_account  TEXT NOT NULL DEFAULT '3381',
  shortage_account TEXT NOT NULL DEFAULT '1381',
  counter      TEXT NOT NULL DEFAULT '',
  treasurer    TEXT NOT NULL DEFAULT '',
  accountant   TEXT NOT NULL DEFAULT '',
  explanation  TEXT NOT NULL DEFAULT '',
  resolution   TEXT NOT NULL DEFAULT '',
  voucher_id   BLOB,
  cancel_reason TEXT NOT NULL DEFAULT '',
  created_by   TEXT NOT NULL,
  created_at   TEXT NOT NULL,
  confirmed_by TEXT,
  confirmed_at TEXT,
  cancelled_by TEXT,
  cancelled_at TEXT
) STRICT;
CREATE UNIQUE INDEX cash_count_no ON cash_count(year, seq);
CREATE INDEX cash_count_date ON cash_count(count_date);

CREATE TABLE cash_count_denom (
  count_id INTEGER NOT NULL,
  denom    INTEGER NOT NULL CHECK (denom > 0),
  qty      INTEGER NOT NULL CHECK (qty > 0),
  PRIMARY KEY (count_id, denom)
) STRICT, WITHOUT ROWID;

UPDATE meta SET value = '33' WHERE key = 'schema_version';
