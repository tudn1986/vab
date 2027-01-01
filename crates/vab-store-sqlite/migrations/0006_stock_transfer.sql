-- 0006: chuyển kho giữa hai kho (roadmap 0.5). stock_move có thêm hai loại dòng, 'transfer_out' (kho
-- nguồn, giống 'issue': chỉ có số lượng, giá vốn do một lần tính giá vốn gán sau) và 'transfer_in' (kho
-- đích, giống 'receipt' nhưng giá trị cũng do lần tính giá vốn đó gán — bằng đúng giá vốn của dòng
-- 'transfer_out' cùng cặp — chứ không nhập tay như phiếu nhập mua). Hai dòng của cùng một lần chuyển nối
-- với nhau qua pair_move_id. Bút toán ghi sổ của chuyển kho là Nợ/Có cùng một tài khoản kho (vì
-- inventory_account theo mặt hàng, không theo kho) — xem lý do trong stock.rs.
-- SQLite không cho sửa CHECK tại chỗ nên phải dựng lại bảng.

CREATE TABLE stock_move_new (
  id                INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id           BLOB NOT NULL REFERENCES stock_item(id),
  warehouse_id      BLOB NOT NULL REFERENCES warehouse(id),
  move_date         TEXT NOT NULL,
  kind              TEXT NOT NULL CHECK (kind IN ('opening','receipt','issue','transfer_out','transfer_in')),
  qty               TEXT NOT NULL,
  amount            INTEGER CHECK (amount IS NULL OR amount >= 0),
  voucher_id        BLOB REFERENCES voucher(id),
  costed_voucher_id BLOB REFERENCES voucher(id),
  pair_move_id      INTEGER REFERENCES stock_move_new(id),
  memo              TEXT NOT NULL DEFAULT '',
  created_by        BLOB NOT NULL REFERENCES app_user(id),
  created_at        TEXT NOT NULL,
  CHECK (kind IN ('issue','transfer_out','transfer_in') OR amount IS NOT NULL)
) STRICT;

INSERT INTO stock_move_new
  (id, item_id, warehouse_id, move_date, kind, qty, amount, voucher_id, costed_voucher_id, memo, created_by, created_at)
  SELECT id, item_id, warehouse_id, move_date, kind, qty, amount, voucher_id, costed_voucher_id, memo, created_by, created_at
  FROM stock_move;

DROP TABLE stock_move;
ALTER TABLE stock_move_new RENAME TO stock_move;
CREATE INDEX stock_move_item ON stock_move (item_id, warehouse_id, move_date, id);
CREATE INDEX stock_move_pair ON stock_move (pair_move_id);

UPDATE meta SET value = '6' WHERE key = 'schema_version';
