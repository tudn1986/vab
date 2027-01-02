-- 0063: cặp tài khoản Nợ/Có của chứng từ (25/12/2026). Dữ liệu cũ giữ nguyên.
-- Quy tắc cảnh báo cặp tài khoản, kế toán trưởng đặt mức cho phép (allow), cảnh báo (warn) hoặc chặn (block).
CREATE TABLE account_pair_rule (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  kind       TEXT NOT NULL CHECK (kind IN ('pair','stock_nature','material_cogs','service_revenue','asset_vat')),
  doc_type   TEXT NOT NULL DEFAULT '',
  debit      TEXT NOT NULL DEFAULT '',
  credit     TEXT NOT NULL DEFAULT '',
  mode       TEXT NOT NULL CHECK (mode IN ('allow','warn','block')),
  message    TEXT NOT NULL,
  builtin    INTEGER NOT NULL DEFAULT 0 CHECK (builtin IN (0,1)),
  updated_by TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE UNIQUE INDEX account_pair_rule_one ON account_pair_rule(kind, doc_type, debit, credit);

INSERT INTO account_pair_rule (kind, mode, message, builtin) VALUES
 ('stock_nature',    'warn', 'Tài khoản kho không hợp tính chất của mặt hàng. Kiểm tra lại tài khoản kho trên dòng hoặc trên thẻ mặt hàng.', 1),
 ('material_cogs',   'warn', 'Vật liệu, công cụ xuất kho đang ghi thẳng vào giá vốn. Xuất cho sản xuất, quản lý thì chọn 621, 627, 641 hoặc 642.', 1),
 ('service_revenue', 'warn', 'Dòng dịch vụ đang ghi doanh thu bán hàng hóa. Kiểm tra lại tài khoản doanh thu.', 1),
 ('asset_vat',       'warn', 'Mua sắm, xây dựng tài sản nhưng thuế đầu vào ghi 1331. Thuế của tài sản cố định ghi 1332.', 1);

-- Tài khoản thanh toán hoặc công nợ thực ghi của chứng từ mua, bán và trả lại, giảm giá; trống với chứng từ cũ.
ALTER TABLE trade_doc ADD COLUMN settle_account TEXT NOT NULL DEFAULT '';
ALTER TABLE trade_adjust_doc ADD COLUMN settle_account TEXT NOT NULL DEFAULT '';

-- Quyền mới: Sửa (4) dùng tài khoản khác mặc định trên chứng từ; Duyệt (32) đặt quy tắc cặp tài khoản.
-- Vai trò đang được lập chứng từ mua bán, kho, tài sản, lương giữ nguyên việc đang làm được.
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
SELECT id, 'account_override', 1 | 4 | 32 FROM role WHERE is_system = 1 AND code = 'KTT';
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
SELECT DISTINCT role_id, 'account_override', 1 | 4 FROM role_grant
WHERE function IN ('trade','sale','purchase','stock','assets','payroll') AND (actions & 2) <> 0;

UPDATE meta SET value = '63' WHERE key = 'schema_version';
