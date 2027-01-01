-- Lượt 7.2: đánh giá lại ngoại tệ thành phiếu (danh sách, lập, sửa, ghi sổ, bỏ ghi), tỷ giá đánh giá lại tách khỏi tỷ giá
-- chứng từ, phần không đánh giá lại, và lưu toàn bộ dòng của mỗi lần ghi. Không đổi ledger_entry, ledger_line,
-- exchange_rate. Tiền là INTEGER, tỷ giá là TEXT (ADR 0003).

-- Tỷ giá đánh giá lại dùng chung theo ngày.
CREATE TABLE fx_closing_rate (
  id           INTEGER PRIMARY KEY,
  currency     TEXT NOT NULL REFERENCES currency(code),
  rate_date    TEXT NOT NULL,
  account_id   BLOB REFERENCES account(id),  -- NULL: tỷ giá chung của loại tiền
  kind         TEXT NOT NULL DEFAULT 'avg' CHECK (kind IN ('avg','buy','sell')),
  buy          TEXT,
  sell         TEXT,
  rate         TEXT NOT NULL,
  source       TEXT NOT NULL DEFAULT '',
  carried_from TEXT,
  updated_by   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX fx_closing_rate_key ON fx_closing_rate (currency, rate_date, COALESCE(account_id, x''));

-- Phiếu đánh giá lại: sửa được khi chưa ghi sổ.
CREATE TABLE fx_reval_doc (
  id          BLOB PRIMARY KEY,
  doc_no      TEXT NOT NULL UNIQUE,
  reval_date  TEXT NOT NULL,
  memo        TEXT NOT NULL DEFAULT '',
  status      TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','posted')),
  ever_posted INTEGER NOT NULL DEFAULT 0 CHECK (ever_posted IN (0,1)),
  skip_reason TEXT NOT NULL DEFAULT '',
  version     INTEGER NOT NULL DEFAULT 1,
  created_by  BLOB NOT NULL REFERENCES app_user(id),
  created_at  TEXT NOT NULL,
  updated_by  BLOB NOT NULL REFERENCES app_user(id),
  updated_at  TEXT NOT NULL
) STRICT;
CREATE INDEX fx_reval_doc_date ON fx_reval_doc (reval_date);

-- Lưới tỷ giá của phiếu.
CREATE TABLE fx_reval_rate (
  doc_id       BLOB NOT NULL REFERENCES fx_reval_doc(id) ON DELETE CASCADE,
  line_no      INTEGER NOT NULL,
  currency     TEXT NOT NULL REFERENCES currency(code),
  account_id   BLOB REFERENCES account(id),
  picked       INTEGER NOT NULL DEFAULT 1 CHECK (picked IN (0,1)),
  kind         TEXT NOT NULL CHECK (kind IN ('avg','buy','sell')),
  buy          TEXT,
  sell         TEXT,
  rate         TEXT,                         -- NULL: còn thiếu, chỉ có ở phiếu chưa ghi
  source       TEXT NOT NULL DEFAULT '',
  carried_from TEXT,
  manual       INTEGER NOT NULL DEFAULT 0 CHECK (manual IN (0,1)),  -- người lập đã sửa: giữ khi nạp lại tỷ giá
  PRIMARY KEY (doc_id, line_no)
) STRICT;

-- Khoản bị bỏ chọn. Không có dòng nghĩa là được chọn.
CREATE TABLE fx_reval_skip (
  doc_id     BLOB NOT NULL REFERENCES fx_reval_doc(id) ON DELETE CASCADE,
  account_id BLOB NOT NULL REFERENCES account(id),
  object_id  BLOB REFERENCES accounting_object(id),
  currency   TEXT NOT NULL REFERENCES currency(code)
) STRICT;
CREATE UNIQUE INDEX fx_reval_skip_key ON fx_reval_skip (doc_id, account_id, COALESCE(object_id, x''), currency);

-- Mỗi lần ghi sổ của phiếu. Còn hiệu lực hay không đọc từ ledger_entry.voided.
CREATE TABLE fx_reval_run (
  id         BLOB PRIMARY KEY,
  doc_id     BLOB NOT NULL REFERENCES fx_reval_doc(id),
  entry_id   BLOB NOT NULL UNIQUE REFERENCES ledger_entry(id),
  reval_date TEXT NOT NULL,
  mode       TEXT NOT NULL CHECK (mode IN ('net','direct')),
  plan_hash  TEXT NOT NULL,
  gain       INTEGER NOT NULL CHECK (gain >= 0),
  loss       INTEGER NOT NULL CHECK (loss >= 0),
  created_by BLOB NOT NULL REFERENCES app_user(id),
  created_at TEXT NOT NULL
) STRICT;
CREATE INDEX fx_reval_run_doc ON fx_reval_run (doc_id);

CREATE TABLE fx_reval_line (
  run_id      BLOB NOT NULL REFERENCES fx_reval_run(id),
  line_no     INTEGER NOT NULL,
  account_id  BLOB NOT NULL REFERENCES account(id),
  object_id   BLOB REFERENCES accounting_object(id),
  currency    TEXT NOT NULL REFERENCES currency(code),
  item_class  TEXT NOT NULL CHECK (item_class IN ('cash','receivable','payable')),
  handling    TEXT NOT NULL CHECK (handling IN ('adjust','match','residue','advance','excluded','skipped')),
  fc_net      INTEGER NOT NULL,
  fc_excluded INTEGER NOT NULL DEFAULT 0,
  conv_before INTEGER NOT NULL,
  rate        TEXT,
  rate_source TEXT NOT NULL DEFAULT '',
  conv_after  INTEGER NOT NULL,              -- dòng không chọn: bằng conv_before
  diff        INTEGER NOT NULL,
  skipped_diff INTEGER NOT NULL DEFAULT 0,  -- dòng không chọn: chênh lệch đã để lại, để xem lại
  PRIMARY KEY (run_id, line_no),
  CHECK (diff = conv_after - conv_before)
) STRICT;

-- Phần không đánh giá lại (nợ phải thu đã trích dự phòng): nguyên tệ và số đồng giữ nguyên, từ ngày đến ngày.
CREATE TABLE fx_reval_exclusion (
  id          INTEGER PRIMARY KEY,
  account_id  BLOB NOT NULL REFERENCES account(id),
  object_id   BLOB REFERENCES accounting_object(id),
  currency    TEXT NOT NULL REFERENCES currency(code),
  fc_excluded INTEGER NOT NULL CHECK (fc_excluded > 0),
  conv_kept   INTEGER NOT NULL CHECK (conv_kept >= 0),
  from_date   TEXT NOT NULL,
  to_date     TEXT,
  reason      TEXT NOT NULL CHECK (length(reason) > 0),
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  CHECK (to_date IS NULL OR to_date >= from_date)
) STRICT;

CREATE TRIGGER fx_reval_run_append_u BEFORE UPDATE ON fx_reval_run BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
CREATE TRIGGER fx_reval_run_append_d BEFORE DELETE ON fx_reval_run BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
CREATE TRIGGER fx_reval_line_append_u BEFORE UPDATE OF account_id, currency, item_class, handling, fc_net, fc_excluded,
  conv_before, rate, rate_source, conv_after, diff, skipped_diff ON fx_reval_line
BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
CREATE TRIGGER fx_reval_line_append_d BEFORE DELETE ON fx_reval_line BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;

CREATE TRIGGER fx_reval_rate_lock_i BEFORE INSERT ON fx_reval_rate
WHEN EXISTS (SELECT 1 FROM fx_reval_doc WHERE id = NEW.doc_id AND status = 'posted')
BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
CREATE TRIGGER fx_reval_rate_lock_u BEFORE UPDATE ON fx_reval_rate
WHEN EXISTS (SELECT 1 FROM fx_reval_doc WHERE id = OLD.doc_id AND status = 'posted')
BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
CREATE TRIGGER fx_reval_rate_lock_d BEFORE DELETE ON fx_reval_rate
WHEN EXISTS (SELECT 1 FROM fx_reval_doc WHERE id = OLD.doc_id AND status = 'posted')
BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
CREATE TRIGGER fx_reval_skip_lock_i BEFORE INSERT ON fx_reval_skip
WHEN EXISTS (SELECT 1 FROM fx_reval_doc WHERE id = NEW.doc_id AND status = 'posted')
BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
CREATE TRIGGER fx_reval_skip_lock_d BEFORE DELETE ON fx_reval_skip
WHEN EXISTS (SELECT 1 FROM fx_reval_doc WHERE id = OLD.doc_id AND status = 'posted')
BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;
-- Phiếu từng ghi sổ phải giữ số: không xóa được.
CREATE TRIGGER fx_reval_doc_keep BEFORE DELETE ON fx_reval_doc WHEN OLD.ever_posted = 1
BEGIN SELECT RAISE(ABORT, 'fx_reval_locked'); END;

ALTER TABLE accounting_settings ADD COLUMN fx_reval_mode TEXT NOT NULL DEFAULT 'net' CHECK (fx_reval_mode IN ('net','direct'));

INSERT OR IGNORE INTO number_rule (id, code, name, pattern, reset, start_value, active) VALUES
 (randomblob(16), 'DG', 'Phiếu đánh giá lại ngoại tệ', 'DG{yyyy}-{seq:5}', 'year', 1, 1);

UPDATE meta SET value = '73' WHERE key = 'schema_version';
