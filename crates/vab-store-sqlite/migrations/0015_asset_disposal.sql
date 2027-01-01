-- 0015: thanh lý tài sản có tiền thu và chi phí (Lô 28). Mỗi lần thanh lý có thể kèm một chứng từ bán (thu nhập 711, thuế
-- GTGT đầu ra) và một chứng từ chi phí thanh lý (811, thuế GTGT đầu vào); hủy thanh lý hủy luôn cả hai.
CREATE TABLE asset_disposal_doc (
  asset_id   INTEGER NOT NULL REFERENCES asset(id),
  role       TEXT NOT NULL CHECK (role IN ('sale', 'expense')),
  voucher_id BLOB NOT NULL REFERENCES voucher(id),
  PRIMARY KEY (asset_id, role)
) STRICT, WITHOUT ROWID;

UPDATE meta SET value = '15' WHERE key = 'schema_version';
