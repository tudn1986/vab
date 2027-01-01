-- 0010: thuế thu nhập doanh nghiệp (roadmap 0.7). Cấu hình, điều chỉnh do người dùng nhập, các lần tính thuế (tạm tính quý
-- lũy kế và quyết toán năm), lỗ chuyển sang năm sau và phần lỗ đã bù.
CREATE TABLE cit_setting (
  id            INTEGER PRIMARY KEY CHECK (id = 1),
  rate_bp       INTEGER NOT NULL DEFAULT 2000 CHECK (rate_bp BETWEEN 0 AND 10000),
  acct_expense  TEXT NOT NULL DEFAULT '82111',
  acct_payable  TEXT NOT NULL DEFAULT '3334'
) STRICT;
INSERT INTO cit_setting (id) VALUES (1);

CREATE TABLE cit_adjustment (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  adj_date   TEXT NOT NULL,
  direction  TEXT NOT NULL CHECK (direction IN ('add','sub')),
  amount     INTEGER NOT NULL CHECK (amount > 0),
  reason     TEXT NOT NULL,
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;

CREATE TABLE cit_run (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  year             INTEGER NOT NULL,
  period           TEXT NOT NULL CHECK (period IN ('Q1','Q2','Q3','Q4','Y')),
  from_date        TEXT NOT NULL,
  to_date          TEXT NOT NULL,
  accounting_profit INTEGER NOT NULL,
  add_total        INTEGER NOT NULL,
  sub_total        INTEGER NOT NULL,
  loss_used        INTEGER NOT NULL,
  taxable_income   INTEGER NOT NULL,
  rate_bp          INTEGER NOT NULL,
  tax_ytd          INTEGER NOT NULL,
  paid_before      INTEGER NOT NULL,
  due              INTEGER NOT NULL,
  voucher_id       BLOB REFERENCES voucher(id),
  status           TEXT NOT NULL CHECK (status IN ('posted','cancelled')),
  created_by       TEXT NOT NULL,
  created_at       TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX cit_run_live ON cit_run (year, period) WHERE status = 'posted';

-- Lỗ phát sinh của một năm đã quyết toán, chuyển sang các năm sau.
CREATE TABLE cit_loss (
  year   INTEGER PRIMARY KEY,
  amount INTEGER NOT NULL CHECK (amount > 0),
  run_id INTEGER NOT NULL REFERENCES cit_run(id)
) STRICT;

CREATE TABLE cit_loss_use (
  run_id    INTEGER NOT NULL REFERENCES cit_run(id),
  loss_year INTEGER NOT NULL REFERENCES cit_loss(year),
  amount    INTEGER NOT NULL CHECK (amount > 0),
  PRIMARY KEY (run_id, loss_year)
) STRICT, WITHOUT ROWID;

UPDATE meta SET value = '10' WHERE key = 'schema_version';
