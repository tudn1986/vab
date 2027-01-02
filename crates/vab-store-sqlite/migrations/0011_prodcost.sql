-- 0011: giá thành sản xuất (roadmap 0.7). Mỗi tháng một lần tính giá thành sản phẩm hoàn thành (giản đơn hoặc hệ số):
-- kết chuyển chi phí 621/622/623/627 vào TK dở dang, rồi chuyển phần hoàn thành sang TK thành phẩm.
CREATE TABLE prodcost_run (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  month         TEXT NOT NULL,
  from_date     TEXT NOT NULL,
  to_date       TEXT NOT NULL,
  acct_wip      TEXT NOT NULL,
  acct_finished TEXT NOT NULL,
  wip_balance   INTEGER NOT NULL,
  pool          INTEGER NOT NULL,
  wip_close     INTEGER NOT NULL,
  finished      INTEGER NOT NULL,
  voucher_id    BLOB,
  status        TEXT NOT NULL CHECK (status IN ('posted','cancelled')),
  created_by    TEXT NOT NULL,
  created_at    TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX prodcost_run_live ON prodcost_run (month) WHERE status = 'posted';

CREATE TABLE prodcost_line (
  run_id  INTEGER NOT NULL REFERENCES prodcost_run(id),
  account TEXT NOT NULL,
  amount  INTEGER NOT NULL,
  PRIMARY KEY (run_id, account)
) STRICT, WITHOUT ROWID;

CREATE TABLE prodcost_output (
  run_id INTEGER NOT NULL REFERENCES prodcost_run(id),
  code   TEXT NOT NULL,
  qty    TEXT NOT NULL,
  coef   TEXT NOT NULL,
  total  INTEGER NOT NULL,
  unit   INTEGER NOT NULL,
  PRIMARY KEY (run_id, code)
) STRICT;

UPDATE meta SET value = '11' WHERE key = 'schema_version';
