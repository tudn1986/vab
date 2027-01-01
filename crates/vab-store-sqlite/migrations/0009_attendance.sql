-- 0009: chấm công và tăng ca (roadmap 0.6). Một dòng cho mỗi (tháng, nhân viên); số tiền suy ra từ lương hợp đồng khi đọc
-- và khi áp dụng vào bảng lương nháp, nên không lưu số tiền ở đây. Ngày/giờ lưu dạng chữ thập phân như số lượng kho.
CREATE TABLE attendance (
  month            TEXT NOT NULL,
  employee_id      INTEGER NOT NULL REFERENCES employee(id),
  std_days         TEXT NOT NULL,
  worked_days      TEXT NOT NULL,
  paid_leave_days  TEXT NOT NULL,
  ot_weekday_hours TEXT NOT NULL,
  ot_rest_hours    TEXT NOT NULL,
  ot_holiday_hours TEXT NOT NULL,
  night_hours      TEXT NOT NULL,
  extra_taxable    INTEGER NOT NULL DEFAULT 0 CHECK (extra_taxable >= 0),
  extra_exempt     INTEGER NOT NULL DEFAULT 0 CHECK (extra_exempt >= 0),
  note             TEXT NOT NULL DEFAULT '',
  updated_by       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  PRIMARY KEY (month, employee_id)
) STRICT, WITHOUT ROWID;

UPDATE meta SET value = '9' WHERE key = 'schema_version';
