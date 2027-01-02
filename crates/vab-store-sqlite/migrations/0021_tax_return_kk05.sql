-- 0021: cho phép lưu tờ khai khấu trừ thuế TNCN 05/KK-TNCN (kind kk05, kỳ tháng hoặc quý) trong bảng tờ khai đã lập.
-- SQLite không đổi được ràng buộc CHECK tại chỗ nên dựng lại bảng, giữ nguyên dữ liệu (id, thứ tự) và chỉ mục.
CREATE TABLE tax_return_new (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  kind            TEXT NOT NULL CHECK (kind IN ('gtgt01', 'tndn03', 'kk05')),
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
INSERT INTO tax_return_new
  (id, kind, period_from, period_to, label, status, manual, snapshot, headline_label, headline_amount, note,
   filed_date, filed_ref, created_by, created_at, updated_at)
SELECT id, kind, period_from, period_to, label, status, manual, snapshot, headline_label, headline_amount, note,
   filed_date, filed_ref, created_by, created_at, updated_at FROM tax_return;
DROP TABLE tax_return;
ALTER TABLE tax_return_new RENAME TO tax_return;
CREATE UNIQUE INDEX tax_return_one_draft ON tax_return (kind, period_from, period_to) WHERE status = 'draft';

UPDATE meta SET value = '21' WHERE key = 'schema_version';
