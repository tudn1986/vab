-- 0019: tờ khai thuế đã lập (Lô 36). Mỗi dòng là một bản tờ khai 01/GTGT (kind gtgt01, kỳ tháng/quý/tùy chọn) hoặc quyết
-- toán 03/TNDN (kind tndn03, cả năm): bản nháp (số nhập tay đang dùng) hoặc bản đã nộp (ảnh chụp các chỉ tiêu tại thời điểm
-- nộp, để về sau so với số liệu sổ sách hiện tại). Một kỳ chỉ có một bản nháp; bản đã nộp không sửa, nộp bổ sung là một
-- dòng mới. `snapshot` là JSON của tờ khai do lớp API dựng; kho chỉ lưu.
CREATE TABLE tax_return (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  kind            TEXT NOT NULL CHECK (kind IN ('gtgt01', 'tndn03')),
  period_from     TEXT NOT NULL,
  period_to       TEXT NOT NULL,
  label           TEXT NOT NULL,
  status          TEXT NOT NULL CHECK (status IN ('draft', 'filed')),
  manual          TEXT NOT NULL,
  snapshot        TEXT NOT NULL,
  headline_label  TEXT NOT NULL,
  headline_amount INTEGER NOT NULL,
  note            TEXT NOT NULL,
  filed_date      TEXT,
  filed_ref       TEXT NOT NULL DEFAULT '',
  created_by      TEXT NOT NULL,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX tax_return_one_draft ON tax_return (kind, period_from, period_to) WHERE status = 'draft';

UPDATE meta SET value = '19' WHERE key = 'schema_version';
