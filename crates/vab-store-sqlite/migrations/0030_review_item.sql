-- 0030: sổ điểm cần ký (Lô 70, C-06). Mỗi điểm cần kế toán trưởng hoặc chuyên gia thuế rà soát (khung tờ khai, mẫu báo cáo, tham số lương…)
-- có một dòng; danh sách mục do mã sinh ra (vab-reports::review) và được đồng bộ vào bảng khi mở màn "Điểm cần rà soát".
-- `version` là dấu vân tay của nội dung hiện hành; ký ghi lại `signed_version`: nội dung đổi sau khi ký thì chữ ký không còn hiệu lực (trạng thái "đã đổi").
CREATE TABLE review_item (
  code           TEXT PRIMARY KEY,
  grp            TEXT NOT NULL,
  title          TEXT NOT NULL,
  text           TEXT NOT NULL,
  version        TEXT NOT NULL,
  signed_version TEXT,
  signed_by      TEXT NOT NULL,
  signed_at      TEXT NOT NULL,
  note           TEXT NOT NULL,
  updated_at     TEXT NOT NULL
) STRICT;

UPDATE meta SET value = '30' WHERE key = 'schema_version';
