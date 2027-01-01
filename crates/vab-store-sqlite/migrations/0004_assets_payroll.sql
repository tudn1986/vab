-- 0004: fixed assets and prepaid expenses (roadmap 0.6), VAT offset (0.7), payroll, insurance, union fee and personal
-- income tax (0.8).
-- One card per asset. `kind` fixed = TSCĐ (depreciation: Nợ chi phí / Có hao mòn), prepaid = chi phí trả trước, CCDC
-- (allocation: Nợ chi phí / Có 242). The schedule is not stored: it follows from (first_month, months, base) on the
-- card, and only the months already booked are rows of asset_run. A booked month is never edited: a wrong one is
-- answered by cancelling the run (the voucher is reversed), as everywhere else in the books.
CREATE TABLE asset (
  id                  INTEGER PRIMARY KEY AUTOINCREMENT,
  code                TEXT NOT NULL UNIQUE,
  name                TEXT NOT NULL,
  kind                TEXT NOT NULL CHECK (kind IN ('fixed','prepaid')),
  cost_account        TEXT NOT NULL,
  credit_account      TEXT NOT NULL,
  expense_account     TEXT NOT NULL,
  cost                INTEGER NOT NULL CHECK (cost > 0),
  salvage             INTEGER NOT NULL DEFAULT 0 CHECK (salvage >= 0),
  life_months         INTEGER NOT NULL CHECK (life_months > 0),
  in_service          TEXT NOT NULL,
  start_rule          TEXT NOT NULL DEFAULT 'next_month' CHECK (start_rule IN ('next_month','same_month')),
  depreciated_before  INTEGER NOT NULL DEFAULT 0 CHECK (depreciated_before >= 0),
  first_month         TEXT NOT NULL,
  months              INTEGER NOT NULL CHECK (months >= 0),
  base                INTEGER NOT NULL CHECK (base >= 0),
  note                TEXT NOT NULL DEFAULT '',
  disposed_on         TEXT,
  disposal_voucher_id BLOB REFERENCES voucher(id),
  created_by          TEXT NOT NULL,
  created_at          TEXT NOT NULL
) STRICT;

CREATE TABLE asset_run (
  asset_id   INTEGER NOT NULL REFERENCES asset(id),
  month      TEXT NOT NULL,
  amount     INTEGER NOT NULL,
  voucher_id BLOB NOT NULL REFERENCES voucher(id),
  PRIMARY KEY (asset_id, month)
) STRICT, WITHOUT ROWID;
CREATE INDEX asset_run_month ON asset_run (month);

-- VAT offset (kết chuyển thuế GTGT được khấu trừ): one row per booked offset of output VAT (33311) against deductible
-- input VAT (133*). Only the latest active one can be cancelled.
CREATE TABLE vat_offset (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  from_date  TEXT NOT NULL,
  to_date    TEXT NOT NULL,
  amount     INTEGER NOT NULL CHECK (amount > 0),
  voucher_id BLOB NOT NULL REFERENCES voucher(id),
  active     INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;

-- Rights of the new function `assets` for the system roles that already exist (new data files get them from the default
-- roles). Bits: USE 1, CREATE 2, EDIT 4, DELETE 8, PRINT 16, POST 64, UNPOST 128.
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
SELECT id, 'assets', CASE code WHEN 'XEM' THEN 17 ELSE 223 END
FROM role WHERE is_system = 1 AND is_admin = 0 AND code IN ('KTT','KTTH','XEM');

-- Payroll (0.8). The employee is an accounting object of kind `employee` (account 334 and 141 require one), so the
-- ledger of 334 is kept per person; the row here carries what payroll needs on top of the object.
CREATE TABLE payroll_setting (
  id              INTEGER PRIMARY KEY CHECK (id = 1),
  region          INTEGER NOT NULL DEFAULT 2 CHECK (region BETWEEN 1 AND 4),
  acct_direct     TEXT NOT NULL DEFAULT '622',
  acct_production TEXT NOT NULL DEFAULT '6271',
  acct_selling    TEXT NOT NULL DEFAULT '6411',
  acct_admin      TEXT NOT NULL DEFAULT '6421',
  acct_union_due  TEXT NOT NULL DEFAULT '3382'
) STRICT;
INSERT INTO payroll_setting (id) VALUES (1);

CREATE TABLE employee (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  object_id        BLOB NOT NULL UNIQUE REFERENCES accounting_object(id),
  group_code       TEXT NOT NULL CHECK (group_code IN ('direct','production','selling','admin')),
  pit_mode         TEXT NOT NULL DEFAULT 'progressive' CHECK (pit_mode IN ('progressive','flat','nonresident')),
  insured          INTEGER NOT NULL DEFAULT 1 CHECK (insured IN (0,1)),
  unemployment     INTEGER NOT NULL DEFAULT 1 CHECK (unemployment IN (0,1)),
  union_member     INTEGER NOT NULL DEFAULT 0 CHECK (union_member IN (0,1)),
  base_salary      INTEGER NOT NULL DEFAULT 0 CHECK (base_salary >= 0),
  insurance_salary INTEGER NOT NULL DEFAULT 0 CHECK (insurance_salary >= 0),
  start_date       TEXT NOT NULL,
  end_date         TEXT,
  note             TEXT NOT NULL DEFAULT '',
  created_by       TEXT NOT NULL,
  created_at       TEXT NOT NULL
) STRICT;

-- A dependent counts from `from_month` to `to_month` inclusive (open end when null).
CREATE TABLE dependent (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  employee_id INTEGER NOT NULL REFERENCES employee(id),
  name        TEXT NOT NULL,
  relation    TEXT NOT NULL DEFAULT '',
  tax_code    TEXT NOT NULL DEFAULT '',
  from_month  TEXT NOT NULL,
  to_month    TEXT,
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX dependent_employee ON dependent (employee_id);

-- Parameter sets entered by the user; they add to or replace (same date) the sets built into the program.
CREATE TABLE payroll_param (
  effective_from TEXT PRIMARY KEY,
  body           TEXT NOT NULL,
  created_by     TEXT NOT NULL,
  created_at     TEXT NOT NULL
) STRICT, WITHOUT ROWID;

-- One live run per month. A draft can be edited; a posted run has its voucher; a cancelled run is kept for the trail.
CREATE TABLE payroll_run (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  month      TEXT NOT NULL,
  status     TEXT NOT NULL CHECK (status IN ('draft','posted','cancelled')),
  param_from TEXT NOT NULL,
  region     INTEGER NOT NULL,
  voucher_id BLOB REFERENCES voucher(id),
  note       TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX payroll_run_live ON payroll_run (month) WHERE status <> 'cancelled';

CREATE TABLE payroll_line (
  run_id            INTEGER NOT NULL REFERENCES payroll_run(id),
  employee_id       INTEGER NOT NULL REFERENCES employee(id),
  group_code        TEXT NOT NULL,
  pit_mode          TEXT NOT NULL,
  insured           INTEGER NOT NULL,
  unemployment      INTEGER NOT NULL,
  union_member      INTEGER NOT NULL,
  insurance_salary  INTEGER NOT NULL,
  dependents        INTEGER NOT NULL,
  salary            INTEGER NOT NULL,
  taxable_other     INTEGER NOT NULL,
  exempt_other      INTEGER NOT NULL,
  gross             INTEGER NOT NULL,
  base_social       INTEGER NOT NULL,
  base_unemployment INTEGER NOT NULL,
  emp_bhxh          INTEGER NOT NULL,
  emp_bhyt          INTEGER NOT NULL,
  emp_bhtn          INTEGER NOT NULL,
  union_due         INTEGER NOT NULL,
  pit_income        INTEGER NOT NULL,
  deduction         INTEGER NOT NULL,
  taxable           INTEGER NOT NULL,
  pit               INTEGER NOT NULL,
  net               INTEGER NOT NULL,
  er_bhxh           INTEGER NOT NULL,
  er_tnld           INTEGER NOT NULL,
  er_bhyt           INTEGER NOT NULL,
  er_bhtn           INTEGER NOT NULL,
  er_kpcd           INTEGER NOT NULL,
  warnings          TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (run_id, employee_id)
) STRICT, WITHOUT ROWID;

-- Payment of net pay: one voucher (Nợ 334 theo từng người / Có tiền) and the amount per person.
CREATE TABLE payroll_payment (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id     INTEGER NOT NULL REFERENCES payroll_run(id),
  pay_date   TEXT NOT NULL,
  account    TEXT NOT NULL,
  total      INTEGER NOT NULL CHECK (total > 0),
  voucher_id BLOB NOT NULL REFERENCES voucher(id),
  active     INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;
CREATE TABLE payroll_payment_line (
  payment_id  INTEGER NOT NULL REFERENCES payroll_payment(id),
  employee_id INTEGER NOT NULL REFERENCES employee(id),
  amount      INTEGER NOT NULL CHECK (amount > 0),
  PRIMARY KEY (payment_id, employee_id)
) STRICT, WITHOUT ROWID;

-- Payroll holds salaries: only the chief accountant and the general accountant get it with the existing roles.
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
SELECT id, 'payroll', 223 FROM role WHERE is_system = 1 AND is_admin = 0 AND code IN ('KTT','KTTH');

UPDATE meta SET value = '4' WHERE key = 'schema_version';
