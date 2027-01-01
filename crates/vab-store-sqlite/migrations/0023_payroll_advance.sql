-- Tạm ứng trừ vào lương (Lô 41): số tạm ứng (TK 141, theo từng người) được trừ vào lương thực nhận của tháng.
-- Ghi sổ bảng lương sinh thêm Nợ 334 / Có 141 cho đúng số này.
ALTER TABLE payroll_line ADD COLUMN advance INTEGER NOT NULL DEFAULT 0 CHECK (advance >= 0);

UPDATE meta SET value = '23' WHERE key = 'schema_version';
