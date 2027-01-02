-- 0061: hoàn thiện phân hệ Tổng hợp (24/12/2026): quyết toán tạm ứng, phân bổ chi phí quản trị, số liệu so sánh, điều chỉnh hồi tố,
-- hóa đơn trên chứng từ định kỳ. Chỉ thêm bảng và một cột; dữ liệu cũ giữ nguyên.

-- Quyết toán tạm ứng: chứng từ Nợ chi phí, thuế / Có 141 (voucher_id) và chứng từ xử lý chênh lệch (diff_voucher_id: thu lại phần
-- thừa hoặc chi thêm phần thiếu). `applied` là số tạm ứng đem quyết toán lần này, `spent` là số chi được duyệt.
CREATE TABLE advance_settlement (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  voucher_id      BLOB NOT NULL UNIQUE,
  employee_id     BLOB NOT NULL,
  advance_account TEXT NOT NULL,
  settle_date     TEXT NOT NULL,
  applied         INTEGER NOT NULL CHECK (applied >= 0),
  spent           INTEGER NOT NULL CHECK (spent > 0),
  input           TEXT NOT NULL,
  diff_voucher_id BLOB,
  diff_method     TEXT CHECK (diff_method IN ('cash','bank','salary')),
  created_by      TEXT NOT NULL,
  created_at      TEXT NOT NULL,
  CHECK ((diff_voucher_id IS NULL) = (diff_method IS NULL))
) STRICT;
CREATE INDEX advance_settlement_employee ON advance_settlement(employee_id);

-- Từng lần tạm ứng được quyết toán: `source_ref` là mã chứng từ tạm ứng, hoặc 'opening' (số dư đầu kỳ của nhân viên).
CREATE TABLE advance_settlement_item (
  settlement_id INTEGER NOT NULL REFERENCES advance_settlement(id) ON DELETE CASCADE,
  source_ref    TEXT NOT NULL,
  amount        INTEGER NOT NULL CHECK (amount > 0),
  PRIMARY KEY (settlement_id, source_ref)
) STRICT;
CREATE INDEX advance_settlement_item_source ON advance_settlement_item(source_ref);

-- Bảng phân bổ chi phí chung cho đơn vị, công trình hoặc hợp đồng: chỉ cho báo cáo quản trị, không sinh bút toán.
CREATE TABLE cost_alloc (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  code       TEXT NOT NULL UNIQUE,
  name       TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('department','project','contract')),
  from_date  TEXT NOT NULL,
  to_date    TEXT NOT NULL,
  basis      TEXT NOT NULL CHECK (basis IN ('manual','revenue','direct_cost')),
  note       TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  CHECK (from_date <= to_date)
) STRICT;

CREATE TABLE cost_alloc_cost (
  alloc_id INTEGER NOT NULL REFERENCES cost_alloc(id) ON DELETE CASCADE,
  account  TEXT NOT NULL,
  source   INTEGER NOT NULL,
  percent  INTEGER NOT NULL CHECK (percent BETWEEN 1 AND 10000),
  amount   INTEGER NOT NULL CHECK (amount > 0),
  PRIMARY KEY (alloc_id, account)
) STRICT;

CREATE TABLE cost_alloc_line (
  alloc_id INTEGER NOT NULL REFERENCES cost_alloc(id) ON DELETE CASCADE,
  account  TEXT NOT NULL,
  dim_id   BLOB NOT NULL REFERENCES dimension_value(id),
  ratio    INTEGER NOT NULL CHECK (ratio BETWEEN 1 AND 10000),
  amount   INTEGER NOT NULL CHECK (amount >= 0),
  PRIMARY KEY (alloc_id, account, dim_id)
) STRICT;

-- Số liệu so sánh của kỳ trước ngày bắt đầu sổ, nhập theo báo cáo đã lập ở phần mềm cũ. statement: B02, B03, B03G (theo mã chỉ
-- tiêu) hoặc TK (phát sinh trong kỳ của TK loại 5 đến 8, dùng cho thuyết minh).
CREATE TABLE comparative_set (
  statement  TEXT NOT NULL CHECK (statement IN ('B02','B03','B03G','TK')),
  from_date  TEXT NOT NULL,
  to_date    TEXT NOT NULL,
  note       TEXT NOT NULL DEFAULT '',
  updated_by TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (statement, from_date, to_date),
  CHECK (from_date <= to_date)
) STRICT;

CREATE TABLE comparative_figure (
  statement TEXT NOT NULL,
  from_date TEXT NOT NULL,
  to_date   TEXT NOT NULL,
  code      TEXT NOT NULL,
  amount    INTEGER NOT NULL,
  PRIMARY KEY (statement, from_date, to_date, code),
  FOREIGN KEY (statement, from_date, to_date) REFERENCES comparative_set(statement, from_date, to_date) ON DELETE CASCADE
) STRICT;

-- Điều chỉnh hồi tố sai sót trọng yếu của năm trước: `lines` giữ bút toán đúng của năm sai sót (để trình bày lại số so sánh);
-- chứng từ ghi sổ năm nay đưa phần doanh thu, chi phí vào 4211. voucher_id trống khi sai sót chỉ là phân loại trong kết quả.
CREATE TABLE retro_adjustment (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  code         TEXT NOT NULL UNIQUE,
  voucher_id   BLOB UNIQUE,
  posting_date TEXT NOT NULL,
  error_date   TEXT NOT NULL,
  description  TEXT NOT NULL,
  lines        TEXT NOT NULL,
  created_by   TEXT NOT NULL,
  created_at   TEXT NOT NULL,
  CHECK (error_date < posting_date)
) STRICT;

-- Chứng từ định kỳ có hóa đơn: 1 = chứng từ của tháng đã lập nhưng hóa đơn chưa về, còn phải bổ sung.
ALTER TABLE recurring_run ADD COLUMN invoice_missing INTEGER NOT NULL DEFAULT 0;

UPDATE meta SET value = '61' WHERE key = 'schema_version';
