-- 0036: TSCĐ — khấu hao số dư giảm dần có điều chỉnh, theo sản lượng, đánh giá lại, kiểm kê TSCĐ/CCDC (Lô 81, dòng 77).
-- Không dùng REFERENCES tới voucher / account (kiểm tra khi lưu) để tệp cũ dựng lại được như 0031..0035.
ALTER TABLE asset ADD COLUMN method TEXT NOT NULL DEFAULT 'straight' CHECK (method IN ('straight','declining','units'));
-- Sản lượng theo công suất thiết kế (phương pháp theo sản lượng); 0 với các phương pháp khác.
ALTER TABLE asset ADD COLUMN total_units INTEGER NOT NULL DEFAULT 0 CHECK (total_units >= 0);
-- Số tháng của thẻ khi lập, dùng tính tỷ lệ số dư giảm dần (nâng cấp làm kéo dài life_months nên không dùng lại được).
ALTER TABLE asset ADD COLUMN method_life INTEGER NOT NULL DEFAULT 0 CHECK (method_life >= 0);

-- Sản lượng thực tế từng tháng của thẻ theo sản lượng.
CREATE TABLE asset_output (
  asset_id   INTEGER NOT NULL,
  month      TEXT NOT NULL,
  units      INTEGER NOT NULL CHECK (units >= 0),
  note       TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (asset_id, month)
) STRICT;

-- Đánh giá lại TSCĐ: đổi nguyên giá và hao mòn lũy kế, chênh lệch vào 412, lập lịch khấu hao mới từ tháng hiệu lực.
CREATE TABLE asset_revalue (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  asset_id         INTEGER NOT NULL,
  effective_month  TEXT NOT NULL,
  revalue_date     TEXT NOT NULL,
  old_cost         INTEGER NOT NULL,
  new_cost         INTEGER NOT NULL CHECK (new_cost > 0),
  old_accumulated  INTEGER NOT NULL,
  new_accumulated  INTEGER NOT NULL CHECK (new_accumulated >= 0),
  months           INTEGER NOT NULL CHECK (months > 0),
  base             INTEGER NOT NULL CHECK (base > 0),
  reserve_account  TEXT NOT NULL,
  voucher_id       BLOB,
  prev_life_months INTEGER NOT NULL,
  note             TEXT NOT NULL DEFAULT '',
  created_by       TEXT NOT NULL,
  created_at       TEXT NOT NULL
) STRICT;
CREATE INDEX asset_revalue_asset ON asset_revalue (asset_id, id);

-- Kiểm kê TSCĐ, CCDC: một đợt kiểm kê chốt tại một ngày; mỗi dòng là một thẻ đang dùng tại ngày đó.
CREATE TABLE asset_count (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  count_no    TEXT NOT NULL UNIQUE,
  count_date  TEXT NOT NULL,
  scope       TEXT NOT NULL DEFAULT 'all' CHECK (scope IN ('all','fixed','prepaid')),
  status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','closed')),
  note        TEXT NOT NULL DEFAULT '',
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  closed_by   TEXT,
  closed_at   TEXT
) STRICT;

CREATE TABLE asset_count_line (
  count_id    INTEGER NOT NULL,
  asset_id    INTEGER NOT NULL,
  code        TEXT NOT NULL,
  name        TEXT NOT NULL,
  kind        TEXT NOT NULL,
  cost        INTEGER NOT NULL,
  remaining   INTEGER NOT NULL,
  result      TEXT NOT NULL DEFAULT 'pending' CHECK (result IN ('pending','found','missing','damaged')),
  note        TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (count_id, asset_id)
) STRICT;

-- Tài sản thừa: có thực tế nhưng chưa có thẻ.
CREATE TABLE asset_count_extra (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  count_id    INTEGER NOT NULL,
  name        TEXT NOT NULL,
  location    TEXT NOT NULL DEFAULT '',
  note        TEXT NOT NULL DEFAULT ''
) STRICT;

UPDATE meta SET value = '36' WHERE key = 'schema_version';
