-- 0041 (Lô 101f): danh mục phụ, thông tin mở rộng của đối tượng, mặt hàng, kho và doanh nghiệp, hóa đơn đầu kỳ.
-- Chỉ để tra cứu và in; không bảng nào ở đây tham gia ghi sổ. Không dùng REFERENCES tới đối tượng, mặt hàng, kho (kiểm tra
-- khi lưu) để tệp cũ dựng lại được như 0031, 0032.
CREATE TABLE catalog_list (
  list       TEXT NOT NULL CHECK (length(list) BETWEEN 1 AND 30),
  code       TEXT NOT NULL CHECK (length(code) BETWEEN 1 AND 30),
  name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  data       TEXT NOT NULL DEFAULT '{}',
  active     INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  updated_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX catalog_list_code ON catalog_list(list, lower(code));

CREATE TABLE catalog_ext (
  kind       TEXT NOT NULL CHECK (kind IN ('object','item','warehouse','company')),
  key        TEXT NOT NULL,
  data       TEXT NOT NULL DEFAULT '{}',
  updated_at TEXT NOT NULL,
  updated_by TEXT NOT NULL,
  PRIMARY KEY (kind, key)
) STRICT;

CREATE TABLE opening_invoice (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  account      TEXT NOT NULL,
  object_code  TEXT NOT NULL,
  invoice_no   TEXT NOT NULL CHECK (length(invoice_no) BETWEEN 1 AND 50),
  invoice_date TEXT NOT NULL,
  due_date     TEXT NOT NULL DEFAULT '',
  amount       INTEGER NOT NULL CHECK (amount > 0),
  note         TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX opening_invoice_acct ON opening_invoice(account, object_code);

UPDATE meta SET value = '41' WHERE key = 'schema_version';
