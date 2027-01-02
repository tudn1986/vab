-- 0031: chiều phân tích (Lô 75, ADR 0010). Bốn chiều cố định — phòng ban, khoản mục chi phí, công trình/vụ việc, hợp đồng — dùng chung
-- một danh mục `dimension_value` phân biệt bằng `kind`; dòng chứng từ và dòng sổ cái mang bốn khóa ngoại tùy chọn (không dùng EAV).
-- Dòng sổ chép khóa của dòng chứng từ khi ghi sổ; bút toán đảo chép nguyên dòng nên số theo chiều tự triệt tiêu.
CREATE TABLE dimension_value (
  id      BLOB PRIMARY KEY,
  kind    TEXT NOT NULL CHECK (kind IN ('department','expense_item','project','contract')),
  code    TEXT NOT NULL CHECK (length(code) BETWEEN 1 AND 20),
  name    TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  note    TEXT NOT NULL DEFAULT '',
  active  INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  UNIQUE (kind, code)
) STRICT;

ALTER TABLE voucher_line ADD COLUMN dim_department   BLOB;
ALTER TABLE voucher_line ADD COLUMN dim_expense_item BLOB;
ALTER TABLE voucher_line ADD COLUMN dim_project      BLOB;
ALTER TABLE voucher_line ADD COLUMN dim_contract     BLOB;

ALTER TABLE ledger_line ADD COLUMN dim_department   BLOB;
ALTER TABLE ledger_line ADD COLUMN dim_expense_item BLOB;
ALTER TABLE ledger_line ADD COLUMN dim_project      BLOB;
ALTER TABLE ledger_line ADD COLUMN dim_contract     BLOB;

-- Không dùng REFERENCES trên cột (SQLite không cho DROP COLUMN cột có khóa ngoại, test dựng lại tệp v1 cần gỡ được). Tính toàn vẹn do
-- `check_dims` kiểm khi lưu chứng từ; giá trị chiều không bao giờ bị xóa (chỉ ngừng dùng) và trigger dưới đây chặn xóa.
CREATE TRIGGER dimension_value_no_delete BEFORE DELETE ON dimension_value
BEGIN SELECT RAISE(ABORT, 'dimension_value: không được xóa, chỉ ngừng dùng'); END;

-- Báo cáo theo chiều đọc các dòng có khóa này; chỉ lập chỉ mục cho dòng có gắn chiều.
CREATE INDEX ledger_line_dim_department   ON ledger_line(dim_department)   WHERE dim_department IS NOT NULL;
CREATE INDEX ledger_line_dim_expense_item ON ledger_line(dim_expense_item) WHERE dim_expense_item IS NOT NULL;
CREATE INDEX ledger_line_dim_project      ON ledger_line(dim_project)      WHERE dim_project IS NOT NULL;
CREATE INDEX ledger_line_dim_contract     ON ledger_line(dim_contract)     WHERE dim_contract IS NOT NULL;

UPDATE meta SET value = '31' WHERE key = 'schema_version';
