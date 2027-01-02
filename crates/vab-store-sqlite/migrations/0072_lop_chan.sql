-- Lớp chặn cuối của sổ cái (PGV-22, VAB-DATA-005): cơ sở dữ liệu tự từ chối bút toán lệch và mọi ghi vào kỳ đã khóa,
-- kể cả khi mã ứng dụng quên kiểm. Trước tệp này, mã đã đếm bút toán lệch và dừng nâng cấp nếu có.
--
-- SQLite không có trigger chạy lúc kết thúc giao dịch nên mỗi bút toán có cờ `sealed`: ghi đủ dòng rồi đóng; chỉ đóng
-- được khi Nợ bằng Có và có ít nhất hai dòng; đã đóng thì không thêm được dòng.
--
-- Kỳ đóng với một ngày khi kỳ chứa ngày đó đã khóa, năm đã khóa, hoặc ngày đó không sau ngày khóa sổ nằm giữa kỳ
-- (`catalog_ext`, loại `company`, khóa `lock_date`; cùng quy tắc với `Period::is_locked_on`).

ALTER TABLE ledger_entry ADD COLUMN sealed INTEGER NOT NULL DEFAULT 0 CHECK (sealed IN (0,1));

DROP TRIGGER ledger_entry_append_only_u;

UPDATE ledger_entry SET sealed = 1
 WHERE id IN (SELECT entry_id FROM ledger_line GROUP BY entry_id
              HAVING COUNT(*) >= 2 AND SUM(CASE side WHEN 'D' THEN amount ELSE -amount END) = 0);

-- ledger_entry: chỉ được đổi đúng một trong hai: `voided` 0 -> 1, hoặc `sealed` 0 -> 1.
CREATE TRIGGER ledger_entry_append_only_u BEFORE UPDATE ON ledger_entry
WHEN NOT (
  ((OLD.voided = 0 AND NEW.voided = 1 AND NEW.sealed = OLD.sealed)
    OR (OLD.sealed = 0 AND NEW.sealed = 1 AND NEW.voided = OLD.voided))
  AND NEW.id = OLD.id AND NEW.entry_no = OLD.entry_no AND NEW.kind = OLD.kind
  AND NEW.voucher_id IS OLD.voucher_id AND NEW.voucher_no IS OLD.voucher_no
  AND NEW.period_id = OLD.period_id AND NEW.posting_date = OLD.posting_date
  AND NEW.source = OLD.source AND NEW.source_key = OLD.source_key
  AND NEW.reverses IS OLD.reverses AND NEW.reason = OLD.reason
  AND NEW.posted_by = OLD.posted_by AND NEW.posted_at = OLD.posted_at
)
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END;

CREATE TRIGGER ledger_entry_seal_i BEFORE INSERT ON ledger_entry
WHEN NEW.sealed <> 0
BEGIN SELECT RAISE(ABORT, 'ledger_unbalanced'); END;

CREATE TRIGGER ledger_entry_seal_u BEFORE UPDATE OF sealed ON ledger_entry
WHEN NEW.sealed = 1 AND OLD.sealed = 0
  AND (SELECT COUNT(*) < 2 OR COALESCE(SUM(CASE side WHEN 'D' THEN amount ELSE -amount END), 0) <> 0
         FROM ledger_line WHERE entry_id = NEW.id)
BEGIN SELECT RAISE(ABORT, 'ledger_unbalanced'); END;

CREATE TRIGGER ledger_line_sealed_i BEFORE INSERT ON ledger_line
WHEN EXISTS (SELECT 1 FROM ledger_entry WHERE id = NEW.entry_id AND sealed = 1)
BEGIN SELECT RAISE(ABORT, 'ledger_unbalanced'); END;

CREATE TRIGGER ledger_entry_period_i BEFORE INSERT ON ledger_entry
WHEN EXISTS (
  SELECT 1 FROM period p JOIN fiscal_year y ON y.id = p.fiscal_year_id
   WHERE (p.id = NEW.period_id AND (p.locked = 1 OR y.closed = 1))
      OR (NEW.posting_date BETWEEN p.start_date AND p.end_date
          AND (p.locked = 1 OR y.closed = 1
               OR NEW.posting_date <= (SELECT json_extract(x.data, '$.date') FROM catalog_ext x
                    WHERE x.kind = 'company' AND x.key = 'lock_date'
                      AND json_extract(x.data, '$.date') BETWEEN p.start_date AND p.end_date)))
)
BEGIN SELECT RAISE(ABORT, 'period_closed'); END;

CREATE TRIGGER ledger_entry_period_void BEFORE UPDATE OF voided ON ledger_entry
WHEN NEW.voided <> OLD.voided AND EXISTS (
  SELECT 1 FROM period p JOIN fiscal_year y ON y.id = p.fiscal_year_id
   WHERE (p.id = OLD.period_id AND (p.locked = 1 OR y.closed = 1))
      OR (OLD.posting_date BETWEEN p.start_date AND p.end_date
          AND (p.locked = 1 OR y.closed = 1
               OR OLD.posting_date <= (SELECT json_extract(x.data, '$.date') FROM catalog_ext x
                    WHERE x.kind = 'company' AND x.key = 'lock_date'
                      AND json_extract(x.data, '$.date') BETWEEN p.start_date AND p.end_date)))
)
BEGIN SELECT RAISE(ABORT, 'period_closed'); END;

CREATE TRIGGER stock_move_period_i BEFORE INSERT ON stock_move
WHEN EXISTS (
  SELECT 1 FROM period p JOIN fiscal_year y ON y.id = p.fiscal_year_id
   WHERE NEW.move_date BETWEEN p.start_date AND p.end_date
     AND (p.locked = 1 OR y.closed = 1
          OR NEW.move_date <= (SELECT json_extract(x.data, '$.date') FROM catalog_ext x
               WHERE x.kind = 'company' AND x.key = 'lock_date'
                 AND json_extract(x.data, '$.date') BETWEEN p.start_date AND p.end_date))
)
BEGIN SELECT RAISE(ABORT, 'period_closed'); END;

CREATE TRIGGER stock_move_period_d BEFORE DELETE ON stock_move
WHEN EXISTS (
  SELECT 1 FROM period p JOIN fiscal_year y ON y.id = p.fiscal_year_id
   WHERE OLD.move_date BETWEEN p.start_date AND p.end_date
     AND (p.locked = 1 OR y.closed = 1
          OR OLD.move_date <= (SELECT json_extract(x.data, '$.date') FROM catalog_ext x
               WHERE x.kind = 'company' AND x.key = 'lock_date'
                 AND json_extract(x.data, '$.date') BETWEEN p.start_date AND p.end_date))
)
BEGIN SELECT RAISE(ABORT, 'period_closed'); END;

-- Chỉ số lượng, giá trị, ngày; thứ tự trong ngày, nhãn lô, tài khoản không đổi số liệu của kỳ đã khóa.
CREATE TRIGGER stock_move_period_u BEFORE UPDATE OF qty, amount, move_date ON stock_move
WHEN (NEW.qty IS NOT OLD.qty OR NEW.amount IS NOT OLD.amount OR NEW.move_date IS NOT OLD.move_date) AND EXISTS (
  SELECT 1 FROM period p JOIN fiscal_year y ON y.id = p.fiscal_year_id
   WHERE (OLD.move_date BETWEEN p.start_date AND p.end_date
          AND (p.locked = 1 OR y.closed = 1
               OR OLD.move_date <= (SELECT json_extract(x.data, '$.date') FROM catalog_ext x
                    WHERE x.kind = 'company' AND x.key = 'lock_date'
                      AND json_extract(x.data, '$.date') BETWEEN p.start_date AND p.end_date)))
      OR (NEW.move_date BETWEEN p.start_date AND p.end_date
          AND (p.locked = 1 OR y.closed = 1
               OR NEW.move_date <= (SELECT json_extract(x.data, '$.date') FROM catalog_ext x
                    WHERE x.kind = 'company' AND x.key = 'lock_date'
                      AND json_extract(x.data, '$.date') BETWEEN p.start_date AND p.end_date)))
)
BEGIN SELECT RAISE(ABORT, 'period_closed'); END;

UPDATE meta SET value = '72' WHERE key = 'schema_version';
