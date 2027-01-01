-- Khung cho đợt sửa lỗi (PGV-02). Chỉ thêm cấu trúc; phiếu nào dùng cột nào thì ghi ở đầu mỗi mục.
-- Thu quyền khóa/mở khóa sổ (GL-020) làm trong mã ngay sau tệp này, để ghi được nhật ký có chuỗi băm.

-- Chống ghi trùng (DATA-004): yêu cầu có Idempotency-Key đã ghi vào sổ, giữ 30 ngày.
CREATE TABLE request_log (
  user_id     TEXT NOT NULL,
  route       TEXT NOT NULL,
  key         TEXT NOT NULL,
  body_sha256 TEXT NOT NULL,
  response    TEXT,
  created_at  TEXT NOT NULL,
  PRIMARY KEY (user_id, route, key)
) STRICT;
CREATE INDEX request_log_age ON request_log(created_at);

-- Số phiên bản để hai người sửa cùng lúc không đè nhau (WEB-010).
ALTER TABLE advance_settlement ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE payroll_line       ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE role               ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE company_profile    ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE asset              ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE order_doc          ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE loan_contract      ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE deferred_revenue   ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE cost_alloc         ADD COLUMN version INTEGER NOT NULL DEFAULT 1;

-- Quyền theo chi nhánh (SEC-008, PGV-24). Người đang có giữ mọi chi nhánh.
CREATE TABLE user_branch_access (
  user_id   BLOB NOT NULL REFERENCES app_user(id) ON DELETE CASCADE,
  branch_id BLOB NOT NULL REFERENCES branch(id) ON DELETE CASCADE,
  PRIMARY KEY (user_id, branch_id)
) STRICT;
ALTER TABLE app_user ADD COLUMN all_branches INTEGER NOT NULL DEFAULT 1 CHECK (all_branches IN (0,1));

-- Cờ trên chứng từ: còn dòng ở tài khoản chờ xử lý (GL-019), thuế suất đã hết hiệu lực (PGV-17).
CREATE TABLE voucher_flag (
  voucher_id BLOB NOT NULL REFERENCES voucher(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL CHECK (kind IN ('pending_account','vat_rate_expired')),
  detail     TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (voucher_id, kind)
) STRICT;

-- Thuế TNCN theo năm của từng người lao động (PAY-001, PGV-09).
CREATE TABLE employee_pit_year (
  employee_id      INTEGER NOT NULL REFERENCES employee(id) ON DELETE CASCADE,
  year             INTEGER NOT NULL,
  months_elsewhere INTEGER NOT NULL DEFAULT 0 CHECK (months_elsewhere BETWEEN 0 AND 12),
  income_elsewhere INTEGER NOT NULL DEFAULT 0 CHECK (income_elsewhere >= 0),
  tax_elsewhere    INTEGER NOT NULL DEFAULT 0 CHECK (tax_elsewhere >= 0),
  confirmed_months INTEGER CHECK (confirmed_months BETWEEN 0 AND 12),
  confirmed_by     TEXT,
  confirmed_at     TEXT,
  PRIMARY KEY (employee_id, year)
) STRICT;
-- Từ tháng nào người này khai giảm trừ gia cảnh ở nơi khác ('YYYY-MM').
ALTER TABLE employee ADD COLUMN deduct_elsewhere_from TEXT;

-- Phiếu tạm ứng và hoàn ứng lương (PAY-006, PGV-09 ghi vào; dữ liệu cũ không suy ngược được).
CREATE TABLE salary_advance_doc (
  voucher_id  BLOB PRIMARY KEY REFERENCES voucher(id) ON DELETE CASCADE,
  employee_id INTEGER NOT NULL REFERENCES employee(id),
  kind        TEXT NOT NULL CHECK (kind IN ('advance','refund')),
  doc_date    TEXT NOT NULL,
  amount      INTEGER NOT NULL CHECK (amount > 0),
  account     TEXT NOT NULL,
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX salary_advance_doc_who ON salary_advance_doc(employee_id, doc_date);

-- Trả lại, giảm giá gắn với chứng từ gốc, ngoại tệ và thuế sửa tay (TRADE-012, TRADE-018).
ALTER TABLE trade_adjust_doc ADD COLUMN source_voucher_id BLOB REFERENCES voucher(id);
ALTER TABLE trade_adjust_doc ADD COLUMN source_line INTEGER;
ALTER TABLE trade_adjust_doc ADD COLUMN currency TEXT NOT NULL DEFAULT '';
ALTER TABLE trade_adjust_doc ADD COLUMN exchange_rate TEXT;
ALTER TABLE trade_adjust_doc ADD COLUMN original_amount INTEGER;
ALTER TABLE trade_adjust_doc ADD COLUMN vat_manual INTEGER;

-- Tài khoản kho của dòng nhập xuất trước khi đổi (TRADE-010).
ALTER TABLE stock_move ADD COLUMN inventory_account_was TEXT;

-- Đọc danh sách chứng từ theo loại và ngày (PERF-001).
CREATE INDEX voucher_type_date ON voucher(voucher_type, posting_date);

-- GL-011: dòng xuất ngoại tệ đã chọn nguồn mà bút toán đã hủy thì bỏ.
DELETE FROM fx_issue_pick
 WHERE entry_id IN (SELECT id FROM ledger_entry WHERE voided = 1)
    OR src_entry_id IN (SELECT id FROM ledger_entry WHERE voided = 1);

-- GL-019: dòng ở tài khoản chờ xử lý không được "cho qua" không hỏi.
UPDATE account_pair_rule SET mode = 'ask' WHERE kind = 'account_missing' AND mode = 'allow';

-- REP-001: số sửa tay của tờ khai giữ riêng theo kỳ, không mất khi lập lại.
CREATE TABLE tax_override (
  kind        TEXT NOT NULL,
  period_from TEXT NOT NULL,
  period_to   TEXT NOT NULL,
  sheet       TEXT NOT NULL DEFAULT '',
  row_key     TEXT NOT NULL DEFAULT '',
  code        TEXT NOT NULL,
  op          TEXT NOT NULL DEFAULT 'set' CHECK (op IN ('set','add','remove')),
  value       TEXT,
  note        TEXT NOT NULL DEFAULT '',
  user_id     TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  PRIMARY KEY (kind, period_from, period_to, sheet, row_key, code)
) STRICT;
INSERT OR IGNORE INTO tax_override (kind, period_from, period_to, code, value, user_id, updated_at)
SELECT t.kind, t.period_from, t.period_to, j.key, CAST(j.value AS TEXT), t.created_by, t.updated_at
  FROM tax_return t, json_each(t.manual) j
 WHERE t.status = 'draft';

UPDATE meta SET value = '68' WHERE key = 'schema_version';
