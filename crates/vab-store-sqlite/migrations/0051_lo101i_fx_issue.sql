-- Lô 101i: TM05 tính tỷ giá xuất quỹ theo phương pháp đích danh (GS-06). Mỗi dòng xuất ngoại tệ (Có 1112, 1122) chọn
-- các dòng nhập ngoại tệ (Nợ cùng tài khoản, cùng loại tiền) đã có trước đó và số nguyên tệ lấy từ mỗi dòng.
CREATE TABLE fx_issue_pick (
  entry_id     BLOB NOT NULL,
  line_no      INTEGER NOT NULL,
  src_entry_id BLOB NOT NULL,
  src_line_no  INTEGER NOT NULL,
  original     INTEGER NOT NULL CHECK (original > 0),
  PRIMARY KEY (entry_id, line_no, src_entry_id, src_line_no),
  FOREIGN KEY (entry_id, line_no) REFERENCES ledger_line(entry_id, line_no),
  FOREIGN KEY (src_entry_id, src_line_no) REFERENCES ledger_line(entry_id, line_no)
) STRICT;
CREATE INDEX fx_issue_pick_src ON fx_issue_pick(src_entry_id, src_line_no);

UPDATE meta SET value = '51' WHERE key = 'schema_version';
