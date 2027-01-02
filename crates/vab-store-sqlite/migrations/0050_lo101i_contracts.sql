-- Lô 101i: MH02 hợp đồng mua, BH03 hợp đồng bán. Hợp đồng là một giá trị chiều "hợp đồng" (dimension_value kind 'contract')
-- cộng thông tin: bên mua hoặc bán, đối tác, ngày ký, giá trị, trạng thái và các đợt thanh toán. Tiến độ đọc từ sổ theo chiều.
CREATE TABLE contract_info (
  dim_id       BLOB PRIMARY KEY REFERENCES dimension_value(id),
  side         TEXT NOT NULL CHECK (side IN ('sale', 'purchase')),
  partner_code TEXT NOT NULL,
  signed_date  TEXT NOT NULL,
  end_date     TEXT,
  value        INTEGER NOT NULL CHECK (value > 0),
  status       TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done', 'cancelled')),
  note         TEXT NOT NULL DEFAULT '',
  created_by   TEXT NOT NULL,
  created_at   TEXT NOT NULL
) STRICT;
CREATE INDEX contract_info_side ON contract_info(side, partner_code);

CREATE TABLE contract_stage (
  dim_id   BLOB NOT NULL REFERENCES contract_info(dim_id),
  due_date TEXT NOT NULL,
  amount   INTEGER NOT NULL CHECK (amount > 0),
  note     TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (dim_id, due_date)
) STRICT;

UPDATE meta SET value = '50' WHERE key = 'schema_version';
