-- Mã số BHXH của nhân viên (10 chữ số), dùng cho bảng kê biến động lao động tham gia BHXH (Lô 46).
ALTER TABLE employee ADD COLUMN bhxh_no TEXT NOT NULL DEFAULT '';

UPDATE meta SET value = '26' WHERE key = 'schema_version';
