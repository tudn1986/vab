-- 0066: lập phiếu xuất kho từ phiếu nhập mua hàng (26/12/2026). Dữ liệu cũ, bút toán, tồn kho giữ nguyên.
-- * stock_doc_line_source: mỗi dòng phiếu xuất lấy hàng từ dòng nhập nào. Khóa theo MÃ CHỨNG TỪ (hoặc số phiếu kho) và SỐ DÒNG
--   trên phiếu nhập (chứng từ mua: vị trí dòng trên chứng từ), không theo mã dòng sổ kho, vì mỗi lần sửa chứng từ mua
--   VAB xóa và ghi lại các dòng sổ kho. Sau khi sửa, dòng nào còn đúng mặt hàng thì giữ liên kết, dòng nào không còn
--   thì gỡ (xem stock_doc/links.rs).
--   `qty` là số lượng của dòng phiếu xuất (theo đơn vị tính chính), không bị cắt theo số còn của phiếu nhập: số "đã xuất"
--   của phiếu nhập cộng lại khi đọc nên hủy một phiếu xuất khác thì số còn tự đúng.
--   Phiếu xuất cũ không có dòng ở đây: VAB không tự đoán để gắn.
-- * Số 0065 dành cho phần gợi ý lập phiếu mua (nhánh khác); bản này bỏ qua số đó.
-- * Tên bảng là stock_doc_line_source, không phải stock_doc_source: tên đó đã là một chỉ mục của 0062, mà bảng và chỉ mục
--   dùng chung một vùng tên trong SQLite.
CREATE TABLE stock_doc_line_source (
  doc_id         INTEGER NOT NULL REFERENCES stock_doc(id),
  line_no        INTEGER NOT NULL,
  source_voucher BLOB    REFERENCES voucher(id),
  source_doc     INTEGER REFERENCES stock_doc(id),
  source_line    INTEGER NOT NULL,
  item_id        BLOB    NOT NULL REFERENCES stock_item(id),
  qty            TEXT    NOT NULL,
  PRIMARY KEY (doc_id, line_no),
  CHECK ((source_voucher IS NULL) <> (source_doc IS NULL))
) STRICT;
CREATE INDEX stock_doc_line_source_v ON stock_doc_line_source (source_voucher, source_line);
CREATE INDEX stock_doc_line_source_d ON stock_doc_line_source (source_doc, source_line);

UPDATE meta SET value = '66' WHERE key = 'schema_version';
