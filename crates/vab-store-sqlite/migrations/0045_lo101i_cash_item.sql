-- 0045 (Lô 101i, DM25): mục thu, chi. Một chứng từ gắn một mục (bảng phụ, không sửa chứng từ hay sổ cái). Báo cáo
-- lưu chuyển tiền tệ trực tiếp đưa tiền của chứng từ đã gắn mục vào chỉ tiêu B03 của mục (`b03_code`).
CREATE TABLE cash_item (
  id        BLOB PRIMARY KEY,
  code      TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(code) BETWEEN 1 AND 20),
  name      TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  kind      TEXT NOT NULL CHECK (kind IN ('thu','chi','ca')),
  b03_code  TEXT NOT NULL DEFAULT '' CHECK (b03_code IN ('','01','02','03','04','05','06','07','21','22','23','24',
                                                         '25','26','27','31','32','33','34','35','36')),
  note      TEXT NOT NULL DEFAULT '',
  active    INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1))
) STRICT;

CREATE TABLE voucher_cash_item (
  voucher_id BLOB PRIMARY KEY,
  item_id    BLOB NOT NULL REFERENCES cash_item(id)
) STRICT, WITHOUT ROWID;
CREATE INDEX voucher_cash_item_item ON voucher_cash_item(item_id);

CREATE TRIGGER cash_item_no_delete_used BEFORE DELETE ON cash_item
WHEN EXISTS (SELECT 1 FROM voucher_cash_item WHERE item_id = OLD.id)
BEGIN SELECT RAISE(ABORT, 'cash_item_in_use'); END;

INSERT INTO cash_item (id, code, name, kind, b03_code) VALUES
  (randomblob(16), 'THU01', 'Thu tiền bán hàng, cung cấp dịch vụ', 'thu', '01'),
  (randomblob(16), 'THU02', 'Thu khác từ hoạt động kinh doanh', 'thu', '06'),
  (randomblob(16), 'THU03', 'Thu thanh lý, nhượng bán tài sản cố định', 'thu', '22'),
  (randomblob(16), 'THU04', 'Thu hồi cho vay', 'thu', '24'),
  (randomblob(16), 'THU05', 'Thu hồi vốn đầu tư vào đơn vị khác', 'thu', '26'),
  (randomblob(16), 'THU06', 'Thu lãi cho vay, cổ tức, lợi nhuận được chia', 'thu', '27'),
  (randomblob(16), 'THU07', 'Nhận vốn góp của chủ sở hữu', 'thu', '31'),
  (randomblob(16), 'THU08', 'Thu tiền đi vay', 'thu', '33'),
  (randomblob(16), 'CHI01', 'Chi trả người cung cấp hàng hóa, dịch vụ', 'chi', '02'),
  (randomblob(16), 'CHI02', 'Chi trả người lao động', 'chi', '03'),
  (randomblob(16), 'CHI03', 'Chi trả lãi vay', 'chi', '04'),
  (randomblob(16), 'CHI04', 'Nộp thuế thu nhập doanh nghiệp', 'chi', '05'),
  (randomblob(16), 'CHI05', 'Chi khác cho hoạt động kinh doanh', 'chi', '07'),
  (randomblob(16), 'CHI06', 'Chi mua sắm, xây dựng tài sản dài hạn', 'chi', '21'),
  (randomblob(16), 'CHI07', 'Chi cho vay, mua công cụ nợ', 'chi', '23'),
  (randomblob(16), 'CHI08', 'Chi góp vốn vào đơn vị khác', 'chi', '25'),
  (randomblob(16), 'CHI09', 'Trả lại vốn góp cho chủ sở hữu', 'chi', '32'),
  (randomblob(16), 'CHI10', 'Trả nợ gốc vay', 'chi', '34'),
  (randomblob(16), 'CHI11', 'Trả nợ gốc thuê tài chính', 'chi', '35'),
  (randomblob(16), 'CHI12', 'Trả cổ tức, lợi nhuận cho chủ sở hữu', 'chi', '36');

UPDATE meta SET value = '45' WHERE key = 'schema_version';
