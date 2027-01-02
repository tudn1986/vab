# 11. Hệ thống, người dùng, kiểm soát, sao lưu

Chương này dành cho người quản trị dữ liệu và kế toán trưởng.

Mục **Hệ thống** trên menu gồm thông tin công ty, người dùng, phân quyền, chính sách kiểm soát, sao lưu và nhật ký.

## 11.1 Thông tin công ty

- Thông tin công ty nhập khi tạo dữ liệu: tên, mã số thuế, địa chỉ, chế độ kế toán, kỳ kê khai thuế GTGT.
- Kỳ kê khai thuế GTGT **không đổi được** sau khi tạo dữ liệu. Chọn đúng từ đầu. Nếu sai, báo kỹ thuật.
- Sửa thông tin công ty sau khi tạo: chưa có đầy đủ trên giao diện.
- Nhóm "Người ký" trong thông tin doanh nghiệp chưa được dùng khi in. Báo cáo in vẫn lấy người ký từ một nơi khác (xem chương 12).

## 11.2 Người dùng và vai trò

- Thêm người dùng, gán vai trò. Có sáu vai trò; tên và phạm vi từng vai trò xem trong màn **Người dùng**.
- Các vai trò chính:
  - **Quản trị dữ liệu (QTDL):** quản lý công ty, người dùng và sao lưu.
  - **Kế toán trưởng (KTT):** đặt chính sách kiểm soát và duyệt những khoản vượt quy định.
  - Kế toán viên và các vai trò kế toán khác: ghi chứng từ theo phạm vi được phân quyền.
- Phân quyền theo **20 mã chức năng**, gán theo vai trò.
- **Quyền quản trị dữ liệu có toàn quyền.** Sửa ma trận quyền không hạn chế được người này. Nên giới hạn số người có vai trò quản trị dữ liệu (xem chương 12).
- Đặt lại mật khẩu cho người khác: giao diện và API chưa có. Cần công cụ dòng lệnh của người quản trị kỹ thuật.
- Mật khẩu được lưu dưới dạng băm, không lưu bản rõ.

**Trước khi dùng cho dữ liệu thật:** gán vai trò kế toán trưởng cho một người trước khi thiết lập chính sách. Nếu chưa có ai là kế toán trưởng, không ai sửa được chính sách.

## 11.3 Chính sách kiểm soát

Chính sách là quy định do kế toán trưởng đặt, để VAB biết khi nào cho ghi, khi nào chặn và khi nào cảnh báo. Có năm chính sách:

| Chính sách | Khi áp dụng |
|---|---|
| **Số dư đầu không cân** | Số dư đầu kỳ không cân Nợ và Có. Phần chênh lệch có thể đưa vào tài khoản chỉ định (mặc định 3388). |
| **Số dư đầu thiếu đối tượng** | Nhập số dư công nợ nhưng thiếu đối tượng. |
| **Số dư đầu ngược chiều** | Số dư đầu trái với bản chất tài khoản (ví dụ quỹ âm). |
| **Bắt buộc chiều phân tích** | Thiếu chiều phân tích đã yêu cầu trên dòng chứng từ. |
| **Chứng từ thiếu đối tượng** | Chứng từ công nợ thiếu đối tượng. Chứng từ như vậy chỉ được lưu nháp, không ghi sổ. |

- Mỗi chính sách có chế độ **Cho phép** hoặc **Chặn**.
- Hiện cả năm chính sách đang ở chế độ **Cho phép**. Khi cho phép, người dùng vẫn ghi được nhưng phải nêu lý do, và các trường hợp đó được đưa vào danh sách soát của kế toán trưởng khi khóa sổ.
- Thay đổi chính sách được ghi nhật ký. Nhật ký hiện chỉ lưu giá trị mới, chưa lưu giá trị cũ.

**Nguyên tắc phân vai:** kế toán trưởng đặt chính sách, kế toán viên chịu trách nhiệm từng bút toán trong phạm vi chính sách, và VAB chỉ ghi lại chính sách thành giá trị mặc định và quyền. VAB không tự chọn tài khoản thay người ghi sổ.

## 11.4 Sao lưu và phục hồi

**Hiện có trên bản đang chạy:**

- **Sao lưu khi bấm nút** và **khi thoát phần mềm**. Không có sao lưu định kỳ.
- Tệp sao lưu có đuôi **.vab**, chứa toàn bộ dữ liệu công ty.

**Các chức năng sau đang được triển khai.** Nếu bản bạn dùng chưa có, sao lưu thủ công bằng nút sao lưu ngay:

- **Tự sao lưu:** tắt, mỗi N giờ, hoặc mỗi ngày một lần. Khi thoát vẫn sao lưu. Chỉ sao lưu khi dữ liệu có thay đổi từ bản gần nhất.
- **Giữ bản:** 10 bản mới nhất, và mỗi ngày một bản trong 30 ngày.
- **Thư mục thứ hai** (ổ USB, ổ mạng, thư mục đồng bộ): mỗi bản sao lưu được chép thêm vào đó, để hỏng một ổ không mất cả hai.
- **Cảnh báo** khi quá 2 ngày có thay đổi mà chưa sao lưu được.
- **Tải bản sao lưu:** một nút. Tên tệp gồm mã dữ liệu, ngày và giờ địa phương.
- **Mở từ bản sao lưu:** ở màn đăng nhập. Có thể kéo thả tệp vào trang.
- **Trùng mã dữ liệu:** VAB hỏi **Giữ cả hai** (tệp mới được lưu với mã khác) hoặc **Thay dữ liệu đang có** (cần mật khẩu quản trị; VAB tự sao lưu dữ liệu cũ trước).
- **Quay về bản này:** chọn một bản trong danh sách, xác nhận. VAB cho biết số chứng từ sẽ mất và tự sao lưu dữ liệu hiện tại trước.
- Khi phục hồi, các phiên đăng nhập trong tệp bị vô hiệu. Người dùng đăng nhập lại.

**Khuyến nghị:**

- Cất ít nhất hai bản sao lưu ở hai nơi khác nhau. Tệp chứa toàn bộ số liệu và **không có mật khẩu**, nên cất cẩn thận.
- Sao lưu trước khi nhập số dư đầu kỳ, nhập tồn đầu, khóa năm, nâng cấp phần mềm.
- Sau khi bản có đầy đủ chức năng sao lưu được cài, thử tải lên một tệp lớn (trên 1 MB) để chắc chắn tải được.

## 11.5 Nhật ký

- Nhật ký ghi các thao tác quản trị, như thêm người dùng và thay đổi chính sách. Các thao tác ghi sổ có dấu vết kiểm toán và không sửa âm thầm được.
- Chứng từ đã ghi có dấu vết: người sửa, thời điểm, giá trị. Giao diện hiện chưa hiển thị giá trị cũ khi sửa số dư đầu (xem chương 12).

## 11.6 Trợ lý AI và khóa API

- Trợ lý AI của VAB chỉ **lập chứng từ nháp**. Kế toán kiểm tra và tự chịu trách nhiệm trước khi ghi sổ.
- Khóa API của Trợ lý AI **không nằm trong tệp dữ liệu**, để tệp sao lưu không chứa khóa. Khi chuyển dữ liệu sang máy khác, phải nhập lại khóa trên máy mới.

## 11.7 Mạng và bảo mật

- **Chia sẻ trong mạng LAN** cho phép máy khác trong mạng truy cập dữ liệu qua trình duyệt. Kết nối được mã hóa **HTTPS** (mặc định bật). Mỗi máy khác cài chứng chỉ gốc của máy chủ một lần và so "dấu vân tay" với số hiện trên máy chủ.
- Nếu tắt HTTPS, mật khẩu và số liệu đi qua mạng ở dạng đọc được. Không tắt khi dùng dữ liệu thật.
- Cổng mặc định là 2945. Máy chủ không tự đổi cổng: cổng bị chương trình khác chiếm thì VAB chỉ chạy trên máy chủ và báo tên chương trình.
- **Kết nối máy chủ VAB khác:** nhập địa chỉ hoặc tên máy chủ, ví dụ `192.168.1.10`.
- **Dừng máy chủ khi còn người dùng:** chọn **Báo trước 5 phút** để mọi máy thấy đồng hồ đếm ngược, hoặc **Dừng ngay**.
- Tệp tải lên được VAB kiểm tra trước khi nạp: tệp hỏng hoặc không phải dữ liệu VAB bị từ chối.
- Mặc định, máy khác không tạo được dữ liệu mới và không mở được tệp sao lưu trên máy chủ. Chỉ thêm tham số `--setup-from-lan` khi thật sự cần.
- Không bật chế độ phát triển (Development) trên máy chủ dùng thật.
