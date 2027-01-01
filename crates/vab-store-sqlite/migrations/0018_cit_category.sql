-- 0018: khoản điều chỉnh thuế TNDN xếp vào chỉ tiêu của tờ khai quyết toán 03/TNDN (B2..B7 tăng; B9..B12, B12a giảm;
-- C2 thu nhập miễn thuế). Khoản cũ: tăng → B4 (chi không được trừ), giảm → C2 (thu nhập miễn thuế), đúng cách
-- trước đây được mô tả; số thu nhập tính thuế không đổi.
ALTER TABLE cit_adjustment ADD COLUMN category TEXT NOT NULL DEFAULT '';
UPDATE cit_adjustment SET category = CASE direction WHEN 'add' THEN 'B4' ELSE 'C2' END;

UPDATE meta SET value = '18' WHERE key = 'schema_version';
