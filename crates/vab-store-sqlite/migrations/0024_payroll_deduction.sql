-- Khấu trừ khác vào lương (Lô 43): bồi thường, thu hồi lương trả thừa, phạt, khoản khác; trừ vào lương thực nhận, không ảnh hưởng thuế.
-- Cột `other_deduction` giữ tổng số của dòng lương; bảng `payroll_deduction` giữ từng khoản để ghi sổ đúng tài khoản.
ALTER TABLE payroll_line ADD COLUMN other_deduction INTEGER NOT NULL DEFAULT 0 CHECK (other_deduction >= 0);

CREATE TABLE payroll_deduction (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id      INTEGER NOT NULL REFERENCES payroll_run(id),
  employee_id INTEGER NOT NULL REFERENCES employee(id),
  kind        TEXT NOT NULL CHECK (kind IN ('compensation','overpaid','fine','other')),
  amount      INTEGER NOT NULL CHECK (amount > 0),
  note        TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX payroll_deduction_line ON payroll_deduction (run_id, employee_id);

UPDATE meta SET value = '24' WHERE key = 'schema_version';
