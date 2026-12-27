# Hướng dẫn sử dụng VAB

Hướng dẫn này mô tả các nghiệp vụ kế toán thực hiện trên VAB, theo thứ tự công việc của kế toán trong một năm.

> **Phiên bản tham chiếu:** VAB 0.3.0-alpha.3. Tên menu, nút và màn hình có thể khác ở bản bạn đang dùng. Khi có khác biệt, ưu tiên giao diện thực tế.

## Mục lục

| Chương | Nội dung |
|---|---|
| [01 · Bắt đầu và dữ liệu kế toán](01-bat-dau-va-du-lieu.md) | Tạo, mở, sao lưu dữ liệu công ty; kỳ kế toán |
| [02 · Danh mục](02-danh-muc.md) | Tài khoản, đối tượng, mặt hàng, kho, ngân hàng, thuế suất, chiều phân tích |
| [03 · Tiền](03-tien.md) | Phiếu thu, phiếu chi, giấy báo, kiểm kê quỹ, đối chiếu sao kê |
| [04 · Mua hàng và bán hàng](04-mua-ban.md) | Chứng từ mua bán, cách ghi, thuế trên dòng, đơn hàng, trả lại, công nợ |
| [05 · Kho và giá thành](05-kho.md) | Nhập, xuất, chuyển kho, tồn đầu, kiểm kê, tính giá xuất |
| [06 · Tài sản cố định và công cụ dụng cụ](06-tai-san-cong-cu.md) | Ghi tăng, khấu hao, phân bổ, thanh lý |
| [07 · Tiền lương](07-tien-luong.md) | Chấm công, bảng lương, trích nộp bảo hiểm, thuế thu nhập cá nhân |
| [08 · Thuế](08-thue.md) | Bảng kê hóa đơn, khấu trừ GTGT, tờ khai |
| [09 · Tổng hợp và cuối kỳ](09-tong-hop-cuoi-ky.md) | Phiếu kế toán, số dư đầu kỳ, kiểm tra, đánh giá ngoại tệ, kết chuyển, khóa sổ |
| [10 · Sổ và báo cáo](10-bao-cao.md) | Sổ kế toán, báo cáo tài chính, báo cáo quản trị, xuất và in |
| [11 · Hệ thống, người dùng, kiểm soát, sao lưu](11-he-thong-va-phan-quyen.md) | Vai trò, chính sách kiểm soát, sao lưu và phục hồi |
| [12 · Những điểm đang hoàn thiện](12-diem-dang-hoan-thien.md) | Các lỗi và hạn chế đã biết, cách làm tạm thời |

Hướng dẫn chưa được đối chiếu đầy đủ bằng thao tác trên giao diện. Trước khi dùng cho dữ liệu thật, hãy làm thử trên dữ liệu mẫu.

## Các phân hệ trên menu

Tiền · Mua hàng · Bán hàng · Kho · Tài sản · Lương · Thuế · Giá thành · Tổng hợp · Danh mục · Báo cáo · Hệ thống

## Quy trình một năm tài chính

1. **Tạo hoặc mở dữ liệu công ty** (chương 01).
2. **Thiết lập danh mục**: tài khoản, đối tượng, mặt hàng, kho, ngân hàng (chương 02).
3. **Nhập số dư đầu kỳ** cho năm đầu tiên dùng VAB (chương 09, mục 9.3).
4. **Ghi nghiệp vụ hằng ngày**: tiền (03), mua bán (04), kho (05), tài sản (06), lương (07).
5. **Rà soát thuế** trước mỗi kỳ kê khai (chương 08).
6. **Cuối kỳ**: kiểm tra, khấu hao, đánh giá ngoại tệ, kết chuyển, khóa kỳ (chương 09).
7. **Lập và in báo cáo** (chương 10).
8. **Sao lưu** trước và sau các bước quan trọng (chương 01, mục 1.5 và chương 11).

## Thuật ngữ

| Thuật ngữ | Nghĩa trong VAB |
|---|---|
| Chứng từ nháp | Chứng từ đã lưu nhưng chưa ghi sổ. Không ảnh hưởng sổ và báo cáo. |
| Ghi sổ | Chuyển chứng từ thành bút toán trong sổ cái. |
| Bỏ ghi | Đưa chứng từ đã ghi về trạng thái chưa ghi sổ. Cần nêu lý do. |
| Đảo chứng từ | Lập chứng từ ngược chiều để triệt tiêu chứng từ đã ghi. Chứng từ gốc được giữ nguyên. |
| Bút toán điều chỉnh | Phiếu kế toán mới để sửa số liệu đã ghi. Không sửa trực tiếp chứng từ đã ghi. |
| Kỳ kế toán | Đơn vị thời gian ghi sổ, thường là tháng. Mỗi kỳ có trạng thái mở hoặc đã khóa. |
| Khóa kỳ | Không ghi thêm hoặc sửa bút toán trong kỳ đó. |
| Tài khoản chi tiết | Tài khoản được phép ghi sổ. Tài khoản cấp trên chỉ tổng hợp. |
| Cách ghi | Cách một dòng hàng mua được hạch toán: Nhập kho, Dùng ngay hoặc Dịch vụ (mục 4.3). |
| Chính sách kiểm soát | Quy định do kế toán trưởng đặt: cho phép hay chặn một tình huống bất thường (chương 11). |

## Nguyên tắc chung khi làm việc với VAB

1. **Số trên chứng từ gốc là số đúng.** VAB tính sẵn một số giá trị (tiền thuế, số chứng từ) để đỡ công nhập. Nếu khác hóa đơn, hãy sửa theo hóa đơn và ghi lý do khi cần.
2. **Chứng từ đã ghi sổ không sửa trực tiếp.** Sai sót được xử lý bằng bút toán điều chỉnh hoặc đảo chứng từ. Mọi thao tác đều được ghi nhật ký.
3. **Kế toán trưởng đặt chính sách, kế toán viên chịu trách nhiệm từng bút toán.** VAB không tự chọn tài khoản thay người ghi sổ, trừ giá trị mặc định do chính sách đặt.
4. **Cảnh báo phải được xử lý hoặc xác nhận có lý do.** Khi VAB cảnh báo, xem lý do trước. Nếu cảnh báo đúng thì sửa. Nếu cảnh báo không đúng với nghiệp vụ, xác nhận kèm lý do để đưa vào danh sách soát khi khóa sổ.
5. **Sao lưu trước các thao tác lớn**: nhập số dư đầu, nhập tồn kho đầu, khóa năm, nâng cấp phần mềm.

## Phím tắt thường dùng

| Phím | Tác dụng |
|---|---|
| Ctrl + S | Lưu chứng từ hoặc danh mục đang nhập |
| Esc | Đóng hộp thoại hoặc hủy nhập |
| F3 | Chọn từ danh mục trong ô nhập |
| F9 | Trên lưới dòng chứng từ: thêm nhanh đối tượng, tài khoản, mặt hàng hoặc kho |
| Enter | Chuyển sang ô kế tiếp |
| Alt + 1 … Alt + 7 | Chuyển nhanh giữa các tab |
| Shift + F7 | Mở menu Sổ và báo cáo |
| Ctrl + P | In |
| Ctrl + Shift + E | Xuất Excel |

## Lưu ý trước khi dùng cho dữ liệu thật

- VAB hỗ trợ việc ghi sổ, nhưng không thay thế kiến thức kế toán và thuế. Người sử dụng cần được đào tạo về chế độ kế toán áp dụng cho doanh nghiệp. Xem phần lưu ý và tuyên bố trách nhiệm trong [README của dự án](../README.md).
- VAB **không phát hành hóa đơn điện tử**. Hóa đơn bán ra được phát hành bằng công cụ khác rồi ghi nhận trong VAB.
- Một số mẫu báo cáo đang ở trạng thái **DRAFT**, chưa được kế toán trưởng đối chiếu với văn bản hiện hành. Giao diện có cảnh báo. Xem chương 10, mục 10.4.
- Trước khi dùng cho một năm tài chính thật, đọc [chương 12](12-diem-dang-hoan-thien.md) để biết những điểm còn hạn chế.
