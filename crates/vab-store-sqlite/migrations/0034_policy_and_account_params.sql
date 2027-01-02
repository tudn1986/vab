-- Lô 78: chính sách kế toán có cấu hình (chặn hoặc cho ghi kèm cảnh báo) và chiều phân tích bắt buộc theo tài khoản.
CREATE TABLE accounting_policy (
  key        TEXT PRIMARY KEY,
  mode       TEXT NOT NULL CHECK (mode IN ('block','allow')),
  value      TEXT NOT NULL DEFAULT '',
  updated_by TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL DEFAULT ''
) STRICT, WITHOUT ROWID;

INSERT INTO accounting_policy (key, mode, value) VALUES
  ('opening_unbalanced',     'block', '3388'),
  ('opening_object_missing', 'block', ''),
  ('opening_abnormal_side',  'allow', ''),
  ('dimension_required',     'block', '');

-- Danh sách loại chiều (department, expense_item, project, contract) bắt buộc trên dòng chứng từ có tài khoản này, cách nhau dấu phẩy.
ALTER TABLE account ADD COLUMN dim_required TEXT NOT NULL DEFAULT '';

UPDATE meta SET value = '34' WHERE key = 'schema_version';
