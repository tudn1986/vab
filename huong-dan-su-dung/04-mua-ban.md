# 4. Mua hàng và bán hàng

Màn **Chứng từ mua bán** (trước đây gọi là "Lập hóa đơn") ghi nhận nghiệp vụ mua và bán theo chứng từ gốc. **VAB không phát hành hóa đơn điện tử.** Hóa đơn bán ra được lập ở công cụ khác rồi ghi nhận trong VAB.

## 4.1 Mở màn và chọn chiều

- Trường đầu tiên của chứng từ là **chiều**: Mua hoặc Bán. Tiêu đề vùng nhập đổi theo chiều.
- Đổi chiều sẽ xóa các trường phụ thuộc chiều: đối tượng, tài khoản và nghiệp vụ. Kiểm lại dữ liệu đã nhập trước khi đổi.
- Chọn cách ghi cho từng dòng mua (mục 4.3).

## 4.2 Thanh toán

- Chọn một hình thức thanh toán cho cả chứng từ:
  - **Ghi công nợ:** 131 khi bán, 331 khi mua.
  - **Tiền mặt:** chọn quỹ tiền cụ thể.
  - **Tiền gửi:** chọn tài khoản ngân hàng cụ thể.
- Khi mua và thanh toán tiền mặt có tổng từ 5 triệu đồng trở lên, VAB cảnh báo và gợi ý đổi hình thức hoặc nêu lý do. Không cảnh báo khi ghi công nợ.
- Trả một phần, hoặc chia thanh toán nhiều lần trên một chứng từ: chưa hỗ trợ.

## 4.3 Cách ghi của dòng mua

Mỗi dòng mua có cột **Cách ghi** với ba giá trị. Đây là cách VAB hạch toán dòng mua.

| Cách ghi | Mã hàng, kho | Tài khoản nợ | Ghi chú |
|---|---|---|---|
| **Nhập kho** | Bắt buộc mã hàng, kho và số lượng. Sinh phiếu nhập kho. | Tài khoản kho của mặt hàng (152, 153, 156…). Hiện rõ trên dòng. | VAB từ chối tài khoản khác. Muốn đổi, đổi trong danh mục mặt hàng (mục 2.3). |
| **Dùng ngay** | Mã hàng và số lượng không bắt buộc (chỉ để thống kê). Không qua kho, không sinh phiếu nhập. | Người ghi sổ chọn: ví dụ 621, 627, 641, 642, 154, 241, 242. | Không được chọn 111, 112, 131, 331. |
| **Dịch vụ** | Không gắn kho. | Người ghi sổ chọn tài khoản chi phí hoặc tài sản. | Không được chọn 331 (công nợ). |

Lưu ý:

- Chế độ Nhập kho chỉ chấp nhận đúng tài khoản kho của mặt hàng. Dòng có tài khoản khác bị từ chối kèm thông báo cụ thể.
- Thuế GTGT đầu vào của dòng **Dùng ngay** vẫn được khấu trừ như thường.
- Hàng đang đi đường (tài khoản 151) chưa được hỗ trợ.
- Chế độ Dùng ngay chưa có tài khoản chi phí mặc định theo mặt hàng. Người ghi sổ chọn tài khoản chi phí trên từng dòng.

## 4.4 Tiền thuế trên dòng

- **Tiền thuế** tự tính = tiền hàng × thuế suất của dòng. VAB làm tròn từng dòng (nửa lên), rồi cộng theo nhóm thuế suất và tài khoản thuế.
- Có thể **sửa tay** tiền thuế. VAB lưu dấu sửa tay và ghi nhật ký. Nếu chênh lệch vượt ngưỡng, VAB yêu cầu nêu lý do; không chặn. Ngưỡng là mức lớn hơn trong hai giá trị: 10 đồng, hoặc 1 đồng nhân số dòng, tính cho mỗi nhóm thuế suất.
- Tài khoản thuế:
  - Bán: 33311.
  - Mua hàng hóa, dịch vụ: 1331.
  - Mua tài sản cố định, hoặc tài khoản nợ thuộc nhóm 21x và 241: 1332.
- Có cờ **Không khấu trừ** theo từng dòng, dùng cho khoản chi không được khấu trừ thuế.
- VAB chưa lưu dấu sửa tay thành trường riêng, nên khi kiểm tra trước khóa sổ cần đối chiếu bằng tay.
- Thuế suất mặc định của mặt hàng chưa được đọc khi lập chứng từ (mục 2.6).

## 4.5 Chứng từ gốc và bán chưa có hóa đơn

- Trường **Chứng từ gốc** ghi loại chứng từ đi kèm (hóa đơn GTGT, hóa đơn bán hàng, bảng kê…).
- Thuế GTGT đầu ra chỉ ghi khi đã có hóa đơn. Hóa đơn lập theo thời điểm chuyển giao quyền sở hữu hoặc quyền sử dụng hàng hóa, dịch vụ, không phụ thuộc việc đã thu tiền hay chưa. Vì vậy VAB không có "thuế đầu ra tạm" cho trường hợp giao hàng trước, xuất hóa đơn sau.
- Khi bán có xuất kho mà chứng từ gốc không phải hóa đơn, VAB cảnh báo khi ghi.

## 4.6 Báo giá và đơn hàng

- VAB hỗ trợ báo giá, chốt báo giá, lập đơn bán và đơn mua.
- Báo cáo **Tình hình thực hiện đơn hàng** (đã giao, chưa giao, chưa lập hóa đơn) có trong menu báo cáo.
- Trên giao diện hiện tại, một số chức năng báo giá và thu tiền theo hóa đơn có thể chưa đầy đủ. Kiểm tra trên bản đang dùng.

## 4.7 Hàng trả lại và giảm giá

- **Bán hàng bị trả lại** và **giảm giá** lập bằng chứng từ điều chỉnh trên màn Chứng từ mua bán.
- Khi hàng bán bị trả lại, thẻ kho chưa có dòng nhập lại hàng và giá vốn chưa giảm. Sau mỗi lần trả lại, kiểm tra thẻ kho và giá vốn; nếu chưa đúng, báo kỹ thuật và kế toán trưởng quyết định bút toán điều chỉnh.
- **Mua hàng bị trả lại** chưa giảm tồn kho. Kế toán trưởng quyết định phiếu điều chỉnh.
- **Lưu ý nghiêm trọng về thuế:** bảng kê hóa đơn bán ra hiện bỏ sót chứng từ trả lại và giảm giá có hóa đơn điều chỉnh. Xem mục 8.1.

## 4.8 Công nợ, tuổi nợ, ngoại tệ

- Báo cáo **công nợ** theo đối tượng và **tuổi nợ** có sẵn. Công nợ hai chiều có ở báo cáo quản trị (chương 10).
- **Hóa đơn công nợ đầu kỳ** (nhập trong số dư đầu) chưa được đưa vào tuổi nợ và đối trừ. Xem mục 9.3.
- **Đối trừ chứng từ** (bù trừ khoản thu và khoản chi của cùng một đối tượng): chưa đầy đủ.
- **Ghi sổ hàng loạt:** có ở danh sách chứng từ chung. Danh sách mua, bán và kho chưa có ô chọn nhiều dòng.
- **Ngoại tệ trên chứng từ mua bán:** chứng từ chưa có ô nhập loại tiền và tỷ giá trên giao diện.

## 4.9 Chưa hỗ trợ

- Nhập khẩu, nhà thầu nước ngoài, hàng đang đi đường (tài khoản 151), trả tiền một phần.
- Phát hành hóa đơn điện tử, ngân hàng điện tử, sàn thương mại điện tử: ngoài phạm vi của VAB.
