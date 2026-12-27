# 2. Danh mục

Danh mục là nền của mọi chứng từ. Nên thiết lập xong trước khi nhập số dư đầu kỳ và trước khi ghi nghiệp vụ đầu tiên, vì đổi một số danh mục khi đã có số liệu sẽ làm lệch sổ.

## 2.1 Hệ thống tài khoản

- Khi tạo dữ liệu, VAB nạp hệ thống tài khoản theo Thông tư 99/2025/TT-BTC, gồm tài khoản cấp 1 và cấp 2.
- Mở tài khoản chi tiết: **Danh mục ▸ Thêm tài khoản**. Nhập tài khoản cha, mã, tên và ghi chú chính sách.
- Chỉ tài khoản chi tiết mới được ghi vào chứng từ. Tài khoản cấp trên chỉ dùng để tổng hợp.
- **Khi mở tài khoản con cho tài khoản đã có số dư:** số dư vẫn nằm ở tài khoản cha và không tự chuyển sang tài khoản con. Sau khi mở tài khoản con, lập phiếu kế toán chuyển số dư. VAB hiện chưa chặn trường hợp này (chương 12).
- **Doanh thu (TK 511):** VAB không tạo sẵn tài khoản cấp 2 của 511. Doanh nghiệp muốn có tài khoản chi tiết cho 511 (ví dụ theo loại doanh thu) có thể tự mở trong danh mục.

## 2.2 Đối tượng: khách hàng, nhà cung cấp, nhân viên, đối tượng khác

- **Danh mục ▸ Thêm đối tượng:** mã, tên, một hoặc nhiều vai trò (khách hàng, nhà cung cấp, nhân viên, đơn vị nội bộ) và mã số thuế.
- Trùng mã bị chặn. Khi mã số thuế trùng hoặc tên gần giống đối tượng đã có, VAB cảnh báo. Nên dùng lại đối tượng cũ và bật thêm vai trò, không tạo đối tượng thứ hai cho cùng một đơn vị. Việc này làm công nợ bị tách đôi.
- Địa chỉ của đối tượng sửa ở màn hình Sửa.
- Ô "số nợ tối đa" của đối tượng chưa được dùng. Không nhập số liệu vào ô này.
- Một số bản giao diện có thể chặn mã số thuế 12 chữ số. Nếu gặp, báo kỹ thuật, không tự tìm cách lách.

## 2.3 Mặt hàng và kho

- **Kho ▸ Mặt hàng:** mã, tên, đơn vị tính, phương pháp tính giá xuất, tài khoản kho và tài khoản giá vốn.
- **Kho:** danh mục kho, để theo dõi tồn kho theo từng nơi.
- Tài khoản kho của mặt hàng là giá trị mặc định khi mua theo cách **Nhập kho** (mục 4.3).
- **Không đổi tài khoản kho từng dòng chứng từ.** Muốn đổi, đổi trong danh mục mặt hàng. Đổi từng dòng làm lệch giá trị tồn của mặt hàng.
- Các ô "tồn tối thiểu", "kho ngầm định", "tài khoản doanh thu" và "tài khoản chiết khấu" trên mặt hàng chưa được sử dụng. Không nhập số liệu vào các ô này.

## 2.4 Ngân hàng, tiền tệ, tỷ giá

- **Tài khoản ngân hàng** (ví dụ 1121, 1122): tạo tài khoản chi tiết riêng cho từng ngân hàng. Trên giao diện web chưa có màn danh mục tài khoản ngân hàng và sổ riêng theo từng tài khoản ngân hàng; sổ tiền gửi gộp cả tài khoản 112 (mục 3.3).
- **Loại tiền và tỷ giá:** phiếu thu, phiếu chi, giấy báo và phiếu kế toán có thể nhập nguyên tệ và tỷ giá. Chứng từ mua bán chưa có ô nhập ngoại tệ (mục 4.8).
- Tỷ giá ghi sổ tính riêng theo từng loại tiền và từng đối tượng công nợ.

## 2.5 Chiều phân tích

- Phòng ban, khoản mục chi phí, công trình, hợp đồng, mã thống kê: tạo ở **Danh mục ▸ Thêm giá trị chiều**.
- Gắn chiều trên dòng phiếu thu, phiếu chi, phiếu kế toán và dòng chứng từ mua bán.
- Báo cáo phát sinh theo chiều đọc từ các dòng đã gắn chiều. Nên gắn chiều đều đặn từ đầu năm để báo cáo theo chiều đủ số.
- Ô "phòng ban, tổ" của nhân viên hiện đọc nhóm nhân viên, không đọc chiều phòng ban. Thống nhất cách dùng trước khi lập bảng lương.

## 2.6 Thuế suất

- Thuế suất GTGT nhập trên từng dòng chứng từ mua bán (mục 4.4).
- Ô "thuế suất" trên danh mục mặt hàng hiện chưa được dùng khi lập chứng từ. Nhập thuế suất ở từng dòng chứng từ.

## 2.7 Thêm nhanh khi đang lập chứng từ (F9)

- Trên lưới dòng của phiếu thu, phiếu chi, giấy báo, phiếu kế toán: nhấn **F9** để thêm nhanh đối tượng, tài khoản, chiều phân tích, mặt hàng hoặc kho, không cần rời khỏi chứng từ.
- Người có quyền "Danh mục – Thêm" mới tạo được danh mục ngay. Người không có quyền: VAB giải thích và lưu chứng từ ở trạng thái nháp.
- Trên màn Chứng từ mua bán và Đơn hàng, thêm nhanh có thể chưa có. Nếu không thấy, tạo danh mục trước khi lập chứng từ.

## 2.8 Quy tắc khi danh mục còn thiếu

- Chứng từ thiếu đối tượng chỉ được **lưu nháp**, không được ghi sổ. Đây là chính sách kiểm soát; xem chương 11, mục 11.3.
- Người lập chứng từ nên hoàn tất danh mục trước khi ghi. Không tạo đối tượng "tạm" để qua mặt kiểm soát.
