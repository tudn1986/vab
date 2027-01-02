-- 0002: invoice data of tax lines in its own table (TX-2 duplicate check, TX-6 books of VAT).
-- Filled by the application whenever a voucher is saved; the source of truth stays voucher_line.tax_json.
CREATE TABLE invoice_line (
  voucher_id     BLOB NOT NULL REFERENCES voucher(id) ON DELETE CASCADE,
  line_no        INTEGER NOT NULL,
  tax_group      TEXT NOT NULL,
  role           TEXT NOT NULL CHECK (role IN ('goods','vat')),
  direction      TEXT CHECK (direction IN ('input','output')),
  form_no        TEXT,
  series         TEXT,
  number         TEXT,
  invoice_date   TEXT,
  party_tax_code TEXT,
  party_name     TEXT,
  vat_code       TEXT,
  amount         INTEGER NOT NULL,
  PRIMARY KEY (voucher_id, line_no)
) STRICT;
CREATE INDEX invoice_line_key ON invoice_line (party_tax_code, series, number);
CREATE INDEX invoice_line_group ON invoice_line (voucher_id, tax_group);

-- Existing a1 vouchers: rebuild the rows from the stored JSON.
INSERT INTO invoice_line (voucher_id, line_no, tax_group, role, direction, form_no, series, number, invoice_date, party_tax_code, party_name, vat_code, amount)
SELECT l.voucher_id, l.line_no, json_extract(l.tax_json, '$.group'), json_extract(l.tax_json, '$.role'),
       json_extract(l.tax_json, '$.invoice.direction'), json_extract(l.tax_json, '$.invoice.form_no'),
       json_extract(l.tax_json, '$.invoice.series'), json_extract(l.tax_json, '$.invoice.number'),
       json_extract(l.tax_json, '$.invoice.date'), json_extract(l.tax_json, '$.invoice.party_tax_code'),
       json_extract(l.tax_json, '$.invoice.party_name'), json_extract(l.tax_json, '$.vat_code'), l.amount
FROM voucher_line l WHERE l.tax_json IS NOT NULL;

UPDATE meta SET value = '2' WHERE key = 'schema_version';
