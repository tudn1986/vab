-- Lô 101k: Trợ lý AI (thiết kế "Plugin và kỹ năng AI cho VAB"). Cấu hình nhà cung cấp mô hình, ghi nhớ, plugin và
-- kỹ năng (Agent Skills), cuộc trò chuyện, tệp đính kèm, nhật ký từng lượt và từng lời gọi công cụ, bản xem trước và
-- chứng từ nháp do AI lập. Trợ lý không có đường ghi sổ: chứng từ nháp đi qua đúng lối lập chứng từ của người dùng.

-- Một dòng. api_key chỉ ghi, không bao giờ trả ra API. ai_role_grants: quyền của vai trò "Trợ lý AI" dạng
-- {"chức năng": số bit quyền}; quyền hiệu lực của một lượt = quyền người hỏi ∩ vai trò này ∩ allowed-tools của kỹ năng.
CREATE TABLE ai_setting (
  id                  INTEGER PRIMARY KEY CHECK (id = 1),
  enabled             INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
  provider            TEXT NOT NULL DEFAULT 'anthropic' CHECK (provider IN ('anthropic', 'openai', 'local')),
  base_url            TEXT NOT NULL DEFAULT '',
  model               TEXT NOT NULL DEFAULT '',
  api_key             TEXT NOT NULL DEFAULT '',
  monthly_token_quota INTEGER NOT NULL DEFAULT 2000000 CHECK (monthly_token_quota >= 0),
  max_drafts_per_turn INTEGER NOT NULL DEFAULT 20 CHECK (max_drafts_per_turn BETWEEN 1 AND 200),
  mask_pii            INTEGER NOT NULL DEFAULT 1 CHECK (mask_pii IN (0, 1)),
  ai_role_grants      TEXT NOT NULL DEFAULT '{}',
  updated_by          BLOB,
  updated_at          TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO ai_setting (id, ai_role_grants) VALUES (1,
  '{"accounts":1,"objects":1,"currencies":1,"reports":1,"financial_statements":1,"stock":1,"trade":3,"assets":1,"payroll":1,"cash_receipt":3,"cash_payment":3,"bank_credit":3,"bank_debit":3,"general_journal":3,"period_lock":1,"ai_assistant":1}');

-- Ghi nhớ: khóa 'company' hoặc 'user:<mã người dùng dạng hex>'.
CREATE TABLE ai_memory (
  key        TEXT PRIMARY KEY,
  text       TEXT NOT NULL DEFAULT '' CHECK (length(text) <= 8000),
  updated_by BLOB,
  updated_at TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE ai_plugin (
  id           INTEGER PRIMARY KEY,
  name         TEXT NOT NULL UNIQUE,
  version      TEXT NOT NULL,
  scope        TEXT NOT NULL CHECK (scope IN ('system', 'company')),
  status       TEXT NOT NULL CHECK (status IN ('pending', 'active', 'retired')),
  description  TEXT NOT NULL DEFAULT '',
  readme       TEXT NOT NULL DEFAULT '',
  manifest     TEXT NOT NULL DEFAULT '{}',
  installed_by BLOB,
  installed_at TEXT NOT NULL DEFAULT '',
  approved_by  BLOB,
  approved_at  TEXT NOT NULL DEFAULT ''
) STRICT;

-- Mỗi phiên bản một dòng; bản Đang dùng không sửa được (sửa = phiên bản mới). owner_key: '' cho hệ thống và công ty,
-- mã người dùng dạng hex cho kỹ năng cá nhân.
CREATE TABLE ai_skill (
  id            INTEGER PRIMARY KEY,
  name          TEXT NOT NULL,
  version       TEXT NOT NULL,
  scope         TEXT NOT NULL CHECK (scope IN ('system', 'company', 'personal')),
  owner_key     TEXT NOT NULL DEFAULT '',
  plugin_id     INTEGER REFERENCES ai_plugin(id),
  status        TEXT NOT NULL CHECK (status IN ('draft', 'testing', 'pending', 'active', 'retired')),
  description   TEXT NOT NULL DEFAULT '',
  allowed_tools TEXT NOT NULL DEFAULT '[]',
  skill_md      TEXT NOT NULL,
  created_by    BLOB,
  created_at    TEXT NOT NULL DEFAULT '',
  updated_at    TEXT NOT NULL DEFAULT '',
  submitted_by  BLOB,
  approved_by   BLOB,
  approved_at   TEXT NOT NULL DEFAULT '',
  UNIQUE (scope, owner_key, name, version)
) STRICT;
CREATE INDEX ai_skill_status ON ai_skill(status, scope);

CREATE TABLE ai_skill_file (
  skill_id INTEGER NOT NULL REFERENCES ai_skill(id) ON DELETE CASCADE,
  path     TEXT NOT NULL,
  data     BLOB NOT NULL,
  PRIMARY KEY (skill_id, path)
) STRICT;

CREATE TABLE ai_conversation (
  id         INTEGER PRIMARY KEY,
  user_id    BLOB NOT NULL,
  title      TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX ai_conversation_user ON ai_conversation(user_id, updated_at);

-- payload: câu hỏi lại, mã các bản xem trước, phát hiện, đề xuất danh mục của lượt (JSON).
CREATE TABLE ai_message (
  id              INTEGER PRIMARY KEY,
  conversation_id INTEGER NOT NULL REFERENCES ai_conversation(id) ON DELETE CASCADE,
  role            TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
  text            TEXT NOT NULL DEFAULT '',
  turn_id         INTEGER,
  payload         TEXT NOT NULL DEFAULT '{}',
  created_at      TEXT NOT NULL
) STRICT;
CREATE INDEX ai_message_conv ON ai_message(conversation_id, id);

-- Tệp đính kèm, tải lên từng đoạn (giới hạn thân yêu cầu 1 MiB). complete = 1 khi đã đủ total byte và đã tính sha256.
CREATE TABLE ai_file (
  id              INTEGER PRIMARY KEY,
  conversation_id INTEGER REFERENCES ai_conversation(id) ON DELETE CASCADE,
  user_id         BLOB NOT NULL,
  name            TEXT NOT NULL,
  total           INTEGER NOT NULL CHECK (total BETWEEN 1 AND 20971520),
  data            BLOB NOT NULL DEFAULT x'',
  sha256          TEXT NOT NULL DEFAULT '',
  complete        INTEGER NOT NULL DEFAULT 0 CHECK (complete IN (0, 1)),
  created_at      TEXT NOT NULL
) STRICT;
CREATE INDEX ai_file_sha ON ai_file(sha256);

CREATE TABLE ai_turn (
  id              INTEGER PRIMARY KEY,
  conversation_id INTEGER NOT NULL REFERENCES ai_conversation(id) ON DELETE CASCADE,
  user_id         BLOB NOT NULL,
  status          TEXT NOT NULL CHECK (status IN ('running', 'done', 'error')),
  request         TEXT NOT NULL DEFAULT '',
  skill           TEXT NOT NULL DEFAULT '',
  model           TEXT NOT NULL DEFAULT '',
  provider        TEXT NOT NULL DEFAULT '',
  tokens_in       INTEGER NOT NULL DEFAULT 0,
  tokens_out      INTEGER NOT NULL DEFAULT 0,
  error           TEXT NOT NULL DEFAULT '',
  started_at      TEXT NOT NULL,
  finished_at     TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX ai_turn_month ON ai_turn(started_at);

CREATE TABLE ai_tool_call (
  turn_id INTEGER NOT NULL REFERENCES ai_turn(id) ON DELETE CASCADE,
  seq     INTEGER NOT NULL,
  tool    TEXT NOT NULL,
  input   TEXT NOT NULL,
  ok      INTEGER NOT NULL CHECK (ok IN (0, 1)),
  summary TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (turn_id, seq)
) STRICT;

CREATE TABLE ai_preview (
  id              INTEGER PRIMARY KEY,
  turn_id         INTEGER NOT NULL REFERENCES ai_turn(id) ON DELETE CASCADE,
  conversation_id INTEGER NOT NULL,
  user_id         BLOB NOT NULL,
  kind            TEXT NOT NULL CHECK (kind IN ('voucher', 'invoice')),
  payload         TEXT NOT NULL,
  status          TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'drafted', 'discarded')),
  created_at      TEXT NOT NULL,
  decided_at      TEXT NOT NULL DEFAULT ''
) STRICT;

-- Chứng từ nháp hoặc hóa đơn chờ nhập do AI lập: lần ngược về cuộc trò chuyện, kỹ năng@phiên bản và tệp nguồn.
CREATE TABLE ai_draft (
  id              INTEGER PRIMARY KEY,
  preview_id      INTEGER NOT NULL,
  kind            TEXT NOT NULL CHECK (kind IN ('voucher', 'invoice')),
  voucher_id      BLOB,
  einvoice_id     INTEGER,
  label           TEXT NOT NULL DEFAULT '',
  amount          INTEGER NOT NULL DEFAULT 0,
  file_sha        TEXT NOT NULL DEFAULT '',
  skill           TEXT NOT NULL DEFAULT '',
  conversation_id INTEGER NOT NULL,
  user_id         BLOB NOT NULL,
  created_at      TEXT NOT NULL
) STRICT;
CREATE INDEX ai_draft_sha ON ai_draft(file_sha);
CREATE INDEX ai_draft_voucher ON ai_draft(voucher_id);

-- Quyền mới cho các vai trò mặc định đã có trong tệp dữ liệu cũ.
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
  SELECT id, 'ai_assistant', 1 FROM role WHERE code IN ('KTT', 'KTTH', 'KTTT');
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
  SELECT id, 'ai_skills', 35 FROM role WHERE code = 'KTT';
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
  SELECT id, 'ai_skills', 3 FROM role WHERE code IN ('KTTH', 'KTTT');

UPDATE meta SET value = '52' WHERE key = 'schema_version';
