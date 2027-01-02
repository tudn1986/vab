-- 0039: đơn vị tính, đơn giá của dòng chứng từ mua bán (Lô 98); hộp hóa đơn điện tử chờ nhập (từ Cổng của cơ quan thuế,
-- tệp XML của người dùng hoặc của TVAN); bảng ánh xạ mã hàng của bên bán sang mã hàng VAB.
-- Không dùng REFERENCES (quy ước 0031..0038: tệp cũ phải dựng lại được); kiểm tra khi lưu.
-- Chứng từ lập trước Lô 98 không có dòng ở trade_line: báo cáo chi tiết hàng hóa chỉ thấy chứng từ từ Lô 98.
CREATE TABLE trade_line (
  voucher_id    BLOB    NOT NULL,
  line_no       INTEGER NOT NULL,
  item_code     TEXT    NOT NULL DEFAULT '',
  description   TEXT    NOT NULL DEFAULT '',
  unit          TEXT    NOT NULL DEFAULT '',
  qty           TEXT    NOT NULL DEFAULT '',
  unit_price    TEXT    NOT NULL DEFAULT '',
  price_derived INTEGER NOT NULL DEFAULT 0 CHECK (price_derived IN (0,1)),
  amount        INTEGER NOT NULL,
  vat_code      TEXT    NOT NULL DEFAULT '',
  PRIMARY KEY (voucher_id, line_no)
) STRICT;
CREATE INDEX trade_line_item ON trade_line (item_code);

CREATE TABLE einv_inbox (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  direction       TEXT NOT NULL CHECK (direction IN ('purchase','sold')),
  source          TEXT NOT NULL CHECK (source IN ('gdt','xml','tvan')),
  portal          TEXT NOT NULL DEFAULT 'standard' CHECK (portal IN ('standard','pos')),
  seller_tax_code TEXT NOT NULL,
  form_no         TEXT NOT NULL,
  series          TEXT NOT NULL,
  number          TEXT NOT NULL,
  issue_date      TEXT NOT NULL DEFAULT '',
  party_name      TEXT NOT NULL DEFAULT '',
  party_tax_code  TEXT NOT NULL DEFAULT '',
  net_amount      INTEGER,
  vat_amount      INTEGER,
  gross_amount    INTEGER,
  gdt_status      TEXT NOT NULL DEFAULT '',
  xml             BLOB,
  detail_json     TEXT NOT NULL DEFAULT '',
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL,
  UNIQUE (direction, seller_tax_code, form_no, series, number)
) STRICT;
CREATE INDEX einv_inbox_date ON einv_inbox (direction, issue_date);

CREATE TABLE einv_item_map (
  seller_tax_code  TEXT    NOT NULL,
  seller_item_key  TEXT    NOT NULL,
  seller_item_name TEXT    NOT NULL DEFAULT '',
  unit             TEXT    NOT NULL DEFAULT '',
  item_code        TEXT    NOT NULL DEFAULT '',
  account          TEXT    NOT NULL DEFAULT '',
  uses             INTEGER NOT NULL DEFAULT 1,
  updated_at       TEXT    NOT NULL,
  PRIMARY KEY (seller_tax_code, seller_item_key)
) STRICT;

UPDATE meta SET value = '39' WHERE key = 'schema_version';
