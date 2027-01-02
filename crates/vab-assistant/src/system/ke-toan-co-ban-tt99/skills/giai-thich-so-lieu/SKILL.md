---
name: giai-thich-so-lieu
description: >
  Giải thích một số liệu trên báo cáo hoặc sổ (vì sao số dư tài khoản như vậy, biến động so với kỳ trước,
  khoản nào tạo nên số tiền). Chỉ đọc, trả lời kèm liên kết chứng từ.
license: Proprietary
allowed-tools: xem_so_du xem_so_cai xem_bao_cao tim_chung_tu tim_doi_tuong tim_tai_khoan tinh_tong
metadata:
  vab-version: "1.0.0"
  vab-che-do: TT99
  vab-dau-vao: khong
  vab-dau-ra: tra-loi
---

# Giải thích số liệu

1. Xác định tài khoản và kỳ từ câu hỏi hoặc màn hình đang xem; thiếu thì hỏi bằng `hoi_nguoi_dung`.
2. `xem_so_du` kỳ đang hỏi và kỳ trước để thấy biến động.
3. `xem_so_cai` của tài khoản để lấy các phát sinh lớn nhất; nhóm theo đối ứng hoặc đối tượng.
4. Nếu cần một tổng mới (ví dụ cộng ba khoản lớn), dùng `tinh_tong`, không tự cộng.
5. Trả lời ngắn: con số, nguyên nhân chính (2–4 ý), mỗi ý có liên kết #/vouchers/<id>. Nói rõ phần nào là suy luận.
