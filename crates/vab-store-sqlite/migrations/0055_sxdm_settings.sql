-- 0055 (Đợt C, tư vấn sắp xếp Thiết lập 22/12/2026):
-- * app_setting: thông số lưu theo dữ liệu kế toán thay vì trong trình duyệt (cấu hình tra cứu Cổng, người ký tờ khai
--   XML). Danh sách khóa đóng, kiểm ở lõi (vab_app::appsettings::APP_SETTING_KEYS).
-- * vat_period_change: các lần đổi kỳ kê khai GTGT, mỗi lần một ngày áp dụng; không sửa, không xóa. Kỳ chọn lúc tạo
--   dữ liệu (accounting_settings.vat_period) là mốc đầu tiên.
CREATE TABLE app_setting (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_by TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE vat_period_change (
  id             INTEGER PRIMARY KEY,
  effective_from TEXT NOT NULL UNIQUE,
  period         TEXT NOT NULL CHECK (period IN ('month', 'quarter')),
  reason         TEXT NOT NULL,
  changed_by     TEXT NOT NULL,
  changed_at     TEXT NOT NULL
) STRICT;

UPDATE meta SET value = '55' WHERE key = 'schema_version';
