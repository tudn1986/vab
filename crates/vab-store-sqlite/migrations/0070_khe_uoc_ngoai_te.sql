-- Lượt 4.1 đợt 3: khế ước vay theo nguyên tệ. Chỉ thêm cột; khế ước cũ giữ currency rỗng (đồng).
ALTER TABLE loan_contract ADD COLUMN currency TEXT NOT NULL DEFAULT '';
ALTER TABLE loan_contract ADD COLUMN amount_fc INTEGER;
ALTER TABLE loan_installment ADD COLUMN principal_fc INTEGER;
ALTER TABLE loan_voucher ADD COLUMN principal_fc INTEGER;
ALTER TABLE loan_voucher ADD COLUMN accrued_fc INTEGER;
ALTER TABLE loan_voucher ADD COLUMN interest_fc INTEGER;
ALTER TABLE loan_voucher ADD COLUMN rate TEXT;
ALTER TABLE loan_interest ADD COLUMN amount_fc INTEGER;
ALTER TABLE loan_interest ADD COLUMN rate_fx TEXT;

UPDATE meta SET value = '70' WHERE key = 'schema_version';
