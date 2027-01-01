-- 0012: kiểm soát quỹ tiền mặt (lỗi F-RPT-03). Khi bật, mọi bút toán làm quỹ tiền mặt (TK 111) âm ở bất kỳ ngày nào từ
-- ngày ghi sổ trở đi bị từ chối. Mặc định tắt để không đổi hành vi của dữ liệu đang dùng.
CREATE TABLE cash_control (
  id                   INTEGER PRIMARY KEY CHECK (id = 1),
  block_negative_cash  INTEGER NOT NULL DEFAULT 0 CHECK (block_negative_cash IN (0, 1))
) STRICT;
INSERT INTO cash_control (id) VALUES (1);

UPDATE meta SET value = '12' WHERE key = 'schema_version';
