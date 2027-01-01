-- 0042 (Lô 101h): sổ ghi các lần gộp đối tượng và gộp mặt hàng. Lịch sử không bị viết lại: số dư được chuyển bằng
-- chứng từ (đối tượng) hoặc phiếu chuyển kho (mặt hàng), mã cũ ngừng theo dõi. Không dùng REFERENCES để tệp cũ dựng lại
-- được như 0041.
CREATE TABLE catalog_merge (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  kind       TEXT NOT NULL CHECK (kind IN ('object','item')),
  from_code  TEXT NOT NULL,
  into_code  TEXT NOT NULL,
  merge_date TEXT NOT NULL,
  reason     TEXT NOT NULL DEFAULT '',
  vouchers   TEXT NOT NULL DEFAULT '[]',
  moved      INTEGER NOT NULL DEFAULT 0,
  merged_by  TEXT NOT NULL,
  merged_at  TEXT NOT NULL
) STRICT;
CREATE INDEX catalog_merge_kind ON catalog_merge(kind, from_code);

-- M-02: lần gửi lại phiếu xuất / chuyển kho cùng khóa thì trả lại phiếu đã ghi, không ghi thêm.
CREATE TABLE slip_request (
  username   TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('issue','transfer')),
  request_id TEXT NOT NULL,
  move_ids   TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (username, kind, request_id)
) STRICT;

-- MH03, BH04: chiết khấu trên dòng, loại tiền của chứng từ, và nội dung đã nhập để sửa chứng từ sau khi ghi.
ALTER TABLE trade_line ADD COLUMN discount INTEGER NOT NULL DEFAULT 0;
ALTER TABLE trade_doc ADD COLUMN currency TEXT NOT NULL DEFAULT '';
CREATE TABLE trade_input (
  voucher_id BLOB PRIMARY KEY,
  input      TEXT NOT NULL
) STRICT;

-- TS01: ghi tăng tài sản từ thẻ.
CREATE TABLE asset_increase (
  asset_id       INTEGER PRIMARY KEY,
  voucher_id     BLOB NOT NULL,
  date           TEXT NOT NULL,
  source_account TEXT NOT NULL,
  object_code    TEXT NOT NULL DEFAULT '',
  amount         INTEGER NOT NULL,
  created_by     TEXT NOT NULL,
  created_at     TEXT NOT NULL
) STRICT;

-- TS02: khấu hao theo ngày: số khấu hao của tháng đầu (một phần tháng).
ALTER TABLE asset ADD COLUMN lead INTEGER NOT NULL DEFAULT 0;

UPDATE meta SET value = '42' WHERE key = 'schema_version';
