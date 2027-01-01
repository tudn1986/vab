-- 0032: danh mục tài khoản ngân hàng (Lô 76, ADR 0010). Mỗi tài khoản ngân hàng gắn với đúng một tài khoản tiền gửi (112x) của sổ cái;
-- sổ tiền gửi (S08-DN) của tài khoản ngân hàng là sổ cái của tài khoản đó. Không dùng REFERENCES tới `account` (kiểm tra khi lưu) để
-- tệp cũ dựng lại được như các cột chiều ở 0031.
CREATE TABLE bank_account (
  id          BLOB PRIMARY KEY,
  code        TEXT NOT NULL CHECK (length(code) BETWEEN 1 AND 20),
  bank_name   TEXT NOT NULL CHECK (length(bank_name) BETWEEN 1 AND 200),
  branch      TEXT NOT NULL DEFAULT '',
  number      TEXT NOT NULL CHECK (length(number) BETWEEN 1 AND 30),
  holder      TEXT NOT NULL DEFAULT '',
  gl_account  TEXT NOT NULL CHECK (length(gl_account) BETWEEN 1 AND 20),
  note        TEXT NOT NULL DEFAULT '',
  active      INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1))
) STRICT;
CREATE UNIQUE INDEX bank_account_code ON bank_account(lower(code));
CREATE UNIQUE INDEX bank_account_gl   ON bank_account(gl_account);

UPDATE meta SET value = '32' WHERE key = 'schema_version';
