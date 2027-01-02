-- Sổ nghỉ dài ngày của nhân viên (Lô 47): thai sản, ốm đau, nghỉ không lương. Tháng nghỉ từ 14 ngày làm việc trở lên thì
-- dòng lương của tháng đó không tính bảo hiểm. Không lưu kết quả; luôn suy ra từ sổ này khi lập hoặc tính lại bảng lương nháp.
CREATE TABLE employee_leave (
  id          INTEGER PRIMARY KEY,
  employee_id INTEGER NOT NULL REFERENCES employee(id),
  kind        TEXT NOT NULL CHECK (kind IN ('maternity', 'sick', 'unpaid')),
  from_date   TEXT NOT NULL,
  to_date     TEXT NOT NULL,
  note        TEXT NOT NULL DEFAULT '',
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  CHECK (from_date <= to_date)
) STRICT;
CREATE INDEX employee_leave_employee ON employee_leave (employee_id, from_date);

UPDATE meta SET value = '27' WHERE key = 'schema_version';
