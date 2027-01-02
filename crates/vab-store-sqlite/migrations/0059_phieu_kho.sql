-- 0059 (hoàn thiện phân hệ kho, 24/12/2026).
-- * stock_reason: loại nghiệp vụ nhập, xuất, chuyển kho kèm tài khoản đối ứng gợi ý. Tài khoản chỉ là số gợi ý trên màn hình,
--   sửa được ở Kho › Loại nghiệp vụ kho; phiếu đã lập giữ tài khoản của phiếu.
-- * stock_doc: phiếu kho có số riêng (NK, XK, CK), người giao nhận, chứng từ gốc, nháp, ghi sổ, bỏ ghi, hủy. `input` là nội
--   dung phiếu như người dùng nhập (JSON), để sửa và ghi lại. Phiếu lập trước bản này không có dòng ở đây; danh sách phiếu
--   dựng chúng từ sổ kho.
-- * stock_move.doc_id: dòng sổ kho thuộc phiếu nào; ord: thứ tự trong ngày khi người dùng sắp lại (bỏ trống thì theo id);
--   lot_no, expiry: số lô, hạn dùng (theo dõi số lượng, không đổi cách tính giá).
-- * stock_count: biên bản kiểm kê vật tư, hàng hóa (mẫu 05-VT) nháp rồi mới xử lý; stock_count_resolution: quyết định xử lý
--   1381, 3381.
-- * stock_provision: bảng tính và bút toán dự phòng giảm giá hàng tồn kho (TK 2294).
-- * item_norm: định mức nguyên vật liệu của một thành phẩm, để lập nhanh phiếu xuất cho sản xuất.
CREATE TABLE stock_reason (
  code    TEXT PRIMARY KEY,
  kind    TEXT NOT NULL CHECK (kind IN ('receipt','issue','transfer')),
  name    TEXT NOT NULL,
  account TEXT NOT NULL DEFAULT '',
  hint    TEXT NOT NULL DEFAULT '',
  sort    INTEGER NOT NULL,
  active  INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1))
) STRICT;
INSERT INTO stock_reason (code, kind, name, account, hint, sort) VALUES
 ('NK_MUA','receipt','Nhập mua ngoài chưa qua phân hệ Mua hàng','331','Có hóa đơn thì lập ở Mua hàng để kê khai thuế GTGT',10),
 ('NK_TP','receipt','Nhập kho thành phẩm sản xuất','154','Giá trị nhập là giá thành thực tế hoặc giá tạm tính',20),
 ('NK_THUA','receipt','Nhập lại vật liệu dùng không hết','621','Ghi giảm chi phí nguyên vật liệu trực tiếp',30),
 ('NK_GC','receipt','Nhập kho hàng thuê gia công về','154','Giá trị gồm vật liệu đã xuất và tiền công gia công',40),
 ('NK_PL','receipt','Nhập phế liệu thu hồi','154','Giá trị ước tính thu hồi, ghi giảm chi phí sản xuất',50),
 ('NK_GOP','receipt','Nhận vốn góp bằng vật tư, hàng hóa','411','Theo giá các bên thống nhất đánh giá',60),
 ('NK_TANG','receipt','Nhận biếu tặng, tài trợ','711','Theo giá trị hợp lý tại ngày nhận',70),
 ('NK_NB','receipt','Nhận hàng điều động nội bộ','336','Từ đơn vị trực thuộc hoặc cấp trên',80),
 ('NK_KHAC','receipt','Nhập khác','','Tự chọn tài khoản đối ứng',90),
 ('XK_SX','issue','Xuất cho sản xuất sản phẩm','621','Gắn lệnh sản xuất hoặc đối tượng tập hợp chi phí để tính giá thành',10),
 ('XK_PX','issue','Xuất dùng chung cho phân xưởng','627','',20),
 ('XK_QL','issue','Xuất dùng cho quản lý doanh nghiệp','642','',30),
 ('XK_BH','issue','Xuất dùng cho bán hàng, hàng mẫu, khuyến mại không kèm điều kiện','641','',40),
 ('XK_KM','issue','Xuất khuyến mại kèm điều kiện mua hàng','632','Phân bổ doanh thu cho hàng khuyến mại ở hóa đơn bán',50),
 ('XK_BAN','issue','Xuất bán chưa qua phân hệ Bán hàng','632','Có hóa đơn thì lập ở Bán hàng',60),
 ('XK_GC','issue','Xuất vật liệu thuê gia công','154','',70),
 ('XK_CC','issue','Xuất công cụ dụng cụ phân bổ nhiều kỳ','242','Sau đó khai thẻ ở Tài sản để phân bổ',80),
 ('XK_XD','issue','Xuất cho xây dựng cơ bản, sửa chữa lớn','241','',90),
 ('XK_GOP','issue','Xuất góp vốn vào đơn vị khác','228','Chênh lệch đánh giá lại ghi 711 hoặc 811 ở chứng từ riêng',100),
 ('XK_PL','issue','Xuất biếu tặng, phúc lợi cho người lao động','353','',110),
 ('XK_HUY','issue','Xuất hủy hàng hỏng, hết hạn','632','Có dự phòng thì dùng 2294 trước, phần còn lại vào 632',120),
 ('XK_NB','issue','Xuất điều động nội bộ','136','Cho đơn vị trực thuộc hoặc cấp trên',130),
 ('XK_KHAC','issue','Xuất khác','','Tự chọn tài khoản Nợ; bỏ trống là tài khoản giá vốn của mặt hàng',140),
 ('CK_KHO','transfer','Chuyển giữa các kho của đơn vị','','Không sinh bút toán vì cùng tài khoản kho',10),
 ('CK_GUI','transfer','Gửi đại lý, gửi bán','157','Khi tính giá ghi Nợ 157, Có tài khoản kho; bán được thì xuất từ kho gửi bán',20),
 ('CK_VE','transfer','Nhận lại hàng gửi đại lý không bán được','','Tài khoản kho nhận là tài khoản kho của mặt hàng',30);

CREATE TABLE stock_doc (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  kind            TEXT NOT NULL CHECK (kind IN ('receipt','issue','transfer')),
  doc_no          TEXT NOT NULL,
  doc_date        TEXT NOT NULL,
  status          TEXT NOT NULL CHECK (status IN ('draft','posted','cancelled')),
  reason          TEXT NOT NULL REFERENCES stock_reason(code),
  warehouse_id    BLOB NOT NULL REFERENCES warehouse(id),
  to_warehouse_id BLOB REFERENCES warehouse(id),
  object_id       BLOB REFERENCES accounting_object(id),
  person          TEXT NOT NULL DEFAULT '',
  memo            TEXT NOT NULL DEFAULT '',
  input           TEXT NOT NULL,
  voucher_id      BLOB REFERENCES voucher(id),
  voucher_no      TEXT NOT NULL DEFAULT '',
  version         INTEGER NOT NULL DEFAULT 1,
  request_id      TEXT,
  created_by      BLOB NOT NULL REFERENCES app_user(id),
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL,
  cancelled_at    TEXT,
  cancel_reason   TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE UNIQUE INDEX stock_doc_no ON stock_doc (kind, doc_no) WHERE status <> 'cancelled';
CREATE UNIQUE INDEX stock_doc_request ON stock_doc (created_by, request_id) WHERE request_id IS NOT NULL;
CREATE INDEX stock_doc_date ON stock_doc (doc_date, id);

ALTER TABLE stock_move ADD COLUMN doc_id INTEGER;
ALTER TABLE stock_move ADD COLUMN ord INTEGER;
ALTER TABLE stock_move ADD COLUMN lot_no TEXT NOT NULL DEFAULT '';
ALTER TABLE stock_move ADD COLUMN expiry TEXT;
CREATE INDEX stock_move_doc ON stock_move (doc_id) WHERE doc_id IS NOT NULL;
CREATE INDEX stock_move_date ON stock_move (move_date, id);

CREATE TABLE stock_count (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  doc_no        TEXT NOT NULL,
  count_date    TEXT NOT NULL,
  warehouse_id  BLOB NOT NULL REFERENCES warehouse(id),
  status        TEXT NOT NULL CHECK (status IN ('draft','processed','cancelled')),
  purpose       TEXT NOT NULL DEFAULT '',
  members       TEXT NOT NULL DEFAULT '[]',
  conclusion    TEXT NOT NULL DEFAULT '',
  version       INTEGER NOT NULL DEFAULT 1,
  created_by    BLOB NOT NULL REFERENCES app_user(id),
  created_at    TEXT NOT NULL,
  processed_at  TEXT,
  cancel_reason TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE UNIQUE INDEX stock_count_no ON stock_count (doc_no) WHERE status <> 'cancelled';
CREATE TABLE stock_count_line (
  count_id          INTEGER NOT NULL REFERENCES stock_count(id),
  line_no           INTEGER NOT NULL,
  item_id           BLOB NOT NULL REFERENCES stock_item(id),
  inventory_account TEXT NOT NULL,
  book_qty          TEXT NOT NULL,
  book_amount       INTEGER NOT NULL,
  counted_qty       TEXT NOT NULL,
  poor_qty          TEXT NOT NULL DEFAULT '0',
  lost_qty          TEXT NOT NULL DEFAULT '0',
  gain_amount       INTEGER,
  note              TEXT NOT NULL DEFAULT '',
  stocktake_id      INTEGER,
  PRIMARY KEY (count_id, line_no)
) STRICT;
CREATE TABLE stock_count_resolution (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  count_id    INTEGER NOT NULL REFERENCES stock_count(id),
  doc_date    TEXT NOT NULL,
  decision    TEXT NOT NULL DEFAULT '',
  loss_amount INTEGER NOT NULL,
  gain_amount INTEGER NOT NULL,
  voucher_id  BLOB NOT NULL REFERENCES voucher(id),
  created_by  BLOB NOT NULL REFERENCES app_user(id),
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX stock_count_resolution_count ON stock_count_resolution (count_id);
CREATE INDEX stock_count_resolution_voucher ON stock_count_resolution (voucher_id);

CREATE TABLE stock_provision (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  as_of      TEXT NOT NULL,
  account    TEXT NOT NULL,
  expense    TEXT NOT NULL,
  required   INTEGER NOT NULL,
  previous   INTEGER NOT NULL,
  memo       TEXT NOT NULL DEFAULT '',
  voucher_id BLOB REFERENCES voucher(id),
  created_by BLOB NOT NULL REFERENCES app_user(id),
  created_at TEXT NOT NULL
) STRICT;
CREATE TABLE stock_provision_line (
  provision_id INTEGER NOT NULL REFERENCES stock_provision(id),
  item_id      BLOB NOT NULL REFERENCES stock_item(id),
  qty          TEXT NOT NULL,
  cost         INTEGER NOT NULL,
  nrv_unit     INTEGER,
  required     INTEGER NOT NULL,
  note         TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (provision_id, item_id)
) STRICT;
CREATE INDEX stock_provision_voucher ON stock_provision (voucher_id);

CREATE TABLE item_norm (
  product_id   BLOB NOT NULL REFERENCES stock_item(id),
  component_id BLOB NOT NULL REFERENCES stock_item(id),
  qty          TEXT NOT NULL,
  note         TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (product_id, component_id)
) STRICT;

-- Số phiếu kho dùng chung bảng quy tắc đánh số, nên đổi mẫu số được ở Thiết lập › Đánh số chứng từ.
INSERT OR IGNORE INTO number_rule (id, code, name, pattern, reset, start_value, active) VALUES
 (randomblob(16), 'NK', 'Phiếu nhập kho', 'NK{yyyy}-{seq:5}', 'year', 1, 1),
 (randomblob(16), 'XK', 'Phiếu xuất kho', 'XK{yyyy}-{seq:5}', 'year', 1, 1),
 (randomblob(16), 'CK', 'Phiếu chuyển kho', 'CK{yyyy}-{seq:5}', 'year', 1, 1),
 (randomblob(16), 'KK', 'Biên bản kiểm kê kho', 'KK{yyyy}-{seq:5}', 'year', 1, 1);

UPDATE meta SET value = '59' WHERE key = 'schema_version';
