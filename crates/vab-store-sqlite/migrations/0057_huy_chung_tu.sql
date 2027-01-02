-- 0057 (đặc tả hủy, bỏ ghi, sao chép chứng từ 22/12/2026, đợt 1).
-- * Hủy dùng cặp bút toán vô hiệu cùng ngày gốc như bỏ ghi; chứng từ chuyển trạng thái 'cancelled' và trả số: số cũ
--   sang cancelled_no, voucher_no thành 'HUY-' + 12 ký tự cuối của mã chứng từ, nên gõ lại được số cũ (ràng buộc
--   UNIQUE (voucher_type, voucher_no) giữ nguyên). Bộ đếm số tự cấp không lùi.
-- * voucher_snapshot: ảnh chụp nội dung chứng từ lúc hủy, xóa nháp, chuyển; mã băm SHA-256 của ảnh nằm trong dòng
--   audit_event (chuỗi băm), verify() so lại. Bảng chỉ thêm (hai trigger).
-- * copied_from: chứng từ lập bằng Sao chép (đợt 2).
-- * Quyền "Sửa, xóa của người khác" (bit 512): kế toán trưởng cấu hình theo vai trò; VAB không tự chặn, nên vai trò
--   đang có quyền Sửa được cấp sẵn quyền này.
ALTER TABLE voucher ADD COLUMN cancelled_no TEXT;
ALTER TABLE voucher ADD COLUMN cancelled_at TEXT;
ALTER TABLE voucher ADD COLUMN cancelled_by BLOB;
ALTER TABLE voucher ADD COLUMN cancel_reason TEXT;
ALTER TABLE voucher ADD COLUMN copied_from BLOB;
CREATE INDEX voucher_cancelled ON voucher(cancelled_at) WHERE status = 'cancelled';

CREATE TABLE voucher_snapshot (
  seq        INTEGER PRIMARY KEY REFERENCES audit_event(seq),
  voucher_id BLOB NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('cancel','delete','convert')),
  content    TEXT NOT NULL
) STRICT;
CREATE INDEX voucher_snapshot_voucher ON voucher_snapshot(voucher_id);
CREATE TRIGGER voucher_snapshot_append_only_u BEFORE UPDATE ON voucher_snapshot
BEGIN SELECT RAISE(ABORT, 'voucher_snapshot_append_only'); END;
CREATE TRIGGER voucher_snapshot_append_only_d BEFORE DELETE ON voucher_snapshot
BEGIN SELECT RAISE(ABORT, 'voucher_snapshot_append_only'); END;

UPDATE role_grant SET actions = actions | 512 WHERE (actions & 4) <> 0;

UPDATE meta SET value = '57' WHERE key = 'schema_version';
