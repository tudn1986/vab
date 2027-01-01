-- 0056 (đợt C, tư vấn danh sách chứng từ và báo cáo 22/12/2026): mẫu hiển thị của danh sách, sổ, báo cáo.
-- * view_template: mẫu dùng chung (scope 'shared', mọi người trong dữ liệu kế toán thấy) hoặc cá nhân ('personal',
--   chỉ chủ thấy). Mẫu hệ thống đi kèm giao diện, không lưu ở đây. content là JSON do giao diện đặt. version tăng mỗi
--   lần sửa để phát hiện hai người cùng sửa. Xóa là đánh dấu deleted (lấy lại được qua lịch sử).
-- * view_template_history: 10 bản gần nhất trước mỗi lần sửa, xóa.
-- * view_template_default: mẫu mở đầu tiên của từng màn cho từng người ('sys:<mã>' hoặc 'id:<số>').
-- * Quyền mới view_templates (Mẫu hiển thị dùng chung), mặc định cho vai trò kế toán trưởng.
CREATE TABLE view_template (
  id         INTEGER PRIMARY KEY,
  screen     TEXT NOT NULL CHECK (length(screen) BETWEEN 1 AND 60),
  name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  scope      TEXT NOT NULL CHECK (scope IN ('shared', 'personal')),
  owner_id   BLOB,
  owner_name TEXT NOT NULL DEFAULT '',
  content    TEXT NOT NULL CHECK (length(content) <= 20000),
  version    INTEGER NOT NULL DEFAULT 1,
  book_form  INTEGER NOT NULL DEFAULT 0 CHECK (book_form IN (0, 1)),
  updated_by TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  deleted    INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1)),
  CHECK ((scope = 'personal') = (owner_id IS NOT NULL))
) STRICT;
CREATE UNIQUE INDEX view_template_name ON view_template (screen, scope, ifnull(owner_id, x''), name) WHERE deleted = 0;

CREATE TABLE view_template_history (
  template_id INTEGER NOT NULL,
  version     INTEGER NOT NULL,
  name        TEXT NOT NULL,
  content     TEXT NOT NULL,
  book_form   INTEGER NOT NULL,
  changed_by  TEXT NOT NULL,
  changed_at  TEXT NOT NULL,
  PRIMARY KEY (template_id, version)
) STRICT;

CREATE TABLE view_template_default (
  user_id      BLOB NOT NULL,
  screen       TEXT NOT NULL,
  template_key TEXT NOT NULL,
  PRIMARY KEY (user_id, screen)
) STRICT, WITHOUT ROWID;

INSERT OR IGNORE INTO role_grant (role_id, function, actions)
SELECT id, 'view_templates', 1 | 2 | 4 | 8 | 32 FROM role WHERE is_system = 1 AND code = 'KTT';

UPDATE meta SET value = '56' WHERE key = 'schema_version';
