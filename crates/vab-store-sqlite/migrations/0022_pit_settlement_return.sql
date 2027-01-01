-- 0022: tờ khai quyết toán thuế TNCN 05/QTT-TNCN (kind qtt05): danh sách người lao động ủy quyền quyết toán theo năm,
-- số định danh cá nhân của người lao động, ngày sinh và giấy tờ của người phụ thuộc (bảng kê 05-1, 05-3/BK-QTT-TNCN).
ALTER TABLE employee ADD COLUMN id_number TEXT NOT NULL DEFAULT '';
ALTER TABLE dependent ADD COLUMN birth_date TEXT NOT NULL DEFAULT '';
ALTER TABLE dependent ADD COLUMN id_type TEXT NOT NULL DEFAULT '';
ALTER TABLE dependent ADD COLUMN id_number TEXT NOT NULL DEFAULT '';

-- Người lao động đã ủy quyền cho doanh nghiệp quyết toán thay trong một năm tính thuế (mẫu 08/UQ-QTT-TNCN).
CREATE TABLE pit_authorization (
  year        INTEGER NOT NULL CHECK (year BETWEEN 2000 AND 2100),
  employee_id INTEGER NOT NULL REFERENCES employee(id),
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  PRIMARY KEY (year, employee_id)
) STRICT, WITHOUT ROWID;

-- SQLite không đổi được ràng buộc CHECK tại chỗ nên dựng lại bảng tờ khai, giữ nguyên dữ liệu và chỉ mục.
CREATE TABLE tax_return_new (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  kind            TEXT NOT NULL CHECK (kind IN ('gtgt01', 'tndn03', 'kk05', 'qtt05')),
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

UPDATE meta SET value = '22' WHERE key = 'schema_version';
