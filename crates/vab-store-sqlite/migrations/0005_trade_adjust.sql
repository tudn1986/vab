-- 0005: trả lại hàng bán / giảm giá hàng bán / giảm giá hàng mua (roadmap 0.4).
-- A separate table from trade_doc: these documents reverse a sale or purchase by value only (no stock
-- quantity, no per-line item), so their shape does not fit trade_doc's CHECK(kind IN ('sale','purchase')).
-- trade_adjust_tax holds the VAT-rate breakdown of one document, for the VAT summary and the 01/GTGT mapping
-- (DRAFT: see vab-reports::vat for the review note).
CREATE TABLE trade_adjust_doc (
  voucher_id    BLOB PRIMARY KEY REFERENCES voucher(id),
  kind          TEXT NOT NULL CHECK (kind IN ('sale_return','sale_discount','purchase_return','purchase_discount')),
  partner_id    BLOB NOT NULL REFERENCES accounting_object(id),
  doc_date      TEXT NOT NULL,
  original_ref  TEXT NOT NULL DEFAULT '',
  invoice_no    TEXT NOT NULL DEFAULT '',
  net_amount    INTEGER NOT NULL CHECK (net_amount >= 0),
  vat_amount    INTEGER NOT NULL CHECK (vat_amount >= 0),
  settlement    TEXT NOT NULL CHECK (settlement IN ('credit','cash','bank'))
) STRICT;
CREATE INDEX trade_adjust_doc_date ON trade_adjust_doc (kind, doc_date);

CREATE TABLE trade_adjust_tax (
  voucher_id BLOB NOT NULL REFERENCES trade_adjust_doc(voucher_id) ON DELETE CASCADE,
  vat_code   TEXT NOT NULL,
  base       INTEGER NOT NULL,
  vat        INTEGER NOT NULL,
  PRIMARY KEY (voucher_id, vat_code)
) STRICT;

UPDATE meta SET value = '5' WHERE key = 'schema_version';
