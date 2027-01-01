---
name: bhxh-c12ts
description: >
  Đối chiếu thông báo đóng BHXH (mẫu C12-TS, tệp Excel hoặc PDF) với số đã trích trên sổ 3383, 3384, 3386
  và lập chứng từ nháp điều chỉnh chênh lệch khi người dùng đồng ý.
license: Proprietary
allowed-tools: doc_excel doc_pdf xem_so_du xem_so_cai tinh_tong doi_chieu_tong kiem_tra_trung lap_nhap_chung_tu
metadata:
  vab-version: "1.0.0"
  vab-che-do: TT99
  vab-dau-vao: xlsx xls pdf
  vab-dau-ra: chung-tu-nhap
---

# Đối chiếu C12-TS với sổ bảo hiểm

1. Đọc thông báo: Excel bằng `doc_excel`; PDF bằng `doc_pdf` chỉ để hiểu nội dung. Số tiền trong PDF không làm
   nguồn lập chứng từ: nếu chỉ có PDF, chỉ báo chênh lệch, không lập chứng từ.
2. Xác định tháng, số phải nộp từng quỹ (BHXH, BHYT, BHTN) và số còn thiếu/thừa kỳ trước.
3. Xem phát sinh Có trong tháng của 3383, 3384, 3386 bằng `xem_so_du` (lọc tài khoản) hoặc `xem_so_cai`.
4. Tính chênh lệch từng quỹ bằng `tinh_tong` (cong: số thông báo, tru: số trên sổ).
5. Báo bảng chênh lệch. Chỉ khi chênh lệch khác 0 và có nguồn Excel, hỏi bằng `hoi_nguoi_dung` có lập chứng từ
   điều chỉnh không, và tài khoản chi phí nào chịu.
6. Nếu người dùng đồng ý: `kiem_tra_trung`, rồi `lap_nhap_chung_tu` loại PKT, Nợ chi phí Có 3383/3384/3386 (thiếu)
   hoặc ngược lại (thừa), nguồn là kết quả tính chênh lệch. Kết thúc bằng `xem_truoc`.
