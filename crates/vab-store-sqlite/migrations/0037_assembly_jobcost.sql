-- 0037: phiếu lắp ráp / tháo dỡ kho và giá thành theo công trình/vụ việc/hợp đồng (Lô 82, dòng 78). DRAFT chờ KTT.
-- Lắp ráp: nhiều linh kiện xuất kho (Nợ TK trung gian, thường 154, khi tính giá vốn) → một thành phẩm nhập kho theo tổng giá vốn
-- linh kiện cộng chi phí lắp ráp. Tháo dỡ: một mặt hàng xuất kho → nhiều thành phần nhập kho theo tỷ trọng phân bổ.
-- Giá vốn linh kiện chỉ có sau lần tính giá vốn kho, nên phiếu có hai bước: lập (xuất kho, chưa có giá) rồi hoàn tất (nhập kho).
-- Giá thành theo đối tượng: kết chuyển chi phí 621/622/623/627 gắn chiều công trình/vụ việc hoặc hợp đồng vào TK dở dang theo từng đối tượng.
-- Không dùng REFERENCES tới voucher / account / stock_item / dimension_value (kiểm tra khi lưu) để tệp cũ dựng lại được như 0031..0036.
CREATE TABLE assembly (
  id                    INTEGER PRIMARY KEY,
  kind                  TEXT NOT NULL CHECK (kind IN ('assemble','disassemble')),
  year                  INTEGER NOT NULL,
  seq                   INTEGER NOT NULL CHECK (seq >= 1),
  doc_no                TEXT NOT NULL UNIQUE,
  doc_date              TEXT NOT NULL,
  status                TEXT NOT NULL CHECK (status IN ('open','completed','cancelled')),
  transit_account       TEXT NOT NULL,
  extra_cost            INTEGER NOT NULL DEFAULT 0 CHECK (extra_cost >= 0),
  extra_account         TEXT NOT NULL DEFAULT '',
  extra_object          TEXT NOT NULL DEFAULT '',
  memo                  TEXT NOT NULL DEFAULT '',
  total_cost            INTEGER,
  completed_date        TEXT,
  completion_voucher_id BLOB,
  cancel_reason         TEXT NOT NULL DEFAULT '',
  created_by            TEXT NOT NULL,
  created_at            TEXT NOT NULL,
  completed_by          TEXT,
  completed_at          TEXT,
  UNIQUE (kind, year, seq)
) STRICT;
CREATE INDEX assembly_date ON assembly (doc_date);

CREATE TABLE assembly_line (
  assembly_id  INTEGER NOT NULL,
  line_no      INTEGER NOT NULL CHECK (line_no >= 1),
  role         TEXT NOT NULL CHECK (role IN ('input','output')),
  item_id      BLOB NOT NULL,
  warehouse_id BLOB NOT NULL,
  qty          TEXT NOT NULL,
  weight       TEXT NOT NULL DEFAULT '',
  amount       INTEGER,
  move_id      INTEGER,
  PRIMARY KEY (assembly_id, line_no)
) STRICT;
CREATE UNIQUE INDEX assembly_line_move ON assembly_line (move_id) WHERE move_id IS NOT NULL;

CREATE TABLE jobcost_run (
  id            INTEGER PRIMARY KEY,
  dim_kind      TEXT NOT NULL CHECK (dim_kind IN ('project','contract')),
  dim_id        BLOB NOT NULL,
  to_date       TEXT NOT NULL,
  acct_wip      TEXT NOT NULL,
  acct_finished TEXT NOT NULL,
  wip_balance   INTEGER NOT NULL,
  pool          INTEGER NOT NULL,
  wip_close     INTEGER NOT NULL CHECK (wip_close >= 0),
  finished      INTEGER NOT NULL CHECK (finished >= 0),
  qty           TEXT NOT NULL DEFAULT '',
  unit_cost     INTEGER,
  memo          TEXT NOT NULL DEFAULT '',
  voucher_id    BLOB,
  status        TEXT NOT NULL CHECK (status IN ('posted','cancelled')),
  cancel_reason TEXT NOT NULL DEFAULT '',
  created_by    TEXT NOT NULL,
  created_at    TEXT NOT NULL
) STRICT;
CREATE INDEX jobcost_run_dim ON jobcost_run (dim_id, to_date);

CREATE TABLE jobcost_line (
  run_id  INTEGER NOT NULL,
  account TEXT NOT NULL,
  amount  INTEGER NOT NULL,
  PRIMARY KEY (run_id, account)
) STRICT, WITHOUT ROWID;

UPDATE meta SET value = '37' WHERE key = 'schema_version';
