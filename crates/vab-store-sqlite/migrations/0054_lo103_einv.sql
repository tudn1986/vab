-- 0054 (Lô 103): hộp hóa đơn chờ nhập giữ thêm trạng thái hóa đơn trên Cổng (tthai: 1 mới, 2 thay thế, 3 điều chỉnh,
-- 4 bị thay thế, 5 bị điều chỉnh, 6 bị hủy), loại chứng từ theo mẫu số (vat mẫu 1, sales mẫu 2, delivery mẫu 6 phiếu xuất
-- kho kiêm vận chuyển nội bộ, other), loại tiền và tỷ giá, mã số thuế người mua, hóa đơn liên quan (gốc của hóa đơn thay
-- thế, điều chỉnh). Dữ liệu cũ: loại chứng từ tính lại theo mẫu số; trạng thái, loại tiền có khi tải lại từ Cổng.
ALTER TABLE einv_inbox ADD COLUMN invoice_status TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN doc_kind       TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN currency       TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN fx_rate        TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN buyer_tax_code TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN rel_nature     TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN rel_form_no    TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN rel_series     TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN rel_number     TEXT NOT NULL DEFAULT '';
ALTER TABLE einv_inbox ADD COLUMN rel_date       TEXT NOT NULL DEFAULT '';
UPDATE einv_inbox SET doc_kind = CASE trim(form_no) WHEN '1' THEN 'vat' WHEN '2' THEN 'sales' WHEN '6' THEN 'delivery' ELSE 'other' END;
UPDATE einv_inbox SET buyer_tax_code = party_tax_code WHERE direction = 'sold';
-- MST người mua của hóa đơn mua vào đã có chi tiết JSON của Cổng (để cảnh báo hóa đơn của đơn vị khác).
UPDATE einv_inbox SET buyer_tax_code = trim(CAST(COALESCE(json_extract(detail_json, '$.nmmst'), json_extract(detail_json, '$.data.nmmst'), '') AS TEXT))
  WHERE direction = 'purchase' AND detail_json <> '' AND json_valid(detail_json);
CREATE INDEX einv_inbox_kind ON einv_inbox (direction, doc_kind, invoice_status);

UPDATE meta SET value = '54' WHERE key = 'schema_version';
