-- Nâng cấp tài sản cố định (Lô 45): tăng nguyên giá và lập lịch khấu hao mới từ tháng liền sau tháng đã chạy gần nhất.
-- Lịch cũ giữ nguyên (các tháng đã chạy không đổi); mỗi lần nâng cấp là một "đoạn lịch" mới ghi đè từ tháng hiệu lực.
-- `prev_cost`, `prev_life_months` giữ giá trị trước để hoàn tác.
CREATE TABLE asset_upgrade (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  asset_id         INTEGER NOT NULL REFERENCES asset(id),
  effective_month  TEXT NOT NULL,
  upgrade_date     TEXT NOT NULL,
  added_cost       INTEGER NOT NULL CHECK (added_cost > 0),
  months           INTEGER NOT NULL CHECK (months > 0),
  base             INTEGER NOT NULL CHECK (base > 0),
  source_account   TEXT NOT NULL DEFAULT '',
  voucher_id       BLOB REFERENCES voucher(id),
  prev_cost        INTEGER NOT NULL,
  prev_life_months INTEGER NOT NULL,
  note             TEXT NOT NULL DEFAULT '',
  created_by       TEXT NOT NULL,
  created_at       TEXT NOT NULL
) STRICT;
CREATE INDEX asset_upgrade_asset ON asset_upgrade (asset_id, id);

UPDATE meta SET value = '25' WHERE key = 'schema_version';
