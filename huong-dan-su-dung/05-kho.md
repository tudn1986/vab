# 5. Kho và giá thành

## 5.1 Mặt hàng và kho

Tạo mặt hàng và kho trước khi lập phiếu. Chi tiết các trường ở [mục 2.3](02-danh-muc.md#23-mặt-hàng-và-kho).

## 5.2 Nhập, xuất, chuyển kho

- **Phiếu nhập kho:** hàng mua về, hàng sản xuất xong, hàng trả lại từ khách. Thường lập từ chứng từ mua hàng theo cách **Nhập kho** (mục 4.3).
- **Phiếu xuất kho:** xuất bán, xuất dùng nội bộ. Giá vốn tính theo phương pháp của mặt hàng.
- **Phiếu chuyển kho:** chuyển giữa hai kho.
- Trên giao diện web, mỗi phiếu kho hiện chỉ có một mặt hàng.
- Phiếu xuất kho và phiếu chuyển kho có thể bị ghi trùng trong một số trường hợp. Kiểm danh sách phiếu sau mỗi lần lập, và không lập lại khi chưa thấy kết quả. Trước khi khóa kỳ, đối chiếu kho với sổ cái (mục 5.6).
- Hàng bán bị trả lại chưa tự nhập lại kho trên thẻ kho (mục 4.7).

## 5.3 Tồn kho đầu kỳ

Tồn kho đầu kỳ nhập theo mặt hàng, kho, số lượng, giá trị và ngày. Phần này còn nhiều hạn chế:

- Nhập nhiều lần cho cùng mặt hàng và kho thì **cộng dồn**, không thay thế. Nhập lại có thể làm tồn đầu bị gấp đôi.
- Ngày nhập chưa được kiểm. Có thể nhập ngày trước ngày bắt đầu sổ, hoặc vào kỳ đã khóa.
- Chưa có nút sửa hoặc hủy một dòng tồn đầu nhập sai.
- Tổng hợp tồn có thể đưa số đầu kỳ vào cột nhập.

Cách làm an toàn:

1. Nhập tồn đầu **một lần**, đúng ngày bắt đầu sổ, trước khi có phát sinh kho.
2. Sao lưu trước khi nhập (chương 1, mục 1.5).
3. Sau khi nhập, đối chiếu kho với sổ cái (mục 5.6).
4. Nếu sai, báo kỹ thuật. **Không tự nhập bù**, vì sẽ càng làm lệch số liệu.

## 5.4 Tính giá xuất kho

- Phương pháp tính giá được chọn ở danh mục mặt hàng. Kiểm tra danh sách phương pháp trên bản đang dùng.
- Báo cáo **tuổi tồn kho** tính theo FIFO có trong báo cáo quản trị (chương 10).
- Báo cáo **tồn kho theo lô** có trong báo cáo quản trị.

## 5.5 Kiểm kê kho

- Lập và chốt biên bản kiểm kê, so số thực tế với sổ, rồi ghi chênh lệch.
- Trên giao diện hiện tại, mỗi lần kiểm kê chỉ một mặt hàng.

## 5.6 Đối chiếu kho với sổ cái

- **Đối chiếu kho với sổ cái** là báo cáo quan trọng nhất của kho. Với mỗi nhóm tài khoản hàng tồn (152, 153, 155, 156), báo cáo so tổng giá trị tồn trong sổ kho với số dư sổ cái.
- Chênh lệch khác 0 nghĩa là có lỗi ở một trong hai bên. Tìm nguyên nhân trước khi khóa kỳ.
- Chạy báo cáo này sau mỗi lần nhập tồn đầu, sau mỗi lần kiểm kê và trước khi khóa kỳ.

## 5.7 Giá thành

- Có tập hợp và phân bổ chi phí, báo cáo giá thành theo công trình, hợp đồng.
- Thẻ tính giá thành sản phẩm, dịch vụ (mẫu S37-DN) chưa đúng mẫu theo quy định. Xem chương 10.

## 5.8 Hạn chế

- Sửa thông tin mặt hàng và kho sau khi đã có số liệu: chưa đầy đủ.
- Phiếu lắp ráp và nhóm vật tư hàng hóa: chưa có trên giao diện web.
- Thủ kho là vai trò riêng: chưa có.
