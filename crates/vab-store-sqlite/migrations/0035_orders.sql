-- 0035: báo giá, đơn bán hàng, đơn mua hàng (Lô 79, dòng 72). Các chứng từ này KHÔNG ghi sổ cái và không làm biến động kho:
-- chỉ là cam kết thương mại. Mức thực hiện tính từ các chứng từ bán/mua (trade_doc) được gắn vào đơn.
-- Không dùng REFERENCES tới voucher / accounting_object / stock_item (kiểm tra khi lưu) để tệp cũ dựng lại được như 0031..0033.
CREATE TABLE order_doc (
  id            INTEGER PRIMARY KEY,
  kind          TEXT NOT NULL CHECK (kind IN ('quote','sales_order','purchase_order')),
  year          INTEGER NOT NULL,
  seq           INTEGER NOT NULL CHECK (seq >= 1),
  doc_no        TEXT NOT NULL UNIQUE,
  doc_date      TEXT NOT NULL,
  due_date      TEXT,
  partner_id    BLOB NOT NULL,
  status        TEXT NOT NULL CHECK (status IN ('draft','confirmed','closed','cancelled')),
  memo          TEXT NOT NULL DEFAULT '',
  terms         TEXT NOT NULL DEFAULT '',
  net_amount    INTEGER NOT NULL DEFAULT 0 CHECK (net_amount >= 0),
  vat_amount    INTEGER NOT NULL DEFAULT 0 CHECK (vat_amount >= 0),
  source_id     INTEGER,
  converted_to  INTEGER,
  cancel_reason TEXT NOT NULL DEFAULT '',
  created_by    TEXT NOT NULL,
  created_at    TEXT NOT NULL,
  updated_by    TEXT,
  updated_at    TEXT,
  UNIQUE (kind, year, seq)
) STRICT;
CREATE INDEX order_doc_date ON order_doc (kind, doc_date);

CREATE TABLE order_line (
  order_id    INTEGER NOT NULL,
  line_no     INTEGER NOT NULL CHECK (line_no >= 1),
  description TEXT NOT NULL DEFAULT '',
  item_id     BLOB,
  unit        TEXT NOT NULL DEFAULT '',
  qty         TEXT NOT NULL,
  unit_price  INTEGER NOT NULL CHECK (unit_price >= 0),
  amount      INTEGER NOT NULL CHECK (amount >= 0),
  vat_code    TEXT NOT NULL DEFAULT '',
  vat_amount  INTEGER NOT NULL DEFAULT 0 CHECK (vat_amount >= 0),
  PRIMARY KEY (order_id, line_no)
) STRICT;

-- Một chứng từ bán/mua chỉ gắn vào một đơn; một đơn có nhiều chứng từ (giao nhiều đợt).
CREATE TABLE order_link (
  order_id   INTEGER NOT NULL,
  voucher_id BLOB NOT NULL UNIQUE,
  linked_by  TEXT NOT NULL,
  linked_at  TEXT NOT NULL,
  PRIMARY KEY (order_id, voucher_id)
) STRICT;

UPDATE meta SET value = '35' WHERE key = 'schema_version';
