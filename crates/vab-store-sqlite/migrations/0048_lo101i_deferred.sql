-- Lô 101i: BH11 bảng phân bổ doanh thu chưa thực hiện (3387), SD05 số dư đầu kỳ 3387 chi tiết theo khoản.
-- Số tiền chia đều cho số tháng từ tháng bắt đầu, tháng cuối nhận phần lẻ; tháng trước ngày bắt đầu sổ coi như đã phân bổ.
CREATE TABLE deferred_revenue (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  code             TEXT NOT NULL UNIQUE COLLATE NOCASE,
  name             TEXT NOT NULL,
  object_code      TEXT NOT NULL DEFAULT '',
  deferred_account TEXT NOT NULL,
  revenue_account  TEXT NOT NULL,
  amount           INTEGER NOT NULL CHECK (amount > 0),
  months           INTEGER NOT NULL CHECK (months BETWEEN 1 AND 600),
  start_month      TEXT NOT NULL,
  status           TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','stopped')),
  stopped_month    TEXT NOT NULL DEFAULT '',
  note             TEXT NOT NULL DEFAULT '',
  created_by       TEXT NOT NULL,
  created_at       TEXT NOT NULL
);

-- Một tháng của bảng đã ghi sổ: `month` là tháng của bảng, `run_month` là tháng ghi sổ (ghi bù tháng trước còn thiếu).
CREATE TABLE deferred_revenue_run (
  item_id    INTEGER NOT NULL REFERENCES deferred_revenue(id),
  month      TEXT NOT NULL,
  run_month  TEXT NOT NULL,
  amount     INTEGER NOT NULL,
  voucher_id BLOB NOT NULL,
  PRIMARY KEY (item_id, month)
);
CREATE INDEX deferred_revenue_run_month ON deferred_revenue_run(run_month);

UPDATE meta SET value = '48' WHERE key = 'schema_version';
