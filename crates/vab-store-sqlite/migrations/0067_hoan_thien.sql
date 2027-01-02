-- 0067: phần hoàn thiện sau VAB Modern (27/12/2026). Chỉ thêm bảng; dữ liệu cũ, bút toán, số dư, tồn kho giữ nguyên.
-- * bank_stmt_balance (TI-07): số dư cuối ngày ghi trên sao kê, người dùng nhập khi đối chiếu ngân hàng. Chỉ để so với sổ,
--   không ghi sổ.
-- * einv_skip (TX-04): hóa đơn điện tử người dùng đánh dấu không lập chứng từ, kèm lý do. Chỉ giữ khóa của hóa đơn (hướng,
--   10 số đầu MST người bán, ký hiệu, số bỏ số 0 đứng đầu), không giữ nội dung hóa đơn. Tờ khai, bảng kê thuế lấy từ chứng
--   từ đã ghi sổ nên không đổi.
-- * user_pref (A-22, BC-12): cách xem lưới và kỳ làm việc của từng người dùng, theo người dùng thay vì theo máy.
CREATE TABLE bank_stmt_balance (
  account    TEXT    NOT NULL,
  currency   TEXT    NOT NULL DEFAULT '',
  as_of      TEXT    NOT NULL,
  balance    INTEGER NOT NULL,
  updated_by TEXT    NOT NULL,
  updated_at TEXT    NOT NULL,
  PRIMARY KEY (account, currency, as_of)
) STRICT;

CREATE TABLE einv_skip (
  direction  TEXT NOT NULL CHECK (direction IN ('purchase', 'sold')),
  seller     TEXT NOT NULL,
  series     TEXT NOT NULL,
  number     TEXT NOT NULL,
  reason     TEXT NOT NULL CHECK (length(reason) BETWEEN 1 AND 300),
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (direction, seller, series, number)
) STRICT;

CREATE TABLE user_pref (
  user_id    BLOB NOT NULL REFERENCES app_user(id) ON DELETE CASCADE,
  key        TEXT NOT NULL,
  value      TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (user_id, key)
) STRICT;

UPDATE meta SET value = '67' WHERE key = 'schema_version';
