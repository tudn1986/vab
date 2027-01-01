-- 0029: người ký báo cáo (Lô 56): địa danh lập, người lập biểu, kế toán trưởng, chức danh và tên người đại diện.
-- Một dòng duy nhất (id = 1); để trống thì bản in vẫn có khối chữ ký với chỗ ký trống. Chỉ phục vụ bản in, không dùng để phân quyền.
CREATE TABLE report_signers (
  id                    INTEGER PRIMARY KEY CHECK (id = 1),
  place                 TEXT NOT NULL,
  preparer_name         TEXT NOT NULL,
  chief_accountant_name TEXT NOT NULL,
  director_title        TEXT NOT NULL,
  director_name         TEXT NOT NULL,
  updated_by            TEXT NOT NULL,
  updated_at            TEXT NOT NULL
) STRICT;

INSERT INTO report_signers (id, place, preparer_name, chief_accountant_name, director_title, director_name, updated_by, updated_at)
VALUES (1, '', '', '', 'Giám đốc', '', '', '');

UPDATE meta SET value = '29' WHERE key = 'schema_version';
