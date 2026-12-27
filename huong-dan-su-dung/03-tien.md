# 3. Tiền

## 3.1 Phiếu thu và phiếu chi

- **Phiếu thu (PT)** ghi tiền nhập quỹ. **Phiếu chi (PC)** ghi tiền xuất quỹ.
- Mỗi dòng gồm: tài khoản đối ứng (thường là 131, 331, 511, 641, 642…), số tiền, diễn giải và chiều phân tích nếu có.
- Trên lưới dòng: **F3** chọn đối tượng hoặc tài khoản từ danh mục; **F9** thêm nhanh (mục 2.7).
- Phiếu chi có thể bị chặn nếu chi vượt quỹ và chính sách này đang bật (mục 3.6).
- Hiện chưa gắn được phiếu thu, phiếu chi với hóa đơn cụ thể để theo dõi công nợ theo hóa đơn.

## 3.2 Giấy báo nợ và giấy báo có (tiền gửi ngân hàng)

- **Giấy báo có (BC):** tiền ngân hàng về.
- **Giấy báo nợ (BN):** tiền ngân hàng đi.
- Chọn đúng tài khoản ngân hàng chi tiết (nhóm 112). Tạo tài khoản ngân hàng chi tiết trong danh mục (mục 2.4).

## 3.3 Sổ quỹ và sổ tiền gửi

- **Sổ quỹ tiền mặt (S07-DN)**, **sổ chi tiết quỹ tiền mặt (S07a-DN)**, **sổ tiền gửi (S08-DN)** và **sổ nhật ký thu tiền, chi tiền (S03a1, S03a2)** có trong menu **Sổ và báo cáo** (Shift + F7). Chi tiết ở chương 10.
- Sổ tiền gửi trên giao diện hiện gộp cả tài khoản 112, chưa tách theo từng tài khoản ngân hàng.

## 3.4 Kiểm kê quỹ

- Lập biên bản kiểm kê quỹ tiền mặt: nhập số thực tế đếm được, so với sổ, rồi chốt biên bản.
- Chênh lệch được ghi bằng phiếu kế toán. Ví dụ, khi thiếu quỹ, bút toán ghi Nợ 1381 để chờ xử lý.
- Trên một số bản giao diện, màn kiểm kê quỹ chưa đầy đủ. Kiểm tra trên bản đang dùng trước khi làm.

## 3.5 Đối chiếu sao kê ngân hàng

- Nhập tệp sao kê. VAB tự khớp từng dòng với giấy báo đã ghi.
- Dòng chưa khớp hiện riêng để kế toán xử lý bằng tay.
- Sau khi đối chiếu, lập biên bản đối chiếu ngân hàng.
- Trên một số bản giao diện, nhập sao kê và khớp tự động chưa đầy đủ.

## 3.6 Kiểm soát chi vượt quỹ

- Có một chính sách chặn chi vượt quỹ. **Mặc định đang tắt**, nên quỹ có thể âm mà VAB không báo.
- Khi bật, VAB chỉ kiểm tổng số dư của toàn bộ tài khoản 111, không tách theo loại tiền và từng quỹ. Vì vậy quỹ ngoại tệ có thể âm mà vẫn ghi được nếu quỹ VND dương.
- Bật hoặc tắt chính sách này được ghi nhật ký. Xem chương 11, mục 11.3.
