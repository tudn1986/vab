-- 0040 (Lô 101b): tài khoản kho theo từng dòng sổ kho. Một mã hàng có thể nhập vào TK 152, 156, 153... tùy nghiệp vụ;
-- tồn kho và giá xuất tính riêng theo (mặt hàng, kho, TK kho). Dữ liệu cũ lấy TK kho của mặt hàng.
ALTER TABLE stock_move ADD COLUMN inventory_account TEXT;
UPDATE stock_move SET inventory_account = (SELECT i.inventory_account FROM stock_item i WHERE i.id = stock_move.item_id);

UPDATE meta SET value = '40' WHERE key = 'schema_version';
