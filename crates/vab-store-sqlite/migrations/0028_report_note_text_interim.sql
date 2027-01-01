-- 0028: phần chữ của bản thuyết minh báo cáo tài chính chọn lọc B 09a-DN (Lô 51), theo kỳ báo cáo giữa niên độ.
-- Khóa là ngày kết thúc kỳ (`period_end`, yyyy-MM-dd): mỗi kỳ giữa niên độ một bộ chữ; mục để trống thì không có dòng.
-- `section` là mã mục (I.1, IV, VI.3...) theo bộ khung trong `vab-reports/src/notes_interim.rs`; kho chỉ lưu chữ.
CREATE TABLE report_note_text_interim (
  period_end TEXT NOT NULL CHECK (length(period_end) = 10),
  section    TEXT NOT NULL,
  body       TEXT NOT NULL CHECK (length(body) > 0),
  updated_by TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (period_end, section)
) STRICT;

UPDATE meta SET value = '28' WHERE key = 'schema_version';
