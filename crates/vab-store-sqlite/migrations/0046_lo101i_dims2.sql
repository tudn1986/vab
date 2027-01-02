-- Lô 101i: DM14 đối tượng tập hợp chi phí, DM15 loại công trình và dự toán, DM22 mã thống kê.
-- Hai loại chiều mới dùng chung bảng dimension_value: cost_object (đối tượng THCP) và statistic (mã thống kê). Mỗi giá trị chiều
-- có thêm cấp trên (cùng loại), phân loại (bảng dim_category: loại công trình, loại đối tượng THCP...) và ngày bắt đầu/kết thúc.
-- SQLite không đổi được CHECK của cột, nên dựng lại bảng; dữ liệu giữ nguyên.
CREATE TABLE dimension_value_new (
  id         BLOB PRIMARY KEY,
  kind       TEXT NOT NULL CHECK (kind IN ('department','expense_item','project','contract','cost_object','statistic')),
  code       TEXT NOT NULL CHECK (length(code) BETWEEN 1 AND 20),
  name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  note       TEXT NOT NULL DEFAULT '',
  active     INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  parent_id  BLOB,
  category   TEXT NOT NULL DEFAULT '',
  start_date TEXT NOT NULL DEFAULT '',
  end_date   TEXT NOT NULL DEFAULT '',
  UNIQUE (kind, code)
) STRICT;
INSERT INTO dimension_value_new (id, kind, code, name, note, active)
  SELECT id, kind, code, name, note, active FROM dimension_value;
DROP TABLE dimension_value;
ALTER TABLE dimension_value_new RENAME TO dimension_value;
CREATE TRIGGER dimension_value_no_delete BEFORE DELETE ON dimension_value
BEGIN SELECT RAISE(ABORT, 'dimension_value: không được xóa, chỉ ngừng dùng'); END;

ALTER TABLE voucher_line ADD COLUMN dim_cost_object BLOB;
ALTER TABLE voucher_line ADD COLUMN dim_statistic   BLOB;
ALTER TABLE ledger_line ADD COLUMN dim_cost_object BLOB;
ALTER TABLE ledger_line ADD COLUMN dim_statistic   BLOB;
CREATE INDEX ledger_line_dim_cost_object ON ledger_line(dim_cost_object) WHERE dim_cost_object IS NOT NULL;
CREATE INDEX ledger_line_dim_statistic   ON ledger_line(dim_statistic)   WHERE dim_statistic IS NOT NULL;

-- Phân loại giá trị chiều: loại công trình (project), loại đối tượng THCP (cost_object), nhóm mã thống kê (statistic)...
CREATE TABLE dim_category (
  kind TEXT NOT NULL CHECK (kind IN ('department','expense_item','project','contract','cost_object','statistic')),
  code TEXT NOT NULL CHECK (length(code) BETWEEN 1 AND 20),
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  PRIMARY KEY (kind, code)
) STRICT, WITHOUT ROWID;
INSERT INTO dim_category (kind, code, name) VALUES
  ('cost_object', 'PX',  'Phân xưởng'),
  ('cost_object', 'SP',  'Sản phẩm'),
  ('cost_object', 'NSP', 'Nhóm sản phẩm'),
  ('cost_object', 'QT',  'Quy trình sản xuất'),
  ('cost_object', 'CD',  'Công đoạn'),
  ('cost_object', 'DH',  'Đơn hàng'),
  ('cost_object', 'LSX', 'Lệnh sản xuất'),
  ('project', 'CT',   'Công trình'),
  ('project', 'HMCT', 'Hạng mục công trình'),
  ('project', 'VV',   'Vụ việc');

-- Dự toán theo khoản mục chi phí của một công trình, đối tượng THCP hoặc hợp đồng. item_code là mã khoản mục chi phí
-- (chiều expense_item, mã không đổi sau khi tạo); '' là phần dự toán không chia khoản mục.
CREATE TABLE dim_budget (
  dim_id    BLOB NOT NULL,
  item_code TEXT NOT NULL DEFAULT '',
  amount    INTEGER NOT NULL CHECK (amount >= 0),
  note      TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (dim_id, item_code)
) STRICT, WITHOUT ROWID;

-- Giá thành theo đối tượng (Lô 82) nhận thêm loại cost_object (lệnh sản xuất, đơn hàng, sản phẩm...).
CREATE TABLE jobcost_run_new (
  id            INTEGER PRIMARY KEY,
  dim_kind      TEXT NOT NULL CHECK (dim_kind IN ('project','contract','cost_object')),
  dim_id        BLOB NOT NULL,
  to_date       TEXT NOT NULL,
  acct_wip      TEXT NOT NULL,
  acct_finished TEXT NOT NULL,
  wip_balance   INTEGER NOT NULL,
  pool          INTEGER NOT NULL,
  wip_close     INTEGER NOT NULL CHECK (wip_close >= 0),
  finished      INTEGER NOT NULL CHECK (finished >= 0),
  qty           TEXT NOT NULL DEFAULT '',
  unit_cost     INTEGER,
  memo          TEXT NOT NULL DEFAULT '',
  voucher_id    BLOB,
  status        TEXT NOT NULL CHECK (status IN ('posted','cancelled')),
  cancel_reason TEXT NOT NULL DEFAULT '',
  created_by    TEXT NOT NULL,
  created_at    TEXT NOT NULL
) STRICT;
INSERT INTO jobcost_run_new (id, dim_kind, dim_id, to_date, acct_wip, acct_finished, wip_balance, pool, wip_close, finished, qty,
  unit_cost, memo, voucher_id, status, cancel_reason, created_by, created_at)
  SELECT id, dim_kind, dim_id, to_date, acct_wip, acct_finished, wip_balance, pool, wip_close, finished, qty,
  unit_cost, memo, voucher_id, status, cancel_reason, created_by, created_at FROM jobcost_run;
DROP TABLE jobcost_run;
ALTER TABLE jobcost_run_new RENAME TO jobcost_run;
CREATE INDEX jobcost_run_dim ON jobcost_run (dim_id, to_date);

UPDATE meta SET value = '46' WHERE key = 'schema_version';
