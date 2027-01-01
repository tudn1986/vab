-- NT-02: tài khoản chi tiết của vay, cho vay, phải thu và phải trả khác theo dõi được nguyên tệ, kể cả tài khoản người
-- dùng mở dưới chúng. Chỉ đổi thông số tài khoản, không đụng bút toán đã ghi.
UPDATE account SET track_fx = 1
 WHERE track_fx = 0
   AND (SELECT regime FROM accounting_settings WHERE id = 1) IN ('TT99', 'TT133')
   AND (substr(code, 1, 4) IN ('1281','1282','1283','1288','1368','1388',
                               '3368','3388','3411','3412','3431','3432')
        OR (substr(code, 1, 3) IN ('244','344')
            AND (SELECT regime FROM accounting_settings WHERE id = 1) = 'TT99')
        OR (substr(code, 1, 4) = '3386'
            AND (SELECT regime FROM accounting_settings WHERE id = 1) = 'TT133'));

-- NT-14: vế tiền của chứng từ ngoại tệ thu, trả bằng đồng.
ALTER TABLE voucher ADD COLUMN cash_functional INTEGER NOT NULL DEFAULT 0 CHECK (cash_functional IN (0,1));

UPDATE meta SET value = '69' WHERE key = 'schema_version';
