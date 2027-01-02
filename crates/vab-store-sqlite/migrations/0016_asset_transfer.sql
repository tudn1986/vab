-- 0016: điều chuyển bộ phận của tài sản (Lô 32). Đổi tài khoản chi phí của thẻ đã chạy khấu hao: các tháng đã chạy giữ
-- nguyên tài khoản cũ, từ tháng chưa chạy dùng tài khoản mới; mỗi lần đổi được ghi lại để xem trên thẻ.
CREATE TABLE asset_transfer (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  asset_id        INTEGER NOT NULL REFERENCES asset(id),
  effective_month TEXT NOT NULL,
  from_account    TEXT NOT NULL,
  to_account      TEXT NOT NULL,
  changed_by      TEXT NOT NULL,
  changed_at      TEXT NOT NULL
) STRICT;
CREATE INDEX asset_transfer_asset ON asset_transfer (asset_id, id);

UPDATE meta SET value = '16' WHERE key = 'schema_version';
