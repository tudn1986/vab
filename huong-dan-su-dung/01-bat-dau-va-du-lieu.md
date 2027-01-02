# 1. Bắt đầu và dữ liệu kế toán

## 1.1 Màn hình đăng nhập và chọn dữ liệu

Khi mở VAB, màn hình đăng nhập hiện danh sách dữ liệu kế toán đã có trên máy.

![Màn hình đăng nhập và chọn dữ liệu kế toán của VAB](../docs/images/01-dang-nhap.jpg)

| Vùng | Ý nghĩa |
|---|---|
| **Dữ liệu kế toán** | Chọn công ty cần làm việc. Mỗi công ty là một tệp dữ liệu riêng. |
| **Tên đăng nhập, Mật khẩu** | Tài khoản của người dùng trong công ty đã chọn. |
| **Tạo dữ liệu kế toán mới** | Tạo một công ty mới. Xem mục 1.2. |
| **Mở từ tệp sao lưu (.vab)** | Mở dữ liệu từ một tệp sao lưu. Xem mục 1.3. |
| **Khôi phục bản sao lưu trên máy này** | Quay về một bản sao lưu đã có trên máy. Xem mục 1.3. |
| **Kết nối máy chủ VAB khác** | Làm việc với dữ liệu trên một máy chủ VAB khác trong mạng nội bộ. Nhập địa chỉ hoặc tên máy chủ; kết nối được mã hóa HTTPS, xem chương 11, mục 11.7. |
| **Chia sẻ trong mạng LAN** | Cho phép máy khác trong mạng truy cập dữ liệu của máy này qua trình duyệt. |
| **Dòng chân trang** ("Chỉ dùng trên máy này · VAB 0.3.0-alpha.3") | Chế độ chạy trên máy này và phiên bản phần mềm. |

## 1.2 Tạo dữ liệu kế toán mới

Thực hiện một lần cho mỗi công ty.

1. Ở màn hình đăng nhập, chọn **Tạo dữ liệu kế toán mới**.
2. Nhập thông tin doanh nghiệp: tên công ty, mã số thuế, địa chỉ. Tên và mã dữ liệu dùng để nhận biết tệp khi sao lưu và phục hồi.
3. Chọn **chế độ kế toán**: Thông tư 99/2025/TT-BTC, Thông tư 133/2016/TT-BTC hoặc Thông tư 58/2026/TT-BTC.
4. Chọn **kỳ kê khai thuế GTGT** (theo tháng hoặc theo quý). Lưu ý: hiện chưa đổi được kỳ kê khai sau khi tạo dữ liệu (xem chương 12).
5. Chọn **năm tài chính đầu tiên** và **ngày bắt đầu sổ**. Số dư đầu kỳ được tính tại ngày này.
6. Tạo **tài khoản quản trị** đầu tiên. Ghi nhớ mật khẩu. Nếu quên, giao diện không có nút đặt lại; người quản trị kỹ thuật đặt lại bằng công cụ dòng lệnh (chương 11, mục 11.2).
7. Hoàn tất. VAB nạp sẵn hệ thống tài khoản theo chế độ đã chọn và các danh mục nền.

**Kiểm tra sau khi tạo:** vào **Danh mục ▸ Hệ thống tài khoản** và xem tài khoản đã có đủ các nhóm 1 đến 9.

## 1.3 Mở dữ liệu có sẵn, mở từ bản sao lưu, khôi phục

> Một số chức năng sao lưu đang được triển khai. Nếu màn hình của bạn chưa có, xem [mục 1.5](#15-sao-lưu-và-phục-hồi-tóm-tắt) và [chương 11, mục 11.4](11-he-thong-va-phan-quyen.md).

| Tình huống | Cách làm |
|---|---|
| Mở công ty đã có trên máy | Chọn công ty trong danh sách, nhập tên đăng nhập và mật khẩu. |
| Chuyển dữ liệu sang máy khác | Trên máy cũ: tải bản sao lưu (mục 11.4). Trên máy mới: **Mở từ tệp sao lưu (.vab)**, chọn tệp, đăng nhập bằng tài khoản cũ. Không cần tạo dữ liệu trống trước. |
| Quay về bản sao lưu cũ trên cùng máy | **Khôi phục bản sao lưu trên máy này**, chọn bản cần quay về, xác nhận. VAB tự sao lưu dữ liệu hiện tại trước khi quay về. |
| Tệp sao lưu có mã trùng với dữ liệu đã có trên máy | VAB hỏi hai lựa chọn: **Giữ cả hai** (tệp mới được lưu với mã khác, ví dụ thêm hậu tố -2) hoặc **Thay dữ liệu đang có** (cần mật khẩu quản trị; VAB tự sao lưu dữ liệu cũ trước khi thay). |

**Lưu ý:** tệp sao lưu chứa toàn bộ số liệu của công ty. Cất ở nơi an toàn. Khi phục hồi, các phiên đăng nhập trong tệp không còn dùng được và cần đăng nhập lại. Khóa API của Trợ lý AI không nằm trong tệp, nên trên máy mới phải nhập lại (chương 11, mục 11.6).

## 1.4 Kỳ kế toán và năm tài chính

- Mỗi năm tài chính gồm 12 kỳ tháng. Mỗi kỳ ở trạng thái **mở** hoặc **đã khóa**.
- Chỉ ghi được chứng từ có ngày thuộc kỳ đang mở. Ghi vào kỳ đã khóa sẽ bị chặn, kèm thông báo của VAB.
- Một năm chỉ khóa được khi đủ 12 kỳ đã khóa. Nếu còn kỳ mở, VAB không cho khóa năm.
- Mở lại kỳ đã khóa chỉ dành cho người có quyền, và được ghi nhật ký. Chỉ mở lại khi thật cần thiết.
- Quy trình khóa kỳ và khóa năm: xem chương 09, mục 9.4 và 9.7.

## 1.5 Sao lưu và phục hồi (tóm tắt)

> Một số chức năng dưới đây đang được triển khai. Hiện có: sao lưu khi bấm nút và khi thoát phần mềm. Không có sao lưu định kỳ.

- **Sao lưu ngay:** tạo bản sao lưu mới ở thời điểm hiện tại.
- **Tự sao lưu:** có thể bật theo lịch (mỗi N giờ hoặc mỗi ngày một lần) và khi thoát phần mềm. Cấu hình ở **Thiết lập ▸ Sao lưu**.
- **Thư mục sao lưu thứ hai:** đặt một lần, ví dụ ổ USB hoặc thư mục đồng bộ. Mỗi bản sao lưu được chép thêm vào đó.
- **Tải bản sao lưu:** lấy một bản về máy để mang đi hoặc cất giữ.
- Chi tiết: [chương 11, mục 11.4](11-he-thong-va-phan-quyen.md).

**Nên sao lưu trước khi:** nhập số dư đầu kỳ, nhập tồn kho đầu kỳ, khóa năm, nâng cấp phần mềm, hoặc phục hồi từ bản khác.
