-- 0053 (Lô 102, phân hệ mua hàng): nhận hóa đơn mua hàng về sau (MUA-01), hàng mua đi đường TK 151 (MUA-02), chứng từ
-- chi phí mua hàng phân bổ cho nhiều chứng từ mua (MUA-03), giảm giá hàng mua ghi giảm sổ kho (MUA-04), thông tin chung
-- của chứng từ mua (MUA-05).
--
-- Sổ kho có thêm phiếu "điều chỉnh giá trị": kind 'receipt', số lượng '0', giá trị có dấu, adjust_of trỏ phiếu nhập gốc.
-- Phiếu xuất khỏi TK 151 khi nhập kho hàng đi đường có giá xác định ngay (transit_of trỏ phiếu nhập đi đường), lần tính
-- giá không ghi đè. SQLite không sửa CHECK tại chỗ nên dựng lại stock_move (như 0006, 0008): giữ nguyên id, dữ liệu,
-- chỉ mục; defer_foreign_keys vì stocktake, stock_issue_lot và chính stock_move (pair_move_id) tham chiếu bảng này.
PRAGMA defer_foreign_keys = ON;

CREATE TABLE stock_move_new (
  id                INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id           BLOB NOT NULL REFERENCES stock_item(id),
  warehouse_id      BLOB NOT NULL REFERENCES warehouse(id),
  move_date         TEXT NOT NULL,
  kind              TEXT NOT NULL CHECK (kind IN ('opening','receipt','issue','transfer_out','transfer_in')),
  qty               TEXT NOT NULL,
  amount            INTEGER,
  voucher_id        BLOB REFERENCES voucher(id),
  costed_voucher_id BLOB REFERENCES voucher(id),
  pair_move_id      INTEGER REFERENCES stock_move_new(id),
  memo              TEXT NOT NULL DEFAULT '',
  created_by        BLOB NOT NULL REFERENCES app_user(id),
  created_at        TEXT NOT NULL,
  debit_account     TEXT,
  inventory_account TEXT,
  dims              TEXT NOT NULL DEFAULT '',
  adjust_of         INTEGER REFERENCES stock_move_new(id),
  transit_of        INTEGER REFERENCES stock_move_new(id),
  CHECK (kind IN ('issue','transfer_out','transfer_in') OR amount IS NOT NULL),
  CHECK (amount IS NULL OR amount >= 0 OR adjust_of IS NOT NULL),
  CHECK (adjust_of IS NULL OR (kind = 'receipt' AND qty = '0')),
  CHECK (transit_of IS NULL OR (kind = 'issue' AND amount IS NOT NULL))
) STRICT;
CREATE TABLE stock_move_bak AS SELECT id, item_id, warehouse_id, move_date, kind, qty, amount, voucher_id, costed_voucher_id,
  pair_move_id, memo, created_by, created_at, debit_account, inventory_account, dims FROM stock_move;
DROP TABLE stock_move;
ALTER TABLE stock_move_new RENAME TO stock_move;
INSERT INTO stock_move (id, item_id, warehouse_id, move_date, kind, qty, amount, voucher_id, costed_voucher_id, pair_move_id,
  memo, created_by, created_at, debit_account, inventory_account, dims)
  SELECT id, item_id, warehouse_id, move_date, kind, qty, amount, voucher_id, costed_voucher_id, pair_move_id,
  memo, created_by, created_at, debit_account, inventory_account, dims FROM stock_move_bak ORDER BY id;
DROP TABLE stock_move_bak;
CREATE INDEX stock_move_item ON stock_move (item_id, warehouse_id, move_date, id);
CREATE INDEX stock_move_pair ON stock_move (pair_move_id);
CREATE INDEX stock_move_voucher ON stock_move (voucher_id);
CREATE INDEX stock_move_adjust ON stock_move (adjust_of) WHERE adjust_of IS NOT NULL;
CREATE INDEX stock_move_transit ON stock_move (transit_of) WHERE transit_of IS NOT NULL;

-- MUA-05: thông tin chung của chứng từ mua (bản đầy đủ cũng nằm trong trade_input).
ALTER TABLE trade_doc ADD COLUMN deliverer TEXT NOT NULL DEFAULT '';
ALTER TABLE trade_doc ADD COLUMN buyer_id BLOB REFERENCES accounting_object(id);
ALTER TABLE trade_doc ADD COLUMN attachments TEXT NOT NULL DEFAULT '';
ALTER TABLE trade_doc ADD COLUMN reference TEXT NOT NULL DEFAULT '';
CREATE INDEX trade_doc_buyer ON trade_doc (buyer_id) WHERE buyer_id IS NOT NULL;

-- MUA-01: chứng từ nhận hóa đơn mua hàng. Thuế GTGT ghi ở chứng từ này; dòng hàng của bảng kê mua vào là các dòng
-- invoice_line role 'goods' gắn với chứng từ này (line_no từ 1001), không có dòng sổ cái tiền hàng.
CREATE TABLE invoice_receipt (
  voucher_id   BLOB PRIMARY KEY REFERENCES voucher(id),
  partner_id   BLOB NOT NULL REFERENCES accounting_object(id),
  doc_date     TEXT NOT NULL,
  form_no      TEXT NOT NULL,
  series       TEXT NOT NULL,
  number       TEXT NOT NULL,
  invoice_date TEXT NOT NULL,
  seller_tax_code TEXT NOT NULL DEFAULT '',
  net_amount   INTEGER NOT NULL,
  vat_amount   INTEGER NOT NULL,
  settlement   TEXT NOT NULL,
  input        TEXT NOT NULL
) STRICT;
CREATE INDEX invoice_receipt_date ON invoice_receipt (doc_date);
CREATE TABLE invoice_receipt_line (
  voucher_id        BLOB NOT NULL REFERENCES voucher(id),
  source_voucher_id BLOB NOT NULL REFERENCES voucher(id),
  source_line_no    INTEGER NOT NULL,
  base              INTEGER NOT NULL,
  vat_code          TEXT NOT NULL,
  vat_amount        INTEGER NOT NULL,
  non_deductible    INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (voucher_id, source_voucher_id, source_line_no)
) STRICT;
CREATE INDEX invoice_receipt_line_source ON invoice_receipt_line (source_voucher_id);

-- MUA-02: nhập kho hàng đi đường.
CREATE TABLE transit_arrival (
  voucher_id BLOB PRIMARY KEY REFERENCES voucher(id),
  doc_date   TEXT NOT NULL,
  memo       TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE TABLE transit_arrival_line (
  voucher_id      BLOB NOT NULL REFERENCES voucher(id),
  line_no         INTEGER NOT NULL,
  transit_move_id INTEGER NOT NULL,
  issue_move_id   INTEGER,
  receipt_move_id INTEGER,
  qty             TEXT NOT NULL,
  amount          INTEGER NOT NULL,
  PRIMARY KEY (voucher_id, line_no)
) STRICT;
CREATE INDEX transit_arrival_line_move ON transit_arrival_line (transit_move_id);

-- MUA-03: chứng từ chi phí mua hàng và bảng phân bổ (một dòng cho mỗi dòng hàng đích).
CREATE TABLE purchase_cost (
  voucher_id  BLOB PRIMARY KEY REFERENCES voucher(id),
  partner_id  BLOB NOT NULL REFERENCES accounting_object(id),
  doc_date    TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  amount      INTEGER NOT NULL,
  vat_amount  INTEGER NOT NULL DEFAULT 0,
  non_deductible INTEGER NOT NULL DEFAULT 0,
  allocate    TEXT NOT NULL,
  invoice_no  TEXT NOT NULL DEFAULT '',
  settlement  TEXT NOT NULL,
  input       TEXT NOT NULL
) STRICT;
CREATE INDEX purchase_cost_date ON purchase_cost (doc_date);
CREATE TABLE purchase_cost_alloc (
  voucher_id        BLOB NOT NULL REFERENCES voucher(id),
  line_no           INTEGER NOT NULL,
  target_voucher_id BLOB NOT NULL REFERENCES voucher(id),
  target_move_id    INTEGER NOT NULL,
  adjust_move_id    INTEGER,
  amount            INTEGER NOT NULL,
  PRIMARY KEY (voucher_id, line_no)
) STRICT;
CREATE INDEX purchase_cost_alloc_target ON purchase_cost_alloc (target_voucher_id);

UPDATE meta SET value = '53' WHERE key = 'schema_version';
