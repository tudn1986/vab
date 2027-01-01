-- 0065: gợi ý lập phiếu mua từ hóa đơn Cổng thuế (26/12/2026). Dữ liệu cũ giữ nguyên, bút toán không đổi.
-- Dòng phiếu mua giữ mã, tên, đơn vị tính gốc của bên bán và số ô VAB điền mà chưa ai xem. Chi tiết từng ô nằm trong nội
-- dung đã nhập của phiếu (trade_input). Hóa đơn lấy từ Cổng vẫn không lưu vào dữ liệu kế toán.
ALTER TABLE trade_line ADD COLUMN seller_code TEXT NOT NULL DEFAULT '';
ALTER TABLE trade_line ADD COLUMN seller_name TEXT NOT NULL DEFAULT '';
ALTER TABLE trade_line ADD COLUMN seller_unit TEXT NOT NULL DEFAULT '';
ALTER TABLE trade_line ADD COLUMN unseen INTEGER NOT NULL DEFAULT 0;
CREATE INDEX trade_line_unseen ON trade_line (voucher_id) WHERE unseen > 0;

-- Đọc lịch sử của một nhà cung cấp theo chỉ mục thay cho quét mọi phiếu.
CREATE INDEX trade_doc_partner ON trade_doc (partner_id, doc_date);
CREATE INDEX voucher_line_credit_object ON voucher_line (credit_object) WHERE credit_object IS NOT NULL;
CREATE INDEX voucher_line_credit_account ON voucher_line (credit_account) WHERE credit_account IS NOT NULL;

UPDATE meta SET value = '65' WHERE key = 'schema_version';
