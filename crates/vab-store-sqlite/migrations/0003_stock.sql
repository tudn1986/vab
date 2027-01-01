-- 0003: stock module (roadmap 0.5): warehouses, items, movements.
-- Quantity is a decimal kept as text; value is whole dong. A movement is never edited: a wrong one is
-- answered by an opposite movement, as in the ledger.
CREATE TABLE warehouse (
  id     BLOB PRIMARY KEY,
  code   TEXT NOT NULL UNIQUE,
  name   TEXT NOT NULL,
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1))
) STRICT;

CREATE TABLE stock_item (
  id                BLOB PRIMARY KEY,
  code              TEXT NOT NULL UNIQUE,
  name              TEXT NOT NULL,
  unit              TEXT NOT NULL,
  method            TEXT NOT NULL CHECK (method IN ('moving_average','period_average','fifo')),
  inventory_account TEXT NOT NULL,
  cogs_account      TEXT NOT NULL,
  active            INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1))
) STRICT;

CREATE TABLE stock_move (
  id                INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id           BLOB NOT NULL REFERENCES stock_item(id),
  warehouse_id      BLOB NOT NULL REFERENCES warehouse(id),
  move_date         TEXT NOT NULL,
  kind              TEXT NOT NULL CHECK (kind IN ('opening','receipt','issue')),
  qty               TEXT NOT NULL,
  amount            INTEGER CHECK (amount IS NULL OR amount >= 0),
  voucher_id        BLOB REFERENCES voucher(id),
  costed_voucher_id BLOB REFERENCES voucher(id),
  memo              TEXT NOT NULL DEFAULT '',
  created_by        BLOB NOT NULL REFERENCES app_user(id),
  created_at        TEXT NOT NULL,
  CHECK (kind = 'issue' OR amount IS NOT NULL)
) STRICT;
CREATE INDEX stock_move_item ON stock_move (item_id, warehouse_id, move_date, id);
CREATE INDEX stock_move_uncosted ON stock_move (kind, amount) WHERE kind = 'issue' AND amount IS NULL;

-- Sales and purchase documents (roadmap 0.4): one row per document made by the trade module, so the list of
-- documents and their totals do not have to be rebuilt from the vouchers.
CREATE TABLE trade_doc (
  voucher_id  BLOB PRIMARY KEY REFERENCES voucher(id),
  kind        TEXT NOT NULL CHECK (kind IN ('sale','purchase')),
  partner_id  BLOB NOT NULL REFERENCES accounting_object(id),
  doc_date    TEXT NOT NULL,
  invoice_no  TEXT NOT NULL DEFAULT '',
  net_amount  INTEGER NOT NULL CHECK (net_amount >= 0),
  vat_amount  INTEGER NOT NULL CHECK (vat_amount >= 0),
  settlement  TEXT NOT NULL CHECK (settlement IN ('credit','cash','bank'))
) STRICT;
CREATE INDEX trade_doc_date ON trade_doc (kind, doc_date);

-- Rights of the new functions `stock` and `trade` for the system roles that already exist (new data files get them from
-- the default roles). Bits: USE 1, CREATE 2, EDIT 4, DELETE 8, PRINT 16, POST 64, UNPOST 128.
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
SELECT id, 'stock', CASE code WHEN 'KTT' THEN 223 WHEN 'KTTH' THEN 223 WHEN 'KTTT' THEN 1 ELSE 17 END
FROM role WHERE is_system = 1 AND is_admin = 0 AND code IN ('KTT','KTTH','KTTT','XEM');
INSERT OR IGNORE INTO role_grant (role_id, function, actions)
SELECT id, 'trade', CASE code WHEN 'XEM' THEN 17 ELSE 223 END
FROM role WHERE is_system = 1 AND is_admin = 0 AND code IN ('KTT','KTTH','XEM');

UPDATE meta SET value = '3' WHERE key = 'schema_version';
