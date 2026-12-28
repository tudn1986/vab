# VAB – Vietnamese Accounting Book

![Màn hình đăng nhập và chọn dữ liệu kế toán của VAB](docs/images/01-dang-nhap.jpg)

<video src="docs/videos/02-gioi-thieu.mp4" poster="docs/images/02-gioi-thieu-poster.jpg" controls playsinline width="100%">
  Video giới thiệu VAB. Xem tại <a href="docs/videos/02-gioi-thieu.mp4">docs/videos/02-gioi-thieu.mp4</a>.
</video>

VAB là phần mềm kế toán mã nguồn mở cho doanh nghiệp Việt Nam, theo Thông tư 99/2025/TT-BTC. VAB giúp kế toán lập chứng từ, ghi sổ, lập báo cáo tài chính và báo cáo quản trị ngay trên máy của doanh nghiệp.

## Điểm nổi bật

- **Dữ liệu ở máy của bạn:** mỗi công ty là một tệp dữ liệu riêng, dễ sao lưu và chuyển sang máy khác.
- **Dễ làm quen:** menu theo phân hệ, sơ đồ quy trình, danh sách chứng từ, sổ và báo cáo theo thói quen làm việc của kế toán Việt Nam.
- **Kế toán quyết định:** VAB gợi ý và cảnh báo, kế toán là người ghi sổ.
- **Nhiều chế độ kế toán:** Thông tư 99/2025/TT-BTC, Thông tư 133/2016/TT-BTC và Thông tư 58/2026/TT-BTC.

## Tính năng

| Phân hệ | Nội dung |
|---|---|
| Tiền | Thu, chi tiền mặt và tiền gửi, kiểm kê quỹ, đối chiếu ngân hàng, khế ước vay, dự báo dòng tiền |
| Mua hàng | Hợp đồng, đơn mua, chứng từ mua hàng hóa, dịch vụ, hàng nhập khẩu, công nợ phải trả |
| Bán hàng | Báo giá, đơn bán, hợp đồng, chứng từ bán, công nợ phải thu |
| Hóa đơn điện tử | Nhập hóa đơn đầu vào từ tệp XML hoặc từ Cổng hóa đơn điện tử để lập chứng từ mua hàng |
| Kho | Nhập, xuất, chuyển kho, kiểm kê, số lô, hạn dùng, tính giá xuất kho |
| Giá thành | Giá thành sản xuất, công trình, hợp đồng, phân bổ chi phí chung |
| Tài sản | Tài sản cố định, công cụ dụng cụ, chi phí trả trước, khấu hao và phân bổ |
| Tiền lương | Chấm công, bảng lương, bảo hiểm, thuế thu nhập cá nhân |
| Thuế | Bảng kê hóa đơn, lập tờ khai thuế GTGT, TNDN, TNCN |
| Tổng hợp, báo cáo | Kết chuyển, khóa sổ, sổ kế toán, báo cáo tài chính, báo cáo quản trị, xuất Excel và in |
| Hệ thống | Nhiều người dùng, phân quyền, nhật ký thao tác, sao lưu và khôi phục |

## Hướng dẫn sử dụng

Hướng dẫn chi tiết từng nghiệp vụ nằm trong thư mục [huong-dan-su-dung](huong-dan-su-dung/README.md).

## Cách sử dụng

- **Trên một máy Windows:** giải nén rồi chạy, không cần cài đặt.
- **Trong mạng nội bộ:** một máy làm máy chủ, các máy khác dùng qua trình duyệt.
- **Trên máy chủ Linux:** chạy bằng Docker.

## Lưu ý khi sử dụng

VAB dùng để ghi sổ, lập báo cáo tài chính và báo cáo thuế. Vì vậy, người sử dụng cần có kiến thức kế toán:

- Người sử dụng cần được đào tạo về kế toán và chế độ kế toán áp dụng cho doanh nghiệp (Thông tư 99/2025/TT-BTC, Thông tư 133/2016/TT-BTC hoặc Thông tư 58/2026/TT-BTC) trước khi ghi sổ, lập báo cáo tài chính và tờ khai thuế.
- Nên đối chiếu số liệu (sổ cái, số dư, báo cáo) sau mỗi kỳ và sao lưu dữ liệu định kỳ.

## Tuyên bố về trách nhiệm

- Người phát triển VAB chỉ cung cấp phần mềm. VAB được cung cấp theo giấy phép AGPL-3.0-or-later, không kèm bảo đảm nào, kể cả bảo đảm về việc phù hợp với một mục đích cụ thể (xem các mục 15 và 16 của giấy phép).
- Người phát triển VAB không chịu trách nhiệm về tính chính xác và đầy đủ của sổ sách, báo cáo tài chính, báo cáo thuế, tờ khai và chứng từ được lập dựa trên VAB.
- Trách nhiệm về số liệu, việc ghi sổ, ký duyệt, nộp báo cáo và tờ khai thuế thuộc về doanh nghiệp sử dụng và những người lập, ký trong doanh nghiệp đó.
- VAB không thay thế tư vấn chuyên môn về kế toán, thuế hoặc kiểm toán.

## Giấy phép

VAB dùng giấy phép GNU Affero General Public License, phiên bản 3 hoặc mới hơn (AGPL-3.0-or-later). Xem tệp [LICENSE](LICENSE).

© 2026 người phát triển VAB
