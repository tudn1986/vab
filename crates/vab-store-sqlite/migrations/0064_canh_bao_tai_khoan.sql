-- 0064: tài khoản chỉ cảnh báo tại ô, không chặn ghi, mức do kế toán trưởng đặt (25/12/2026). Dữ liệu cũ giữ nguyên.
-- Thêm mức "ask" (hỏi lại trước khi ghi) và hai cách kiểm: ô tài khoản bỏ trống, tài khoản ngoài nhóm thường dùng của ô.
-- Mức "warn" từ nay chỉ báo tại ô tài khoản; ai muốn được hỏi lại như trước thì đổi quy tắc sang "ask".
CREATE TABLE account_pair_rule_new (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  kind       TEXT NOT NULL CHECK (kind IN ('pair','stock_nature','material_cogs','service_revenue','asset_vat','account_missing','account_class')),
  doc_type   TEXT NOT NULL DEFAULT '',
  debit      TEXT NOT NULL DEFAULT '',
  credit     TEXT NOT NULL DEFAULT '',
  mode       TEXT NOT NULL CHECK (mode IN ('allow','warn','ask','block')),
  message    TEXT NOT NULL,
  builtin    INTEGER NOT NULL DEFAULT 0 CHECK (builtin IN (0,1)),
  updated_by TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO account_pair_rule_new SELECT id, kind, doc_type, debit, credit, mode, message, builtin, updated_by, updated_at FROM account_pair_rule;
DROP TABLE account_pair_rule;
ALTER TABLE account_pair_rule_new RENAME TO account_pair_rule;
CREATE UNIQUE INDEX account_pair_rule_one ON account_pair_rule(kind, doc_type, debit, credit);

INSERT INTO account_pair_rule (kind, mode, message, builtin) VALUES
 ('account_missing', 'warn', 'Dòng đang nằm ở TK chờ xử lý. Nếu là dòng bỏ trống tài khoản thì sửa chứng từ và chọn tài khoản đúng.', 1),
 ('account_class',   'warn', 'Tài khoản ngoài nhóm thường dùng của ô.', 1);

UPDATE meta SET value = '64' WHERE key = 'schema_version';
