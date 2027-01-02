-- 0062: hoàn thiện Tiền, Giá thành, Kho, Mua hàng (25/12/2026). Dữ liệu cũ giữ nguyên; các cặp sao kê đã ghép chuyển sang nhóm ghép.

-- ===== Tiền =====
-- Đối chiếu ngân hàng theo nhóm: một nhóm gồm một hay nhiều dòng sao kê và một hay nhiều dòng sổ, tổng hai bên bằng nhau.
CREATE TABLE bank_match (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  account    TEXT NOT NULL,
  matched_by TEXT NOT NULL,
  matched_at TEXT NOT NULL
) STRICT;

CREATE TABLE bank_match_book (
  entry_no INTEGER NOT NULL,
  line_no  INTEGER NOT NULL,
  match_id INTEGER NOT NULL REFERENCES bank_match(id) ON DELETE CASCADE,
  PRIMARY KEY (entry_no, line_no)
) STRICT;
CREATE INDEX bank_match_book_match ON bank_match_book(match_id);

ALTER TABLE bank_stmt ADD COLUMN match_id INTEGER;
-- Loại tiền của dòng sao kê; trống là đồng tiền hạch toán. `amount` của dòng ngoại tệ tính theo đơn vị nhỏ nhất (cent).
ALTER TABLE bank_stmt ADD COLUMN currency TEXT NOT NULL DEFAULT '';
INSERT INTO bank_match (id, account, matched_by, matched_at)
  SELECT id, account, COALESCE(matched_by, created_by), COALESCE(matched_at, created_at) FROM bank_stmt WHERE entry_no IS NOT NULL;
INSERT INTO bank_match_book (entry_no, line_no, match_id) SELECT entry_no, line_no, id FROM bank_stmt WHERE entry_no IS NOT NULL;
UPDATE bank_stmt SET match_id = id WHERE entry_no IS NOT NULL;
DROP INDEX bank_stmt_match;
ALTER TABLE bank_stmt DROP COLUMN entry_no;
ALTER TABLE bank_stmt DROP COLUMN line_no;
ALTER TABLE bank_stmt DROP COLUMN matched_by;
ALTER TABLE bank_stmt DROP COLUMN matched_at;
CREATE INDEX bank_stmt_match ON bank_stmt(match_id);

-- Quy tắc gợi ý khi lập chứng từ từ dòng sao kê; quy tắc có thứ tự nhỏ hơn được xét trước.
CREATE TABLE bank_rule (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  position       INTEGER NOT NULL DEFAULT 0,
  account        TEXT NOT NULL DEFAULT '',
  direction      TEXT NOT NULL CHECK (direction IN ('in','out','any')),
  keyword        TEXT NOT NULL,
  contra_account TEXT NOT NULL,
  object_id      BLOB,
  memo           TEXT NOT NULL DEFAULT '',
  active         INTEGER NOT NULL DEFAULT 1,
  created_by     TEXT NOT NULL,
  created_at     TEXT NOT NULL
) STRICT;

-- Khế ước: thêm chiều cho vay, cách tính lãi, tài khoản lãi; lịch sử lãi suất.
ALTER TABLE loan_contract ADD COLUMN side TEXT NOT NULL DEFAULT 'borrow' CHECK (side IN ('borrow','lend'));
ALTER TABLE loan_contract ADD COLUMN day_basis INTEGER NOT NULL DEFAULT 365 CHECK (day_basis IN (360, 365));
-- first: tính ngày nhận tiền, bỏ ngày trả (số dư cuối mỗi ngày); last: bỏ ngày nhận tiền, tính ngày trả (số dư đầu mỗi ngày).
ALTER TABLE loan_contract ADD COLUMN day_rule TEXT NOT NULL DEFAULT 'first' CHECK (day_rule IN ('first','last'));
ALTER TABLE loan_contract ADD COLUMN interest_account TEXT NOT NULL DEFAULT '';
ALTER TABLE loan_contract ADD COLUMN accrual_account TEXT NOT NULL DEFAULT '';

CREATE TABLE loan_rate (
  contract_id INTEGER NOT NULL REFERENCES loan_contract(id),
  from_date   TEXT NOT NULL,
  rate        TEXT NOT NULL,
  PRIMARY KEY (contract_id, from_date)
) STRICT;

-- Lần tính lãi đã ghi sổ của một khế ước: Nợ chi phí / Có phải trả (đi vay) hoặc Nợ phải thu / Có doanh thu (cho vay).
CREATE TABLE loan_interest (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  contract_id INTEGER NOT NULL REFERENCES loan_contract(id),
  from_date   TEXT NOT NULL,
  to_date     TEXT NOT NULL,
  computed    INTEGER NOT NULL,
  amount      INTEGER NOT NULL CHECK (amount > 0),
  segments    TEXT NOT NULL,
  note        TEXT NOT NULL DEFAULT '',
  voucher_id  BLOB NOT NULL UNIQUE,
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  CHECK (from_date <= to_date)
) STRICT;
CREATE INDEX loan_interest_contract ON loan_interest(contract_id, from_date);

-- Chứng từ nhận nợ, giải ngân (draw) và trả nợ, thu nợ (settle) lập từ khế ước.
CREATE TABLE loan_voucher (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  contract_id INTEGER NOT NULL REFERENCES loan_contract(id),
  kind        TEXT NOT NULL CHECK (kind IN ('draw','settle')),
  doc_date    TEXT NOT NULL,
  principal   INTEGER NOT NULL CHECK (principal >= 0),
  accrued     INTEGER NOT NULL CHECK (accrued >= 0),
  interest    INTEGER NOT NULL CHECK (interest >= 0),
  voucher_id  BLOB NOT NULL UNIQUE,
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX loan_voucher_contract ON loan_voucher(contract_id);

-- Khoản thu, chi dự kiến nhập tay cho dự báo dòng tiền (lương, thuế, đầu tư...).
CREATE TABLE cash_plan (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  plan_date  TEXT NOT NULL,
  direction  TEXT NOT NULL CHECK (direction IN ('in','out')),
  amount     INTEGER NOT NULL CHECK (amount > 0),
  memo       TEXT NOT NULL,
  repeat     TEXT NOT NULL DEFAULT 'none' CHECK (repeat IN ('none','month','quarter')),
  until      TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;

-- ---------------------------------------------------------------------------------------------------- Giá thành
-- Phân bổ chi phí sản xuất chung chưa gắn đối tượng cho nhiều công trình, hợp đồng hoặc đối tượng tập hợp chi phí:
-- Nợ TK dở dang (mang chiều của đối tượng) / Có TK chi phí; phần định phí dưới công suất bình thường ghi thẳng giá vốn.
CREATE TABLE overhead_run (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  dim_kind      TEXT NOT NULL CHECK (dim_kind IN ('project','contract','cost_object')),
  from_date     TEXT NOT NULL,
  to_date       TEXT NOT NULL,
  basis         TEXT NOT NULL CHECK (basis IN ('material','labor','direct','revenue','manual')),
  capacity      TEXT NOT NULL DEFAULT '',
  acct_wip      TEXT NOT NULL,
  acct_idle     TEXT NOT NULL,
  memo          TEXT NOT NULL DEFAULT '',
  total         INTEGER NOT NULL CHECK (total >= 0),
  idle          INTEGER NOT NULL DEFAULT 0 CHECK (idle >= 0),
  voucher_id    BLOB NOT NULL UNIQUE,
  status        TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted','cancelled')),
  cancel_reason TEXT NOT NULL DEFAULT '',
  created_by    TEXT NOT NULL,
  created_at    TEXT NOT NULL,
  CHECK (from_date <= to_date)
) STRICT;
CREATE INDEX overhead_run_date ON overhead_run(to_date);
CREATE TABLE overhead_source (
  run_id  INTEGER NOT NULL REFERENCES overhead_run(id),
  account TEXT NOT NULL,
  amount  INTEGER NOT NULL,
  fixed   INTEGER NOT NULL DEFAULT 0 CHECK (fixed IN (0,1)),
  idle    INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (run_id, account)
) STRICT;
CREATE TABLE overhead_target (
  run_id INTEGER NOT NULL REFERENCES overhead_run(id),
  dim_id BLOB NOT NULL REFERENCES dimension_value(id),
  weight INTEGER NOT NULL,
  amount INTEGER NOT NULL,
  PRIMARY KEY (run_id, dim_id)
) STRICT;
CREATE INDEX overhead_target_dim ON overhead_target(dim_id);

-- Quy trình nhiều công đoạn: mỗi công đoạn tập hợp chi phí theo một đối tượng (chiều cost_object) và làm ra một bán thành phẩm.
CREATE TABLE stage_route (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  code       TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK (length(code) BETWEEN 1 AND 20),
  name       TEXT NOT NULL,
  note       TEXT NOT NULL DEFAULT '',
  active     INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;
CREATE TABLE stage_step (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  route_id    INTEGER NOT NULL REFERENCES stage_route(id),
  seq         INTEGER NOT NULL,
  name        TEXT NOT NULL,
  dim_id      BLOB NOT NULL UNIQUE REFERENCES dimension_value(id),
  item        TEXT NOT NULL DEFAULT '',
  -- start: vật liệu bỏ vào từ đầu công đoạn; along: bỏ dần theo mức độ hoàn thành.
  material_at TEXT NOT NULL DEFAULT 'start' CHECK (material_at IN ('start','along')),
  UNIQUE (route_id, seq)
) STRICT;
CREATE TABLE stage_run (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  route_id      INTEGER NOT NULL REFERENCES stage_route(id),
  month         TEXT NOT NULL,
  to_date       TEXT NOT NULL,
  acct_wip      TEXT NOT NULL,
  acct_finished TEXT NOT NULL,
  memo          TEXT NOT NULL DEFAULT '',
  voucher_id    BLOB,
  status        TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted','cancelled')),
  cancel_reason TEXT NOT NULL DEFAULT '',
  created_by    TEXT NOT NULL,
  created_at    TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX stage_run_month ON stage_run(route_id, month) WHERE status = 'posted';
CREATE TABLE stage_run_step (
  run_id          INTEGER NOT NULL REFERENCES stage_run(id),
  step_id         INTEGER NOT NULL REFERENCES stage_step(id),
  completed       TEXT NOT NULL,
  wip_qty         TEXT NOT NULL,
  wip_percent     TEXT NOT NULL,
  wip_method      TEXT NOT NULL CHECK (wip_method IN ('equivalent','material','manual','none')),
  stocked_qty     TEXT NOT NULL,
  item            TEXT NOT NULL DEFAULT '',
  warehouse       TEXT NOT NULL DEFAULT '',
  receipt_move_id INTEGER,
  PRIMARY KEY (run_id, step_id)
) STRICT;
-- Chi phí của mỗi công đoạn theo công đoạn phát sinh (origin) và khoản mục, để giá thành sản phẩm cuối vẫn đọc được theo khoản
-- mục ban đầu mà không phải hoàn nguyên.
CREATE TABLE stage_run_cost (
  run_id    INTEGER NOT NULL REFERENCES stage_run(id),
  step_id   INTEGER NOT NULL REFERENCES stage_step(id),
  origin_id INTEGER NOT NULL REFERENCES stage_step(id),
  element   TEXT NOT NULL CHECK (element IN ('material','labor','machine','overhead')),
  opening   INTEGER NOT NULL,
  added     INTEGER NOT NULL,
  wip       INTEGER NOT NULL,
  stocked   INTEGER NOT NULL,
  moved     INTEGER NOT NULL,
  PRIMARY KEY (run_id, step_id, origin_id, element)
) STRICT;
-- Số kết chuyển từng TK chi phí của mỗi công đoạn vào TK dở dang.
CREATE TABLE stage_run_line (
  run_id  INTEGER NOT NULL REFERENCES stage_run(id),
  step_id INTEGER NOT NULL REFERENCES stage_step(id),
  account TEXT NOT NULL,
  amount  INTEGER NOT NULL,
  PRIMARY KEY (run_id, step_id, account)
) STRICT;

-- ===== Kho =====
-- Chuyển kho hai bước: phiếu chuyển đi đưa hàng vào kho trung chuyển và ghi kho nhận cuối; mỗi lần kho nhận xác nhận là một phiếu
-- riêng nối về phiếu chuyển đi. Bút toán như chuyển kho thường.
ALTER TABLE stock_doc ADD COLUMN final_warehouse_id BLOB REFERENCES warehouse(id);
ALTER TABLE stock_doc ADD COLUMN source_id INTEGER REFERENCES stock_doc(id);
CREATE INDEX stock_doc_source ON stock_doc (source_id) WHERE source_id IS NOT NULL;
CREATE TABLE stock_transit_line (
  doc_id      INTEGER NOT NULL REFERENCES stock_doc(id),
  source_line INTEGER NOT NULL,
  qty         TEXT NOT NULL,
  PRIMARY KEY (doc_id, source_line)
) STRICT;
INSERT INTO stock_reason (code, kind, name, account, hint, sort) VALUES
 ('CK_DI','transfer','Chuyển đi, chờ kho nhận xác nhận','','Hàng nằm ở kho trung chuyển đến khi kho nhận xác nhận ở thẻ Hàng đang chuyển kho',40),
 ('CK_DEN','transfer','Nhận hàng đang chuyển kho','','VAB lập khi xác nhận ở thẻ Hàng đang chuyển kho',50),
 ('XK_DD','issue','Thiếu hụt khi chuyển kho, chờ xử lý','1381','VAB lập khi xác nhận nhận thiếu; tìm ra nguyên nhân thì kết chuyển 1388, 334 hoặc 632',125);
-- Hàng của người khác đơn vị đang giữ: giữ hộ, nhận gia công, nhận bán hộ. Không phải tài sản của đơn vị nên không ghi sổ cái.
CREATE TABLE custody_doc (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  kind          TEXT NOT NULL CHECK (kind IN ('in','out')),
  purpose       TEXT NOT NULL CHECK (purpose IN ('keep','process','consign')),
  doc_no        TEXT NOT NULL,
  doc_date      TEXT NOT NULL,
  partner_id    BLOB NOT NULL REFERENCES accounting_object(id),
  person        TEXT NOT NULL DEFAULT '',
  contract      TEXT NOT NULL DEFAULT '',
  place         TEXT NOT NULL DEFAULT '',
  memo          TEXT NOT NULL DEFAULT '',
  status        TEXT NOT NULL CHECK (status IN ('posted','cancelled')),
  version       INTEGER NOT NULL DEFAULT 1,
  request_id    TEXT,
  created_by    BLOB NOT NULL REFERENCES app_user(id),
  created_at    TEXT NOT NULL,
  cancelled_at  TEXT,
  cancel_reason TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE UNIQUE INDEX custody_doc_no ON custody_doc (kind, doc_no) WHERE status <> 'cancelled';
CREATE UNIQUE INDEX custody_doc_request ON custody_doc (created_by, request_id) WHERE request_id IS NOT NULL;
CREATE INDEX custody_doc_date ON custody_doc (doc_date, id);
CREATE TABLE custody_line (
  doc_id   INTEGER NOT NULL REFERENCES custody_doc(id),
  line_no  INTEGER NOT NULL,
  item     TEXT NOT NULL DEFAULT '',
  name     TEXT NOT NULL,
  unit     TEXT NOT NULL DEFAULT '',
  lot_no   TEXT NOT NULL DEFAULT '',
  expiry   TEXT,
  qty      TEXT NOT NULL,
  value    INTEGER NOT NULL DEFAULT 0,
  disposal TEXT NOT NULL DEFAULT '',
  note     TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (doc_id, line_no)
) STRICT;
INSERT OR IGNORE INTO number_rule (id, code, name, pattern, reset, start_value, active) VALUES
 (randomblob(16), 'GN', 'Phiếu nhận hàng giữ hộ', 'GN{yyyy}-{seq:5}', 'year', 1, 1),
 (randomblob(16), 'GX', 'Phiếu xuất hàng giữ hộ', 'GX{yyyy}-{seq:5}', 'year', 1, 1);

-- ===== Mua hàng =====
-- Chi phí mua hàng bằng ngoại tệ; `origin_id` là chứng từ mua nhập khẩu mà khoản phí trước thông quan đi theo.
ALTER TABLE purchase_cost ADD COLUMN currency TEXT NOT NULL DEFAULT '';
ALTER TABLE purchase_cost ADD COLUMN original INTEGER;
ALTER TABLE purchase_cost ADD COLUMN origin_id BLOB REFERENCES voucher(id);
CREATE INDEX purchase_cost_origin ON purchase_cost (origin_id) WHERE origin_id IS NOT NULL;
-- Nhận hóa đơn sau cho chứng từ ngoại tệ: loại tiền, tỷ giá trên hóa đơn, tiền thuế nguyên tệ.
ALTER TABLE invoice_receipt ADD COLUMN currency TEXT NOT NULL DEFAULT '';
ALTER TABLE invoice_receipt ADD COLUMN exchange_rate TEXT NOT NULL DEFAULT '';
ALTER TABLE invoice_receipt ADD COLUMN vat_original INTEGER;

UPDATE meta SET value = '62' WHERE key = 'schema_version';
