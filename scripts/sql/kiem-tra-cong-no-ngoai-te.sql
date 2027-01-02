-- Danh sách cần xem trước khi dùng bản lượt 5.1 với dữ liệu cũ: công nợ ngoại tệ đã bị trừ bằng chứng từ VND
-- (câu 1, 2), nợ cũ chỉ ghi bằng đồng (câu 3), chứng từ đã ghi thiếu đối tượng (câu 4).
-- Chỉ đọc, không sửa gì. Chạy trên BẢN SAO tệp dữ liệu, ví dụ: sqlite3 -header -column ban-sao.db < kiem-tra-cong-no-ngoai-te.sql

-- 1. Đối tượng có số dư đồng và số dư nguyên tệ ngược chiều nhau (kể cả đồng đã về 0 mà nguyên tệ còn).
WITH t AS (
  SELECT l.account_id, l.object_id, l.fc_currency AS currency,
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS dong,
         SUM(CASE l.side WHEN 'D' THEN COALESCE(l.fc_original, 0) ELSE -COALESCE(l.fc_original, 0) END) AS fc
  FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id
  WHERE e.voided = 0
  GROUP BY l.account_id, l.object_id, l.fc_currency
), k AS (
  SELECT account_id, object_id, SUM(dong) AS dong FROM t GROUP BY account_id, object_id
)
SELECT a.code AS tai_khoan, COALESCE(o.code, '(chua gan)') AS doi_tuong, COALESCE(o.name, '') AS ten,
       t.currency AS loai_tien, k.dong AS du_dong_no_tru_co, t.fc AS du_nguyen_te_don_vi_nho_nhat
FROM t
JOIN k ON k.account_id = t.account_id AND k.object_id IS t.object_id
JOIN account a ON a.id = t.account_id
LEFT JOIN accounting_object o ON o.id = t.object_id
WHERE t.currency IS NOT NULL AND a.track_fx = 1 AND substr(a.code, 1, 3) NOT IN ('111', '112', '113')
  AND ((t.fc > 0 AND k.dong <= 0) OR (t.fc < 0 AND k.dong >= 0))
ORDER BY a.code, o.code, t.currency;

-- 2. Dòng ghi bằng đồng làm giảm công nợ của đối tượng đang theo dõi ngoại tệ (ứng viên phải bỏ ghi và lập lại).
SELECT e.posting_date AS ngay, COALESCE(v.voucher_no, e.voucher_no) AS so_chung_tu, a.code AS tai_khoan,
       COALESCE(o.code, '(chua gan)') AS doi_tuong, l.side AS ben, l.amount AS so_dong
FROM ledger_line l
JOIN ledger_entry e ON e.id = l.entry_id
JOIN account a ON a.id = l.account_id
LEFT JOIN accounting_object o ON o.id = l.object_id
LEFT JOIN voucher v ON v.id = e.voucher_id
WHERE l.fc_currency IS NULL AND e.voided = 0 AND e.kind NOT IN ('opening', 'fx_adjust')
  AND a.track_fx = 1 AND substr(a.code, 1, 3) NOT IN ('111', '112', '113')
  AND EXISTS (
    SELECT 1 FROM ledger_line f JOIN ledger_entry fe ON fe.id = f.entry_id
    WHERE f.account_id = l.account_id AND f.object_id IS l.object_id AND f.fc_currency IS NOT NULL
      AND f.side <> l.side AND COALESCE(f.fc_original, 0) <> 0 AND fe.voided = 0 AND fe.posting_date <= e.posting_date)
ORDER BY e.posting_date, a.code, o.code;

-- 3. Số dư chỉ ghi bằng đồng trên các tài khoản mới bật theo dõi ngoại tệ (vay, cho vay, phải thu và phải trả khác).
--    Khoản nào thực chất là ngoại tệ thì ghi lại bằng nguyên tệ TRƯỚC khi thu, trả bằng ngoại tệ, nếu không số đồng
--    và nguyên tệ sẽ lệch nhau và lần đánh giá lại sinh lãi, lỗ không có thật.
SELECT a.code AS tai_khoan, COALESCE(o.code, '(chua gan)') AS doi_tuong, COALESCE(o.name, '') AS ten,
       SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS du_dong_no_tru_co
FROM ledger_line l
JOIN ledger_entry e ON e.id = l.entry_id
JOIN account a ON a.id = l.account_id
LEFT JOIN accounting_object o ON o.id = l.object_id
WHERE e.voided = 0 AND COALESCE(l.fc_currency, '') = '' AND a.track_fx = 1
  AND (substr(a.code, 1, 4) IN ('1281', '1282', '1283', '1288', '1368', '1388', '3368', '3388', '3411', '3412', '3431', '3432')
       OR (substr(a.code, 1, 3) IN ('244', '344') AND (SELECT regime FROM accounting_settings WHERE id = 1) = 'TT99')
       OR (substr(a.code, 1, 4) = '3386' AND (SELECT regime FROM accounting_settings WHERE id = 1) = 'TT133'))
GROUP BY a.code, l.object_id
HAVING SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) <> 0
ORDER BY a.code, o.code;

-- 4. Dòng không gắn đối tượng trên tài khoản đang giữ ngoại tệ theo đối tượng (màn Chứng từ bản trước bỏ mất đối
--    tượng). Ứng viên phải bỏ ghi và lập lại có đối tượng.
SELECT e.posting_date AS ngay, COALESCE(v.voucher_no, e.voucher_no) AS so_chung_tu, a.code AS tai_khoan,
       '(chua gan)' AS doi_tuong, l.side AS ben, l.amount AS so_dong, COALESCE(l.fc_currency, '') AS loai_tien,
       COALESCE(l.fc_original, 0) AS nguyen_te_don_vi_nho_nhat
FROM ledger_line l
JOIN ledger_entry e ON e.id = l.entry_id
JOIN account a ON a.id = l.account_id
LEFT JOIN voucher v ON v.id = e.voucher_id
WHERE l.object_id IS NULL AND e.voided = 0 AND e.kind NOT IN ('opening', 'fx_adjust')
  AND COALESCE(v.source, '') <> 'object_split'
  AND a.track_fx = 1 AND substr(a.code, 1, 3) NOT IN ('111', '112', '113')
  AND EXISTS (
    SELECT 1 FROM ledger_line f JOIN ledger_entry fe ON fe.id = f.entry_id
    WHERE f.account_id = l.account_id AND f.object_id IS NOT NULL AND f.fc_currency IS NOT NULL AND fe.voided = 0)
ORDER BY e.posting_date, a.code;
