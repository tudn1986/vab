-- Lượt 4.1 đợt 4: hóa đơn công nợ đầu kỳ và đối trừ chứng từ theo nguyên tệ. Chỉ thêm cột.
ALTER TABLE opening_invoice ADD COLUMN fc_currency TEXT;
ALTER TABLE opening_invoice ADD COLUMN fc_original INTEGER;
ALTER TABLE opening_invoice ADD COLUMN fc_rate TEXT;
ALTER TABLE debt_offset ADD COLUMN fc_original INTEGER;

UPDATE meta SET value = '71' WHERE key = 'schema_version';
