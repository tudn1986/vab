-- 0060: thẻ tài sản khấu hao "theo ngày bắt đầu sử dụng" (by_day). Lô 101h (0042) đã có cách tính và ô chọn trên màn
-- hình, nhưng CHECK của cột start_rule từ 0004 chỉ nhận hai cách theo tháng nên thẻ không cất được. SQLite không sửa
-- CHECK tại chỗ nên dựng lại bảng asset (như 0008, 0053): giữ nguyên id, dữ liệu và bộ đếm id; defer_foreign_keys vì
-- asset_run, asset_transfer, asset_upgrade, asset_disposal_doc tham chiếu bảng này (kiểm tra lại khi COMMIT).
PRAGMA defer_foreign_keys = ON;

CREATE TABLE asset_new (
  id                  INTEGER PRIMARY KEY AUTOINCREMENT,
  code                TEXT NOT NULL UNIQUE,
  name                TEXT NOT NULL,
  kind                TEXT NOT NULL CHECK (kind IN ('fixed','prepaid')),
  cost_account        TEXT NOT NULL,
  credit_account      TEXT NOT NULL,
  expense_account     TEXT NOT NULL,
  cost                INTEGER NOT NULL CHECK (cost > 0),
  salvage             INTEGER NOT NULL DEFAULT 0 CHECK (salvage >= 0),
  life_months         INTEGER NOT NULL CHECK (life_months > 0),
  in_service          TEXT NOT NULL,
  start_rule          TEXT NOT NULL DEFAULT 'next_month' CHECK (start_rule IN ('next_month','same_month','by_day')),
  depreciated_before  INTEGER NOT NULL DEFAULT 0 CHECK (depreciated_before >= 0),
  first_month         TEXT NOT NULL,
  months              INTEGER NOT NULL CHECK (months >= 0),
  base                INTEGER NOT NULL CHECK (base >= 0),
  note                TEXT NOT NULL DEFAULT '',
  disposed_on         TEXT,
  disposal_voucher_id BLOB REFERENCES voucher(id),
  created_by          TEXT NOT NULL,
  created_at          TEXT NOT NULL,
  method              TEXT NOT NULL DEFAULT 'straight' CHECK (method IN ('straight','declining','units')),
  total_units         INTEGER NOT NULL DEFAULT 0 CHECK (total_units >= 0),
  method_life         INTEGER NOT NULL DEFAULT 0 CHECK (method_life >= 0),
  lead                INTEGER NOT NULL DEFAULT 0
) STRICT;
-- Thứ tự bắt buộc như 0008: sao lưu ra bảng tạm, bỏ bảng cũ, đổi tên bảng mới rồi mới chèn lại.
CREATE TABLE asset_bak AS SELECT id, code, name, kind, cost_account, credit_account, expense_account, cost, salvage,
  life_months, in_service, start_rule, depreciated_before, first_month, months, base, note, disposed_on,
  disposal_voucher_id, created_by, created_at, method, total_units, method_life, lead FROM asset;
CREATE TABLE asset_seq_bak AS SELECT seq FROM sqlite_sequence WHERE name = 'asset';
DROP TABLE asset;
ALTER TABLE asset_new RENAME TO asset;
INSERT INTO asset (id, code, name, kind, cost_account, credit_account, expense_account, cost, salvage,
  life_months, in_service, start_rule, depreciated_before, first_month, months, base, note, disposed_on,
  disposal_voucher_id, created_by, created_at, method, total_units, method_life, lead)
  SELECT id, code, name, kind, cost_account, credit_account, expense_account, cost, salvage,
  life_months, in_service, start_rule, depreciated_before, first_month, months, base, note, disposed_on,
  disposal_voucher_id, created_by, created_at, method, total_units, method_life, lead FROM asset_bak ORDER BY id;
-- Bộ đếm id như cũ: số của thẻ đã xóa không được cấp lại cho thẻ khác.
DELETE FROM sqlite_sequence WHERE name = 'asset';
INSERT INTO sqlite_sequence (name, seq) SELECT 'asset', seq FROM asset_seq_bak;
DROP TABLE asset_bak;
DROP TABLE asset_seq_bak;

UPDATE meta SET value = '60' WHERE key = 'schema_version';
