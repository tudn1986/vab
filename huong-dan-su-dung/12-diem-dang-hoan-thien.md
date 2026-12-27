# 12. Những điểm đang hoàn thiện

Chương này liệt kê các lỗi và hạn chế đã biết, cùng cách làm tạm trong lúc chờ sửa.

**Mức độ:**

- **Cao:** làm sai số liệu, sai thuế hoặc sai báo cáo nộp cơ quan.
- **Trung bình:** làm chậm, dễ nhầm, hoặc phải làm tay thêm bước.
- **Thấp:** khó chịu nhưng không ảnh hưởng số liệu.

## 12.1 Lỗi ảnh hưởng số liệu, thuế, báo cáo

| Mức | Vấn đề | Cách làm tạm |
|---|---|---|
| Cao | Bảng kê hóa đơn bán ra bỏ sót chứng từ trả lại và giảm giá có hóa đơn điều chỉnh. | Đối chiếu bảng kê với danh sách hóa đơn điều chỉnh bằng tay trước khi khai. |
| Cao | Nhập số dư đầu thay thế toàn bộ, không xem trước. Nhập lại làm đảo bút toán cũ. | Nhập một tệp duy nhất, sao lưu trước, kiểm tổng Nợ và Có. |
| Cao | Tồn đầu kho cộng dồn khi nhập lại; ngày không được kiểm; không sửa hoặc hủy được dòng sai. | Nhập một lần đúng ngày bắt đầu sổ. Đối chiếu kho với sổ cái. |
| Cao | Hàng bán bị trả lại không có dòng nhập lại trên thẻ kho; giá vốn không giảm. | Kiểm thẻ kho và giá vốn sau mỗi lần trả lại. Kế toán trưởng quyết định bút toán điều chỉnh. |
| Cao | Mua hàng bị trả lại chưa giảm tồn kho. | Kế toán trưởng quyết định phiếu điều chỉnh. |
| Cao | B01 và B03 chưa đúng ở một số chỉ tiêu: phân loại ngắn hạn và dài hạn, số ngược chiều, thanh lý, giao dịch không dùng tiền. | Kế toán trưởng đối chiếu từng chỉ tiêu với sổ. Không nộp số tự động khi chưa đối chiếu. |
| Cao | Mẫu báo cáo tài chính còn DRAFT. Kiểm tra B01 và B03 khi khóa kỳ chỉ là cảnh báo. | Đối chiếu từng mã số với văn bản hiện hành, rồi kế toán trưởng ký mẫu. |
| Trung bình | "Kết quả chưa kết chuyển" cộng cả chi phí sản xuất dở dang. | Không lập B01 trước khi kết chuyển 621 đến 627. |
| Trung bình | Cột "đầu năm" của B01 tính theo ngày trước kỳ, không theo năm tài chính. | Chỉ so sánh B01 ở đầu năm. |
| Trung bình | Cách đánh giá lại tỷ giá chưa thống nhất (qua tài khoản 4131 hay ghi thẳng). | Kế toán trưởng quyết định chính sách trước khi dùng. |
| Trung bình | Hóa đơn công nợ đầu kỳ không dùng để tính tuổi nợ và đối trừ. | Theo dõi tuổi nợ đầu kỳ bằng bảng tính riêng. |
| Trung bình | Năm mới chưa có kỳ trong phần mềm thì chưa ghi được chứng từ của năm đó. | Tạo kỳ năm mới trước khi cần. Báo kỹ thuật nếu gặp. |
| Trung bình | Nhập lại số dư đầu không đối chiếu với phát sinh đã ghi. | Không nhập lại sau khi đã có phát sinh, trừ khi kế toán trưởng duyệt. |
| Trung bình | Có thể nhập số dư đầu cho tài khoản doanh thu và chi phí (loại 5–9). | Không nhập số dư đầu vào loại 5–9. |
| Trung bình | Chặn chi vượt quỹ mặc định tắt. Khi bật, chỉ kiểm tổng 111. | Bật kiểm soát và theo dõi quỹ ngoại tệ bằng tay. |
| Trung bình | Khấu hao tính theo tháng, không theo ngày. | Ghi chú trong chính sách khấu hao. |
| Trung bình | Mở tài khoản con cho tài khoản đã có số dư không tự chuyển số dư. | Lập phiếu kế toán chuyển số dư ngay sau khi mở. |
| Trung bình | Chứng từ mua bán chưa có ô nhập ngoại tệ. | Hạch toán ngoại tệ qua phiếu kế toán. |
| Trung bình | Ghi tăng tài sản và công cụ chỉ lập thẻ, không sinh bút toán. | Lập phiếu kế toán ghi nguyên giá, rồi đối chiếu thẻ với sổ cái. |
| Trung bình | Ghi sổ hàng loạt chưa có ở danh sách mua, bán và kho. | Ghi từng chứng từ. |
| Cao | Cột Diễn giải trống trên một số sổ (S07, S08, S35, S36, S03a và sổ theo Thông tư 58). | Đối chiếu diễn giải trên chứng từ gốc. Kiểm lại trên bản đang dùng. |
| Trung bình | Dòng tổng của danh sách thu và chi cộng cả phiếu nháp và phiếu đã hủy. | Không dùng dòng tổng; tự cộng từ danh sách đã lọc. |
| Trung bình | Sáu đường dẫn mở nhầm báo cáo (B02, B03 mở B01; S35, S36 mở S03a1; sổ cái TK 131, 331 mở TK 111). | Mở báo cáo từ menu, không bấm đường dẫn trong danh sách. |
| Trung bình | In A4 dọc cắt mất cột tiền ở sổ nhật ký chung và bảng cân đối tài khoản. | In khổ ngang hoặc xuất Excel. |
| Cao | Sổ S07, S08 sắp theo cột khác thì cột Tồn mất ý nghĩa. "So sánh hai kỳ" sắp lẫn dòng Cộng. | Không sắp theo cột khi cần số tồn đúng. Đối chiếu dòng Cộng bằng tay. |
| Trung bình | Phiếu xuất kho và phiếu chuyển kho có thể bị ghi trùng. | Kiểm danh sách phiếu sau mỗi lần lập. Không lập lại khi chưa thấy kết quả. |
| Trung bình | Hủy phiếu kho chưa đủ trong mọi trường hợp. | Báo kỹ thuật. Không xóa dữ liệu đã ghi. |

## 12.2 Lỗi giao diện và thao tác

| Mức | Vấn đề | Cách làm tạm |
|---|---|---|
| Cao | Không đổi được kỳ kê khai thuế GTGT sau khi tạo dữ liệu. | Chọn đúng khi tạo. Sai thì báo kỹ thuật. |
| Cao | Không đặt lại mật khẩu cho người khác trên giao diện và API. | Nhờ người quản trị kỹ thuật bằng công cụ dòng lệnh. |
| Cao | Một số bản giao diện chặn mã số thuế 12 chữ số. | Chờ bản sửa. Không tự lách. |
| Trung bình | Người ký trong thông tin doanh nghiệp không dùng khi in. | Kiểm tra người ký trên bản in trước khi gửi. |
| Trung bình | Một số ô nhập không có nơi nào đọc: đơn giá, thuế suất mặc định, tài khoản doanh thu và chiết khấu, kho ngầm định, tồn tối thiểu, nợ tối đa. | Không nhập số liệu vào các ô này. |
| Trung bình | Ô "phòng ban, tổ" của nhân viên đọc nhầm từ nhóm nhân viên. | Thống nhất cách dùng trước khi lập bảng lương. |
| Trung bình | Tài khoản 3388 của chính sách số dư đầu không hiện trên giao diện và không đổi được. | Báo kỹ thuật. |
| Trung bình | Hộp nhập vật tư và khách hàng, nhà cung cấp cao hơn màn hình; nút Cất có thể nằm ngoài màn. | Thu nhỏ trình duyệt hoặc dùng màn hình lớn hơn. Báo kỹ thuật. |
| Trung bình | Một số tab và danh mục bị khuất ở màn hình 1366×768. | Dùng màn hình lớn hơn, hoặc thu nhỏ trình duyệt. |
| Trung bình | Danh sách chưa lọc theo cột, không ghim cột, không phân trang sắp xếp được, không lưu mẫu hiển thị. | Xuất Excel để lọc và sắp xếp. |
| Trung bình | Dòng danh sách cao, sổ và báo cáo chỉ hiện 5 đến 6 dòng trên màn hình nhỏ. | Dùng màn hình lớn, hoặc thu nhỏ trình duyệt. |
| Trung bình | Quyền quản trị dữ liệu có toàn quyền, không bị ma trận quyền hạn chế. | Giới hạn số người có vai trò này. |
| Trung bình | Một số màn chưa có trên giao diện web: lương, tài sản và công cụ, kiểm kê quỹ, đối chiếu sao kê, ngoại tệ, tờ khai thu nhập cá nhân. | Kiểm lại trên bản đang dùng. Nếu chưa có, dùng bản có màn đó hoặc báo kỹ thuật. |
| Trung bình | Mã đối tượng theo mã số thuế chưa có trên một số bản giao diện. | Nhập mã đối tượng theo quy ước đã thống nhất trong công ty, và ghi chú MST. |
| Trung bình | Chưa có sao lưu định kỳ trên bản đang chạy. | Sao lưu thủ công trước khi khóa kỳ, khóa năm, và cuối mỗi buổi làm việc. |
| Trung bình | Chưa xuất tệp XML để nộp tờ khai, chưa xuất PDF. | Dùng Excel. Cần cách nộp khác (kiểm lại với bộ phận kê khai). |
| Thấp | Thủ kho là vai trò riêng: chưa có. | Quản lý thủ kho theo quy trình nội bộ, ngoài phần mềm. |
| Thấp | Các ô của danh mục mặt hàng và đối tượng chưa được đọc (mục 2.3, 2.6). | Không nhập số liệu vào ô chưa dùng. |

## 12.3 Chưa làm, hoãn, hoặc ngoài phạm vi

**Hoãn:** nhập khẩu, nhà thầu nước ngoài, hàng đang đi đường, trả tiền một phần, tách màn Mua và Bán, chi trả thu nhập vãng lai, đối trừ chứng từ, báo cáo lưu chuyển tiền tệ giữa niên độ.

**Ngoài phạm vi hiện tại:** phát hành hóa đơn điện tử, nộp thuế điện tử, ngân hàng điện tử qua API, sàn thương mại điện tử, email, lịch, chat, hồ sơ nhân sự, ứng dụng di động.

## 12.4 Báo lỗi

Khi gặp lỗi, ghi lại:

1. Tên màn hình và đường dẫn trên menu.
2. Số chứng từ, kỳ và đối tượng liên quan (không gửi số liệu thật qua kênh công khai).
3. Ảnh chụp màn hình có che thông tin nhạy cảm.
4. Phiên bản VAB, dòng chân trang của màn đăng nhập.
5. Các bước đã làm, và kết quả khác với mong đợi ở đâu.
