-- 0058 (đặc tả hủy, bỏ ghi, sao chép chứng từ 22/12/2026, đợt 3).
-- * reversal_of: chứng từ đảo lập ở kỳ đang mở cho một chứng từ đã ghi sổ thuộc kỳ đã khóa. Chứng từ gốc giữ nguyên
--   trạng thái và vẫn trên báo cáo kỳ cũ; hai chứng từ trỏ nhau qua cột này.
ALTER TABLE voucher ADD COLUMN reversal_of BLOB;
CREATE INDEX voucher_reversal_of ON voucher(reversal_of) WHERE reversal_of IS NOT NULL;

UPDATE meta SET value = '58' WHERE key = 'schema_version';
