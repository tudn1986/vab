-- Lô 101i: KH04 lệnh sản xuất, SD08 chi phí dở dang đầu kỳ theo đối tượng tập hợp chi phí.
-- Lệnh sản xuất là một giá trị chiều `cost_object` (phân loại LSX) kèm danh sách thành phẩm. Chi phí gắn lệnh trên dòng chứng từ
-- và trên phiếu xuất kho nguyên vật liệu; giá thành tính theo lệnh (jobcost) và nhập kho thành phẩm theo giá thành của lệnh.
CREATE TABLE production_order (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  dim_id      BLOB NOT NULL UNIQUE,
  order_date  TEXT NOT NULL,
  due_date    TEXT NOT NULL DEFAULT '',
  status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done','cancelled')),
  note        TEXT NOT NULL DEFAULT '',
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL
);

CREATE TABLE production_order_line (
  order_id  INTEGER NOT NULL REFERENCES production_order(id),
  line_no   INTEGER NOT NULL,
  item_code TEXT NOT NULL,
  qty       TEXT NOT NULL,
  coef      TEXT NOT NULL DEFAULT '',
  warehouse TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (order_id, line_no)
);

-- Thành phẩm của một lần tính giá thành theo đối tượng (chia giá thành theo hệ số, có thể kèm phiếu nhập kho).
CREATE TABLE jobcost_output (
  run_id          INTEGER NOT NULL,
  line_no         INTEGER NOT NULL,
  code            TEXT NOT NULL,
  qty             TEXT NOT NULL,
  coef            TEXT NOT NULL,
  total           INTEGER NOT NULL,
  unit            INTEGER,
  warehouse       TEXT,
  receipt_move_id INTEGER,
  PRIMARY KEY (run_id, line_no)
);

-- Chi phí dở dang đầu kỳ chi tiết theo đối tượng (đối tượng THCP, công trình, hợp đồng) và khoản mục. Là phần chi tiết của số dư
-- đầu kỳ TK dở dang đã nhập ở Số dư ban đầu; tổng chi tiết không vượt số dư Nợ đầu kỳ của tài khoản.
CREATE TABLE opening_wip (
  dim_id   BLOB NOT NULL,
  account  TEXT NOT NULL,
  material INTEGER NOT NULL DEFAULT 0 CHECK (material >= 0),
  labor    INTEGER NOT NULL DEFAULT 0 CHECK (labor >= 0),
  machine  INTEGER NOT NULL DEFAULT 0 CHECK (machine >= 0),
  overhead INTEGER NOT NULL DEFAULT 0 CHECK (overhead >= 0),
  PRIMARY KEY (dim_id, account)
);

-- Chiều phân tích của phiếu xuất kho (vd. xuất NVL cho lệnh sản xuất), dạng JSON các id; giá vốn ghi sổ mang theo chiều này.
ALTER TABLE stock_move ADD COLUMN dims TEXT NOT NULL DEFAULT '';

UPDATE meta SET value = '47' WHERE key = 'schema_version';
