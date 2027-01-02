-- 0044 (Lô 101i, DM18): cơ cấu tổ chức theo chi nhánh. Một cây chi nhánh có đúng một gốc là trụ sở chính.
-- Chứng từ mang chi nhánh (cột `voucher.branch_id`; NULL là trụ sở chính). Khi thêm chứng từ mà không ghi chi nhánh,
-- trigger lấy chi nhánh làm việc của người lập (`user_branch`), nên mọi luồng nghiệp vụ (mua bán, kho, lương, tài sản…)
-- tự mang chi nhánh mà không phải sửa từng nơi. Sổ cái không đổi (P9): báo cáo theo chi nhánh đọc chi nhánh của
-- chứng từ gốc khi lập báo cáo; bút toán không có chứng từ (số dư đầu kỳ, kết chuyển, chênh lệch tỷ giá) thuộc trụ sở.
CREATE TABLE branch (
  id          BLOB PRIMARY KEY,
  code        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(code) BETWEEN 1 AND 20),
  name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  parent_id   BLOB,
  is_head     INTEGER NOT NULL DEFAULT 0 CHECK (is_head IN (0,1)),
  independent INTEGER NOT NULL DEFAULT 0 CHECK (independent IN (0,1)),
  tax_code    TEXT NOT NULL DEFAULT '',
  address     TEXT NOT NULL DEFAULT '',
  note        TEXT NOT NULL DEFAULT '',
  active      INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  CHECK ((is_head = 1 AND parent_id IS NULL) OR (is_head = 0 AND parent_id IS NOT NULL))
) STRICT;
CREATE UNIQUE INDEX branch_one_head ON branch(is_head) WHERE is_head = 1;

INSERT INTO branch (id, code, name, is_head) VALUES (randomblob(16), 'TSC', 'Trụ sở chính', 1);

ALTER TABLE voucher ADD COLUMN branch_id BLOB;
CREATE INDEX voucher_branch ON voucher(branch_id) WHERE branch_id IS NOT NULL;

-- Chi nhánh làm việc của từng người dùng (không có dòng: trụ sở chính).
CREATE TABLE user_branch (
  user_id   BLOB PRIMARY KEY,
  branch_id BLOB NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TRIGGER voucher_branch_default AFTER INSERT ON voucher
WHEN NEW.branch_id IS NULL
BEGIN
  UPDATE voucher SET branch_id = (SELECT ub.branch_id FROM user_branch ub JOIN branch b ON b.id = ub.branch_id
                                  WHERE ub.user_id = NEW.created_by AND b.is_head = 0)
  WHERE id = NEW.id;
END;

CREATE TRIGGER branch_no_delete_used BEFORE DELETE ON branch
WHEN OLD.is_head = 1 OR EXISTS (SELECT 1 FROM voucher WHERE branch_id = OLD.id)
  OR EXISTS (SELECT 1 FROM branch WHERE parent_id = OLD.id)
BEGIN SELECT RAISE(ABORT, 'branch_in_use'); END;

UPDATE meta SET value = '44' WHERE key = 'schema_version';
