-- 0043 (Lô 101h, phần 2): thông tin mở rộng của tài khoản (kỳ hạn trên BCTC: dài hạn, tương đương tiền). SQLite không sửa được
-- CHECK nên dựng lại bảng catalog_ext, giữ nguyên dữ liệu.
CREATE TABLE catalog_ext_new (
  kind       TEXT NOT NULL CHECK (kind IN ('object','item','warehouse','company','account','asset')),
  key        TEXT NOT NULL,
  data       TEXT NOT NULL DEFAULT '{}',
  updated_at TEXT NOT NULL,
  updated_by TEXT NOT NULL,
  PRIMARY KEY (kind, key)
) STRICT;
INSERT INTO catalog_ext_new (kind, key, data, updated_at, updated_by)
  SELECT kind, key, data, updated_at, updated_by FROM catalog_ext;
DROP TABLE catalog_ext;
ALTER TABLE catalog_ext_new RENAME TO catalog_ext;

-- M-01 (TM06, BH10, BH13, MH08, MH11): đối trừ chứng từ công nợ. Một dòng nối một chứng từ làm phát sinh nợ (hóa đơn)
-- với một chứng từ làm giảm nợ (thu, trả tiền, trả lại hàng, bù trừ) của cùng đối tượng trên cùng tài khoản. Không ghi
-- sổ, chỉ để biết hóa đơn nào đã thu, trả bao nhiêu và để tính tuổi nợ. Mã chứng từ: 'e:<mã bút toán>:D|C' cho bút
-- toán, 'i:<mã>' cho hóa đơn công nợ đầu kỳ; bút toán bị hủy hoặc hóa đơn đầu kỳ bị thay thì dòng đối trừ tự hết tác dụng.
CREATE TABLE debt_offset (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  account     TEXT NOT NULL,
  object_code TEXT NOT NULL,
  raise_ref   TEXT NOT NULL CHECK (length(raise_ref) BETWEEN 3 AND 80),
  settle_ref  TEXT NOT NULL CHECK (length(settle_ref) BETWEEN 3 AND 80),
  amount      INTEGER NOT NULL CHECK (amount > 0),
  offset_date TEXT NOT NULL,
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX debt_offset_obj ON debt_offset(account, object_code);

-- TS05: chứng từ bán, chi phí thanh lý tài sản; giữ lại cả khi hủy thanh lý để bút toán đảo cũng ra khỏi hoạt động kinh doanh trên B03.
CREATE TABLE asset_disposal_voucher (
  voucher_id BLOB PRIMARY KEY REFERENCES voucher(id)
) STRICT, WITHOUT ROWID;
INSERT INTO asset_disposal_voucher (voucher_id) SELECT voucher_id FROM asset_disposal_doc;

-- DM21: hạn thanh toán riêng của chứng từ mua, bán; chứng từ không có dòng ở đây thì tính hạn theo điều khoản thanh toán
-- của đối tượng. Chỉ dùng cho tuổi nợ theo hạn và đối trừ chứng từ, không ghi sổ.
CREATE TABLE voucher_due (
  voucher_id BLOB PRIMARY KEY REFERENCES voucher(id),
  due_date   TEXT NOT NULL
) STRICT, WITHOUT ROWID;

UPDATE meta SET value = '43' WHERE key = 'schema_version';
