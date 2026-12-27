# 10. Sổ và báo cáo

## 10.1 Mở báo cáo

- Mở menu **Sổ và báo cáo** bằng **Shift + F7**. Danh sách hiện là một ô chọn phẳng, chưa chia nhóm. Các báo cáo nằm rải ở nhiều phân hệ khác.
- Mỗi báo cáo có tham số kỳ và khoảng ngày.

## 10.2 Sổ kế toán

| Sổ | Mẫu | Ghi chú |
|---|---|---|
| Nhật ký chung | S03a-DN | |
| Nhật ký thu tiền, chi tiền, mua hàng, bán hàng | S03a1, S03a2, S03a3, S03a4-DN | |
| Sổ cái | S03b-DN | |
| Sổ chi tiết các tài khoản | S38-DN | |
| Sổ quỹ tiền mặt | S07-DN | |
| Sổ chi tiết quỹ tiền mặt | S07a-DN | |
| Sổ tiền gửi | S08-DN | |
| Sổ theo dõi thuế GTGT | S61-DN | Nhập chưa đủ dòng điều chỉnh (mục 8.1). |
| Sổ thẻ kho | S10-DN, S12-DN | Chưa phản ánh hàng trả lại (mục 4.7). |
| Sổ chi tiết công nợ | S31-DN | Chưa đủ trên giao diện hiện tại. |
| Sổ chi tiết bán hàng, chi phí sản xuất | S35-DN, S36-DN | Cột Diễn giải trống trên một số bản (chương 12). |
| Bảng cân đối phát sinh | — | |

Lưu ý: các mẫu sổ theo phụ lục III Thông tư 99 là chuẩn. Kế toán trưởng cần đối chiếu từng cột với mẫu trước khi dùng sổ để nộp hay lưu trữ.

## 10.3 Báo cáo tài chính

- Có **B01-DN** (bảng cân đối kế toán), **B02-DN** (kết quả kinh doanh), **B03-DN** (lưu chuyển tiền tệ, hai phương pháp trực tiếp và gián tiếp), **B09-DN** (thuyết minh) và mẫu **B09a**.

**Điểm cần biết trước khi dùng báo cáo tài chính:**

- **B01:** chỉ tiêu phân loại ngắn hạn và dài hạn chưa đúng (ví dụ vay dài hạn đang trình bày là ngắn hạn). Tiền gửi có kỳ hạn không vào tương đương tiền.
- **B01:** số dư ngược chiều (ví dụ quỹ âm) bị bỏ qua, nên bảng cân đối có thể lệch đúng bằng số dư đó.
- **B01:** chỉ tiêu "kết quả chưa kết chuyển" cộng cả chi phí sản xuất dở dang. Không lập B01 trước khi kết chuyển 621 đến 627.
- **B01:** cột đầu năm tính theo ngày trước kỳ, không theo năm tài chính. Chỉ so sánh B01 ở đầu năm.
- **B02:** chưa có phép kiểm tra đối chiếu với kết quả kết chuyển.
- **B02:** chưa có phép kiểm tra đối chiếu với kết quả kết chuyển.
- **B03:** tiền thu thanh lý tài sản bị đưa vào hoạt động kinh doanh; giao dịch không dùng tiền (mua tài sản chưa trả, góp vốn bằng tài sản) bị tính vào luồng tiền; tiền đang chuyển (113) không khớp B01 ở phương pháp trực tiếp.
- **B03:** một số chỉ tiêu tiền chưa được phân loại (ví dụ mua công cụ dụng cụ bằng tiền mặt). Kiểm tra mọi dòng tiền đã được phân loại trước khi nộp.
- Đánh giá lại tỷ giá và các chỉ tiêu B03 liên quan còn chưa thống nhất (mục 9.5).

**Kết luận:** trước khi nộp, kế toán trưởng phải đối chiếu từng chỉ tiêu B01, B02, B03 với số trên sổ. Không dùng báo cáo tài chính của VAB nộp cơ quan thuế nếu chưa làm bước này.

## 10.4 Trạng thái DRAFT và cảnh báo

- Toàn bộ mẫu báo cáo tài chính, thuyết minh và một số mẫu sổ đang ở trạng thái **DRAFT**: chưa được đối chiếu từng mã số với văn bản hiện hành.
- Khi mẫu ở DRAFT, giao diện hiện cảnh báo trên báo cáo. Cảnh báo chưa chặn việc sử dụng báo cáo.
- Chỉ khi kế toán trưởng đối chiếu và ký mẫu, mẫu mới chuyển sang trạng thái dùng được. Quy trình này chưa được thực hiện trong bản này.

## 10.5 Báo cáo quản trị

- **Kết quả kinh doanh theo tháng** và so sánh kỳ, có cơ cấu phần trăm.
- **Lãi gộp theo tháng.**
- **Công nợ hai chiều** và **bảng chéo hai chiều** (ví dụ khách hàng theo tháng, chi phí theo bộ phận và khoản mục).
- **Tồn kho theo lô** và **tuổi tồn kho** (FIFO).
- **Tình hình thực hiện đơn hàng.**
- **Phát sinh theo chiều phân tích.**
- Các sổ quản trị: S10-DN, S31-DN, S32-DN, S37-DN, S07a-DN.

## 10.6 Xuất và in

- **Xuất Excel:** mọi báo cáo trên giao diện đều xuất được ra Excel với **Ctrl + Shift + E**. Số có định dạng Việt Nam (1.234; (1.234); 12,34%) được đổi thành số trong ô Excel.
- **In:** **Ctrl + P** in cả trang. Trên một số bản, in khổ A4 dọc cắt mất cột tiền ở sổ nhật ký chung và bảng cân đối tài khoản. Nên in khổ ngang, hoặc xuất Excel rồi in từ Excel. Kiểm tra bản in trước khi gửi.
- Chưa có xuất PDF và in chứng từ theo mẫu chính thức.

## 10.7 Đối chiếu chéo trước khi dùng số liệu

Trước khi dùng báo cáo, đối chiếu các cặp sau. Chênh lệch khác 0 nghĩa là có lỗi ở một bên:

| Báo cáo | Đối chiếu với |
|---|---|
| Sổ quỹ tiền mặt (S07-DN) | Số dư tài khoản 111 |
| Sổ tiền gửi (S08-DN) | Số dư tài khoản 112, sao kê ngân hàng |
| Đối chiếu kho với sổ cái | Các tài khoản hàng tồn 152, 153, 155, 156 |
| Thẻ tài sản cố định | Tài khoản 211, 214 |
| Công nợ phải thu, phải trả | Tài khoản 131, 331 |
| Bảng kê thuế | Tài khoản 1331, 1332, 3331 |
| Bảng cân đối tài khoản | Tổng Nợ bằng tổng Có |

Ngoài ra, kiểm tra một số lỗi hiển thị đã biết trong chương 12, như dòng tổng của danh sách thu chi và đường dẫn mở báo cáo.
