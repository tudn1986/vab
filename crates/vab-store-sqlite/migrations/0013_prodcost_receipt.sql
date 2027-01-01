-- 0013: giá thành sản xuất tự lập phiếu nhập kho thành phẩm (kho và phiếu nhập của từng sản phẩm).
ALTER TABLE prodcost_output ADD COLUMN warehouse TEXT;
ALTER TABLE prodcost_output ADD COLUMN receipt_move_id INTEGER;

UPDATE meta SET value = '13' WHERE key = 'schema_version';
