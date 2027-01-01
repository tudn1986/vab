---
name: sao-ke-ngan-hang
description: >
  Lập giấy báo có, báo nợ nháp từ sao kê tài khoản ngân hàng (CSV hoặc Excel). Dùng khi người dùng đính kèm
  sao kê và muốn hạch toán các khoản thu, chi qua ngân hàng.
license: Proprietary
allowed-tools: doc_csv doc_excel tim_doi_tuong tim_tai_khoan tim_chung_tu kiem_tra_trung lap_nhap_ngan_hang de_xuat_danh_muc
metadata:
  vab-version: "1.0.0"
  vab-che-do: TT99
  vab-dau-vao: csv xlsx xls
  vab-dau-ra: chung-tu-nhap
---

# Hạch toán sao kê ngân hàng

1. Đọc sao kê (`doc_csv` hoặc `doc_excel`). Xác định cột ngày, nội dung, ghi có (tiền vào), ghi nợ (tiền ra).
2. Xác định tài khoản tiền gửi (ví dụ 1121) bằng `tim_tai_khoan`; nếu có nhiều tài khoản ngân hàng, hỏi bằng
   `hoi_nguoi_dung`.
3. Với mỗi dòng, đoán đối tượng từ nội dung (tên, mã số thuế) bằng `tim_doi_tuong`, và tài khoản đối ứng:
   - Tiền vào từ khách hàng: Có 131; lãi tiền gửi: Có 515.
   - Tiền ra trả nhà cung cấp: Nợ 331; phí ngân hàng: Nợ 6428 (hoặc 642 chi tiết đang dùng); nộp thuế: Nợ 333x.
   Không chắc thì để người dùng chọn bằng `hoi_nguoi_dung`, đừng đoán.
4. Dòng đã có chứng từ (tìm bằng `tim_chung_tu` cùng ngày, cùng số tiền) thì bỏ qua và nêu trong lời nhắn.
5. Gọi `kiem_tra_trung` với tệp. Lập bằng `lap_nhap_ngan_hang`: mỗi dòng sao kê một chứng từ, chieu thu (BC) hoặc
   chi (BN), nguồn là ô số tiền của dòng (ví dụ csv!D12). Tối đa số chứng từ VAB cho phép một lượt.
6. Kết thúc bằng `xem_truoc`.
