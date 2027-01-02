-- 0008: giá xuất kho đích danh (roadmap 0.5). Mặt hàng có thêm phương pháp 'specific': mỗi phiếu xuất chỉ rõ xuất từ
-- lô (phiếu nhập hoặc tồn đầu) nào, bao nhiêu; giá vốn = giá của đúng lô đó. stock_issue_lot ghi phần lô của từng
-- phiếu xuất. SQLite không sửa CHECK tại chỗ nên dựng lại stock_item; defer_foreign_keys để DROP khi stock_move và
-- stocktake còn tham chiếu (kiểm tra lại khi COMMIT, lúc đó bảng mới đã mang đúng tên và đủ id).
PRAGMA defer_foreign_keys = ON;

CREATE TABLE stock_item_new (
  id                BLOB PRIMARY KEY,
  code              TEXT NOT NULL UNIQUE,
  name              TEXT NOT NULL,
  unit              TEXT NOT NULL,
  method            TEXT NOT NULL CHECK (method IN ('moving_average','period_average','fifo','specific')),
  inventory_account TEXT NOT NULL,
  cogs_account      TEXT NOT NULL,
  active            INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1))
) STRICT;
-- Thứ tự bắt buộc: SQLite chỉ giảm bộ đếm khóa ngoại hoãn khi chèn dòng vào bảng đang mang tên stock_item, nên
-- sao lưu dữ liệu ra bảng tạm, bỏ bảng cũ, đổi tên bảng mới rồi mới chèn lại (chép vào stock_item_new sẽ làm COMMIT
-- báo lỗi khóa ngoại).
CREATE TABLE stock_item_bak AS SELECT id, code, name, unit, method, inventory_account, cogs_account, active FROM stock_item;
DROP TABLE stock_item;
ALTER TABLE stock_item_new RENAME TO stock_item;
INSERT INTO stock_item (id, code, name, unit, method, inventory_account, cogs_account, active)
  SELECT id, code, name, unit, method, inventory_account, cogs_account, active FROM stock_item_bak;
DROP TABLE stock_item_bak;

CREATE TABLE stock_issue_lot (
  issue_move_id   INTEGER NOT NULL REFERENCES stock_move(id),
  receipt_move_id INTEGER NOT NULL REFERENCES stock_move(id),
  qty             TEXT NOT NULL,
  PRIMARY KEY (issue_move_id, receipt_move_id)
) STRICT;
CREATE INDEX stock_issue_lot_receipt ON stock_issue_lot (receipt_move_id);

UPDATE meta SET value = '8' WHERE key = 'schema_version';
