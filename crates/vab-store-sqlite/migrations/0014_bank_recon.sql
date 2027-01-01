-- 0014: đối chiếu ngân hàng (Lô 24). Dòng sao kê nhập vào, khớp với dòng sổ cái của tài khoản ngân hàng.
CREATE TABLE bank_stmt (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  account     TEXT NOT NULL,
  stmt_date   TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  reference   TEXT NOT NULL DEFAULT '',
  amount      INTEGER NOT NULL CHECK (amount <> 0),
  entry_no    INTEGER,
  line_no     INTEGER,
  matched_by  TEXT,
  matched_at  TEXT,
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX bank_stmt_account_date ON bank_stmt (account, stmt_date);
CREATE UNIQUE INDEX bank_stmt_match ON bank_stmt (entry_no, line_no) WHERE entry_no IS NOT NULL;

UPDATE meta SET value = '14' WHERE key = 'schema_version';
