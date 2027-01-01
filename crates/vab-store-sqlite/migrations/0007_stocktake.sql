-- 0007: kiểm kê kho (roadmap 0.5). Một lần kiểm kê ghi số lượng đếm được so với số lượng sổ sách của một mặt hàng ở
-- một kho tại một ngày. Chênh lệch thiếu thành một phiếu xuất ('issue') chờ tính giá vốn như mọi phiếu xuất, nhưng bút
-- toán giá vốn ghi Nợ tài khoản trong stock_move.debit_account (mặc định 1381 — tài sản thiếu chờ xử lý) thay cho TK giá
-- vốn hàng bán của mặt hàng. Chênh lệch thừa thành một phiếu nhập ('receipt') có bút toán Nợ TK kho / Có 3381 ngay lúc
-- ghi, giá trị do kế toán nhập (không có giá để tự tính cho hàng thừa chưa rõ nguồn). Không thay đổi CHECK của stock_move.

ALTER TABLE stock_move ADD COLUMN debit_account TEXT;

CREATE TABLE stocktake (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  stocktake_date TEXT NOT NULL,
  item_id        BLOB NOT NULL REFERENCES stock_item(id),
  warehouse_id   BLOB NOT NULL REFERENCES warehouse(id),
  book_qty       TEXT NOT NULL,
  counted_qty    TEXT NOT NULL,
  diff_qty       TEXT NOT NULL,
  move_id        INTEGER REFERENCES stock_move(id),
  memo           TEXT NOT NULL DEFAULT '',
  created_by     BLOB NOT NULL REFERENCES app_user(id),
  created_at     TEXT NOT NULL
) STRICT;
CREATE INDEX stocktake_item ON stocktake (item_id, warehouse_id, stocktake_date);

UPDATE meta SET value = '7' WHERE key = 'schema_version';
