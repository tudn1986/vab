-- Lô 101i: TG03 khế ước đi vay. Mỗi khế ước gắn một cặp (tài khoản vay 341x, bên cho vay). Lịch trả gốc tùy chọn; không có
-- lịch thì toàn bộ gốc trả vào ngày đáo hạn. B01 tách phần gốc trả sau 12 tháng kể từ ngày lập báo cáo sang chỉ tiêu dài hạn.
CREATE TABLE loan_contract (
  id            INTEGER PRIMARY KEY,
  code          TEXT NOT NULL UNIQUE COLLATE NOCASE,
  name          TEXT NOT NULL,
  lender_code   TEXT NOT NULL,
  account       TEXT NOT NULL,
  amount        INTEGER NOT NULL CHECK (amount > 0),
  rate          TEXT NOT NULL DEFAULT '',
  start_date    TEXT NOT NULL,
  maturity_date TEXT NOT NULL,
  purpose       TEXT NOT NULL DEFAULT '',
  status        TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'closed')),
  note          TEXT NOT NULL DEFAULT '',
  created_by    TEXT NOT NULL,
  created_at    TEXT NOT NULL
) STRICT;
CREATE INDEX loan_contract_pair ON loan_contract(account, lender_code);

CREATE TABLE loan_installment (
  contract_id INTEGER NOT NULL REFERENCES loan_contract(id),
  due_date    TEXT NOT NULL,
  principal   INTEGER NOT NULL CHECK (principal > 0),
  PRIMARY KEY (contract_id, due_date)
) STRICT;

UPDATE meta SET value = '49' WHERE key = 'schema_version';
