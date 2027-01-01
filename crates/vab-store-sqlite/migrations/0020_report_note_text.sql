-- 0020: phần chữ của thuyết minh báo cáo tài chính B 09-DN (Lô 38). Mỗi năm một bộ; mục để trống thì không có dòng.
-- `section` là mã mục (I.1, IV.8, VIII.2...) theo bộ khung trong `vab-reports/src/notes_text.rs`; kho chỉ lưu chữ.
CREATE TABLE report_note_text (
  year       INTEGER NOT NULL CHECK (year BETWEEN 2000 AND 2100),
  section    TEXT NOT NULL,
  body       TEXT NOT NULL CHECK (length(body) > 0),
  updated_by TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (year, section)
) STRICT;

UPDATE meta SET value = '20' WHERE key = 'schema_version';
