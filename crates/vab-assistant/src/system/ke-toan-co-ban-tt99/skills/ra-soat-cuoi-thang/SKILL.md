---
name: ra-soat-cuoi-thang
description: >
  Rà soát sổ sách cuối tháng trước khóa sổ: chạy bộ kiểm tra khóa sổ, xem số dư bất thường, chứng từ còn nháp,
  và ghi danh sách phát hiện kèm liên kết. Chỉ đọc, không lập chứng từ.
license: Proprietary
allowed-tools: chay_kiem_tra xem_bao_cao xem_so_du xem_so_cai tim_chung_tu ghi_phat_hien
metadata:
  vab-version: "1.0.0"
  vab-che-do: TT99
  vab-dau-vao: khong
  vab-dau-ra: phat-hien
---

# Rà soát cuối tháng

Kỳ rà soát lấy từ màn hình đang xem hoặc hỏi người dùng (YYYY-MM).

1. `chay_kiem_tra` cho kỳ. Mỗi kiểm tra chưa đạt là một phát hiện.
2. `xem_so_du` từ đầu đến cuối kỳ, tìm các dấu hiệu (mã phát hiện):
   - R1: tiền mặt 111 hoặc tiền gửi 112 dư Có.
   - R2: 131 dư Có lớn hoặc 331 dư Nợ lớn (trả trước, ứng trước cần xem lại).
   - R3: 133 còn dư mà 3331 phát sinh lớn (chưa khấu trừ thuế).
   - R4: 154, 155, 156 dư Có.
   - R5: 334 dư Nợ (trả lương quá).
   - R6: tài khoản loại 5, 6, 7, 8 còn số dư cuối kỳ sau kết chuyển.
3. `tim_chung_tu` các chứng từ còn nháp hoặc chờ duyệt trong kỳ (R7).
4. Với mỗi dấu hiệu, xem `xem_so_cai` để tìm chứng từ gây ra, rồi `ghi_phat_hien` với mã, mức độ, mô tả ngắn
   và liên kết #/vouchers/<id> nếu có.
5. Trả lời: số phát hiện theo mức độ, ba phát hiện quan trọng nhất. Không lập chứng từ điều chỉnh.
