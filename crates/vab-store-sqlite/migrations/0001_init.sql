-- VAB v0.2.0-a1 schema (SQLite, STRICT). UUIDs are BLOB(16), money is INTEGER,
-- exchange rates are decimal TEXT, dates are 'YYYY-MM-DD', instants are RFC 3339 UTC.

CREATE TABLE meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE company_profile (
  id       INTEGER PRIMARY KEY CHECK (id = 1),
  name     TEXT NOT NULL,
  tax_code TEXT NOT NULL,
  address  TEXT NOT NULL
) STRICT;

CREATE TABLE accounting_settings (
  id                    INTEGER PRIMARY KEY CHECK (id = 1),
  regime                TEXT NOT NULL,
  rule_package          TEXT NOT NULL,
  rule_package_version  TEXT NOT NULL,
  fy_start_month        INTEGER NOT NULL CHECK (fy_start_month BETWEEN 1 AND 12),
  books_start_date      TEXT NOT NULL,
  functional_currency   TEXT NOT NULL,
  foreign_enabled       INTEGER NOT NULL CHECK (foreign_enabled IN (0,1)),
  book_rate             TEXT NOT NULL,
  rate_tolerance        TEXT NOT NULL,
  vat_method            TEXT NOT NULL DEFAULT 'deduction' CHECK (vat_method IN ('deduction','direct')),
  vat_period            TEXT NOT NULL DEFAULT 'month' CHECK (vat_period IN ('month','quarter')),
  non_cash_threshold    INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE fiscal_year (
  id            BLOB PRIMARY KEY,
  code          TEXT NOT NULL UNIQUE,
  start_date    TEXT NOT NULL,
  end_date      TEXT NOT NULL,
  closed        INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0,1)),
  closing_entry BLOB
) STRICT;

CREATE TABLE period (
  id             BLOB PRIMARY KEY,
  fiscal_year_id BLOB NOT NULL REFERENCES fiscal_year(id),
  number         INTEGER NOT NULL,
  start_date     TEXT NOT NULL,
  end_date       TEXT NOT NULL,
  locked         INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0,1)),
  locked_by      BLOB,
  locked_at      TEXT,
  lock_reason    TEXT,
  UNIQUE (fiscal_year_id, number)
) STRICT;
CREATE INDEX period_dates ON period(start_date, end_date);

CREATE TABLE account (
  id          BLOB PRIMARY KEY,
  code        TEXT NOT NULL UNIQUE,
  name        TEXT NOT NULL,
  parent_id   BLOB REFERENCES account(id),
  level       INTEGER NOT NULL,
  kind        TEXT NOT NULL,
  nature      TEXT NOT NULL,
  is_contra   INTEGER NOT NULL DEFAULT 0,
  object_kind TEXT,
  track_fx    INTEGER NOT NULL DEFAULT 0,
  is_system   INTEGER NOT NULL DEFAULT 0,
  active      INTEGER NOT NULL DEFAULT 1,
  policy_note TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE accounting_object (
  id       BLOB PRIMARY KEY,
  code     TEXT NOT NULL UNIQUE,
  name     TEXT NOT NULL,
  kind     TEXT NOT NULL,
  tax_code TEXT NOT NULL DEFAULT '',
  address  TEXT NOT NULL DEFAULT '',
  active   INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE currency (
  code        TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  minor_units INTEGER NOT NULL,
  conversion  TEXT NOT NULL,
  active      INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE exchange_rate (
  currency  TEXT NOT NULL REFERENCES currency(code),
  rate_date TEXT NOT NULL,
  rate      TEXT NOT NULL,
  PRIMARY KEY (currency, rate_date)
) STRICT;

CREATE TABLE vat_rate (
  code       TEXT NOT NULL,
  name       TEXT NOT NULL,
  percent    TEXT NOT NULL,
  valid_from TEXT NOT NULL,
  valid_to   TEXT,
  PRIMARY KEY (code, valid_from)
) STRICT;

CREATE TABLE number_rule (
  id          BLOB PRIMARY KEY,
  code        TEXT NOT NULL UNIQUE,
  name        TEXT NOT NULL,
  pattern     TEXT NOT NULL,
  reset       TEXT NOT NULL,
  start_value INTEGER NOT NULL,
  active      INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE number_counter (
  rule_id    BLOB NOT NULL REFERENCES number_rule(id),
  bucket     TEXT NOT NULL,
  next_value INTEGER NOT NULL,
  PRIMARY KEY (rule_id, bucket)
) STRICT;

CREATE TABLE voucher_type_numbering (
  voucher_type TEXT PRIMARY KEY,
  name         TEXT NOT NULL,
  rule_id      BLOB NOT NULL REFERENCES number_rule(id),
  function     TEXT NOT NULL,
  debit_prefixes  TEXT NOT NULL DEFAULT '',
  credit_prefixes TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE app_user (
  id                   BLOB PRIMARY KEY,
  username             TEXT NOT NULL UNIQUE COLLATE NOCASE,
  display_name         TEXT NOT NULL,
  password_hash        TEXT NOT NULL,
  is_admin             INTEGER NOT NULL DEFAULT 0,
  self_posting         INTEGER NOT NULL DEFAULT 0,
  active               INTEGER NOT NULL DEFAULT 1,
  must_change_password INTEGER NOT NULL DEFAULT 0,
  failed_attempts      INTEGER NOT NULL DEFAULT 0,
  locked_until         TEXT,
  created_at           TEXT NOT NULL
) STRICT;

CREATE TABLE role (
  id          BLOB PRIMARY KEY,
  code        TEXT NOT NULL UNIQUE,
  name        TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  is_admin    INTEGER NOT NULL DEFAULT 0,
  is_system   INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE role_grant (
  role_id  BLOB NOT NULL REFERENCES role(id) ON DELETE CASCADE,
  function TEXT NOT NULL,
  actions  INTEGER NOT NULL,
  PRIMARY KEY (role_id, function)
) STRICT;

CREATE TABLE user_role (
  user_id BLOB NOT NULL REFERENCES app_user(id),
  role_id BLOB NOT NULL REFERENCES role(id),
  PRIMARY KEY (user_id, role_id)
) STRICT;

CREATE TABLE session (
  token_hash   TEXT PRIMARY KEY,
  user_id      BLOB NOT NULL REFERENCES app_user(id),
  created_at   TEXT NOT NULL,
  last_used_at TEXT NOT NULL
) STRICT;

CREATE TABLE voucher (
  id               BLOB PRIMARY KEY,
  voucher_type     TEXT NOT NULL,
  voucher_no       TEXT NOT NULL,
  number_rule_id   BLOB REFERENCES number_rule(id),
  currency         TEXT,
  exchange_rate    TEXT,
  rate_reason      TEXT NOT NULL DEFAULT '',
  voucher_date     TEXT NOT NULL,
  posting_date     TEXT NOT NULL,
  memo             TEXT NOT NULL DEFAULT '',
  object_id        BLOB REFERENCES accounting_object(id),
  status           TEXT NOT NULL CHECK (status IN ('draft','submitted','approved','posted','cancelled')),
  created_by       BLOB NOT NULL REFERENCES app_user(id),
  created_at       TEXT NOT NULL,
  approved_by      BLOB REFERENCES app_user(id),
  posted_by        BLOB REFERENCES app_user(id),
  posted_at        TEXT,
  version          INTEGER NOT NULL DEFAULT 1,
  request_id       TEXT UNIQUE,
  posting_revision INTEGER NOT NULL DEFAULT 0,
  source           TEXT NOT NULL DEFAULT 'manual',
  entry_id         BLOB,
  reversed_by      BLOB,
  UNIQUE (voucher_type, voucher_no)
) STRICT;
CREATE INDEX voucher_date ON voucher(posting_date);
CREATE INDEX voucher_status ON voucher(status);

CREATE TABLE voucher_line (
  voucher_id     BLOB NOT NULL REFERENCES voucher(id) ON DELETE CASCADE,
  line_no        INTEGER NOT NULL,
  debit_account  BLOB NOT NULL REFERENCES account(id),
  credit_account BLOB NOT NULL REFERENCES account(id),
  amount         INTEGER NOT NULL CHECK (amount > 0),
  fc_currency    TEXT,
  fc_original    INTEGER,
  fc_rate        TEXT,
  fc_manual      INTEGER NOT NULL DEFAULT 0,
  debit_object   BLOB REFERENCES accounting_object(id),
  credit_object  BLOB REFERENCES accounting_object(id),
  memo           TEXT NOT NULL DEFAULT '',
  tax_json       TEXT,
  PRIMARY KEY (voucher_id, line_no)
) STRICT;

CREATE TABLE entry_counter (
  id   INTEGER PRIMARY KEY CHECK (id = 1),
  next INTEGER NOT NULL
) STRICT;

CREATE TABLE ledger_entry (
  id           BLOB PRIMARY KEY,
  entry_no     INTEGER NOT NULL UNIQUE,
  kind         TEXT NOT NULL CHECK (kind IN ('normal','reversal','closing','opening','fx_adjust')),
  voucher_id   BLOB REFERENCES voucher(id),
  voucher_no   TEXT,
  period_id    BLOB NOT NULL REFERENCES period(id),
  posting_date TEXT NOT NULL,
  source       TEXT NOT NULL,
  source_key   TEXT NOT NULL,
  reverses     BLOB UNIQUE REFERENCES ledger_entry(id),
  reason       TEXT NOT NULL DEFAULT '',
  voided       INTEGER NOT NULL DEFAULT 0 CHECK (voided IN (0,1)),
  posted_by    BLOB NOT NULL REFERENCES app_user(id),
  posted_at    TEXT NOT NULL,
  UNIQUE (source, source_key)
) STRICT;
CREATE INDEX ledger_entry_date ON ledger_entry(posting_date, entry_no);
CREATE INDEX ledger_entry_voucher ON ledger_entry(voucher_id);

CREATE TABLE ledger_line (
  entry_id          BLOB NOT NULL REFERENCES ledger_entry(id),
  line_no           INTEGER NOT NULL,
  account_id        BLOB NOT NULL REFERENCES account(id),
  side              TEXT NOT NULL CHECK (side IN ('D','C')),
  amount            INTEGER NOT NULL CHECK (amount > 0),
  contra_account_id BLOB REFERENCES account(id),
  object_id         BLOB REFERENCES accounting_object(id),
  memo              TEXT NOT NULL DEFAULT '',
  fc_currency       TEXT,
  fc_original       INTEGER,
  fc_rate           TEXT,
  PRIMARY KEY (entry_id, line_no)
) STRICT;
CREATE INDEX ledger_line_account ON ledger_line(account_id);
CREATE INDEX ledger_line_object ON ledger_line(object_id);

CREATE TABLE account_balance (
  account_id BLOB NOT NULL REFERENCES account(id),
  period_id  BLOB NOT NULL REFERENCES period(id),
  currency   TEXT NOT NULL,
  debit      INTEGER NOT NULL DEFAULT 0,
  credit     INTEGER NOT NULL DEFAULT 0,
  debit_fc   INTEGER NOT NULL DEFAULT 0,
  credit_fc  INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (account_id, period_id, currency)
) STRICT;

-- per (account, object, currency): what AC-6 needs for foreign balances per debtor/creditor
CREATE TABLE object_balance (
  account_id BLOB NOT NULL REFERENCES account(id),
  object_id  BLOB NOT NULL REFERENCES accounting_object(id),
  period_id  BLOB NOT NULL REFERENCES period(id),
  currency   TEXT NOT NULL,
  debit      INTEGER NOT NULL DEFAULT 0,
  credit     INTEGER NOT NULL DEFAULT 0,
  debit_fc   INTEGER NOT NULL DEFAULT 0,
  credit_fc  INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (account_id, object_id, period_id, currency)
) STRICT;

CREATE TABLE audit_event (
  seq       INTEGER PRIMARY KEY,
  at        TEXT NOT NULL,
  actor     TEXT NOT NULL,
  kind      TEXT NOT NULL,
  subject   TEXT NOT NULL,
  detail    TEXT NOT NULL,
  prev_hash TEXT NOT NULL,
  hash      TEXT NOT NULL
) STRICT;

CREATE TABLE statement_run (
  id                   BLOB PRIMARY KEY,
  code                 TEXT NOT NULL,
  params_json          TEXT NOT NULL,
  rule_package_version TEXT NOT NULL,
  created_at           TEXT NOT NULL,
  created_by           BLOB NOT NULL,
  values_json          TEXT NOT NULL
) STRICT;

-- P9: the ledger only grows.
CREATE TRIGGER ledger_line_append_only_u BEFORE UPDATE ON ledger_line
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END;
CREATE TRIGGER ledger_line_append_only_d BEFORE DELETE ON ledger_line
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END;
CREATE TRIGGER audit_event_append_only_u BEFORE UPDATE ON audit_event
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END;
CREATE TRIGGER audit_event_append_only_d BEFORE DELETE ON audit_event
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END;
CREATE TRIGGER ledger_entry_append_only_d BEFORE DELETE ON ledger_entry
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END;
-- ledger_entry: only `voided` 0 -> 1 may change; every other column must stay the same.
CREATE TRIGGER ledger_entry_append_only_u BEFORE UPDATE ON ledger_entry
WHEN NOT (
  OLD.voided = 0 AND NEW.voided = 1
  AND NEW.id = OLD.id AND NEW.entry_no = OLD.entry_no AND NEW.kind = OLD.kind
  AND NEW.voucher_id IS OLD.voucher_id AND NEW.voucher_no IS OLD.voucher_no
  AND NEW.period_id = OLD.period_id AND NEW.posting_date = OLD.posting_date
  AND NEW.source = OLD.source AND NEW.source_key = OLD.source_key
  AND NEW.reverses IS OLD.reverses AND NEW.reason = OLD.reason
  AND NEW.posted_by = OLD.posted_by AND NEW.posted_at = OLD.posted_at
)
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END;

INSERT INTO entry_counter (id, next) VALUES (1, 1);
INSERT INTO meta (key, value) VALUES ('schema_version', '1');
