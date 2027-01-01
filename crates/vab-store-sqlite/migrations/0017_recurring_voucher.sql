-- 0017: chứng từ định kỳ (Lô 33). Một mẫu chứng từ (tiền thuê nhà, lãi vay, phí dịch vụ hằng tháng ...) được tạo lại mỗi
-- tháng thành chứng từ thật. `recurring_run` ghi tháng nào đã tạo chứng từ nào, nên tạo lại cùng một tháng không sinh
-- thêm chứng từ. `voucher_id` cố ý không có khóa ngoại: chứng từ nháp có thể bị xóa, khi đó tháng đó được tạo lại.
CREATE TABLE recurring_voucher (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  code         TEXT NOT NULL UNIQUE,
  name         TEXT NOT NULL,
  voucher_type TEXT NOT NULL,
  day_of_month INTEGER NOT NULL CHECK (day_of_month BETWEEN 1 AND 31),
  start_month  TEXT NOT NULL,
  end_month    TEXT,
  active       INTEGER NOT NULL DEFAULT 1,
  template     TEXT NOT NULL,
  created_by   TEXT NOT NULL,
  created_at   TEXT NOT NULL
) STRICT;

CREATE TABLE recurring_run (
  recurring_id INTEGER NOT NULL REFERENCES recurring_voucher(id),
  month        TEXT NOT NULL,
  voucher_id   BLOB NOT NULL,
  created_by   TEXT NOT NULL,
  created_at   TEXT NOT NULL,
  PRIMARY KEY (recurring_id, month)
) STRICT;

UPDATE meta SET value = '17' WHERE key = 'schema_version';
