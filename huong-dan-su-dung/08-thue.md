# 8. Thuế

**Nguyên tắc:** tờ khai chỉ lấy số liệu từ **sổ đã ghi**. Số liệu trên Cổng thông tin hóa đơn chỉ dùng để đối chiếu. Hóa đơn có trên Cổng không đương nhiên được khấu trừ.

**Trước khi nộp bất kỳ tờ khai nào:** kế toán trưởng hoặc chuyên gia thuế kiểm tra lại từng chỉ tiêu. Chương này mô tả cách VAB tính, không thay thế việc kiểm tra thuế.

## 8.1 Bảng kê hóa đơn đầu vào và đầu ra

- Bảng kê hóa đơn mua vào lấy từ các dòng chứng từ mua đã ghi.
- Bảng kê hóa đơn bán ra lấy từ chứng từ bán đã ghi.
- **Lưu ý nghiêm trọng:** bảng kê hóa đơn bán ra hiện bỏ sót chứng từ trả lại và giảm giá có hóa đơn điều chỉnh. Ô "lệch sổ" có thể báo sai vì so với sổ đã tính cả bút toán khấu trừ. Trước khi khai, đối chiếu bảng kê với danh sách hóa đơn điều chỉnh bằng tay.
- Hóa đơn nhập qua phiếu chi và phiếu kế toán có thể không hiện trong bảng kê. Kiểm tra đủ số hóa đơn trước khi khai.
- Trên giao diện hiện tại, hộp hóa đơn đầu vào (nhập tệp XML, đối chiếu với Cổng) có thể chưa có.

## 8.2 Khấu trừ thuế giá trị gia tăng

- VAB tổng hợp thuế đầu vào đã ghi sổ để khấu trừ theo kỳ.
- Mẫu 2 (hóa đơn bán hàng) và mẫu 6 (phiếu xuất kho) không tạo thuế đầu vào.
- Ba trường hợp sau cần chuyên gia thuế xác nhận cách ghi chỉ tiêu trên tờ khai, và VAB hiện chưa thể hiện đủ trạng thái:
  - thuế đầu vào không đủ điều kiện khấu trừ;
  - trả chậm chưa đến hạn;
  - hóa đơn bị sót của kỳ đã nộp tờ khai.
- Ngưỡng 5 triệu đồng thanh toán tiền mặt (mục 4.2) cần chuyên gia thuế xác nhận có tính trên giá đã gồm thuế hay không.

## 8.3 Tờ khai 01/GTGT

- Lập tờ khai theo kỳ từ bảng kê và khấu trừ đã ghi sổ.
- Trên bản hiện tại, chỉ tiêu tổng thuế đầu vào và chỉ tiêu thuế đủ điều kiện khấu trừ đang được cộng theo cùng một cách. Chỉ tiêu thuế đủ điều kiện khấu trừ chỉ nên lấy phần được khấu trừ. Chờ bản sửa; kiểm tra từng chỉ tiêu trước khi nộp.
- Chưa xuất tệp XML để nộp. Cần cách khác để nộp tờ khai; kiểm lại với bộ phận kê khai.
- Kiểm tra số trên tờ khai với sổ thuế GTGT (S61-DN) trước khi nộp.

## 8.4 Tờ khai 03/TNDN

- Có thuế thu nhập doanh nghiệp tạm tính theo quý.
- Chưa xuất tệp XML để nộp.

## 8.5 Tờ khai 05/KK-TNCN và 05/QTT-TNCN

- Có tờ khai khấu trừ và quyết toán thuế thu nhập cá nhân, lấy từ bảng lương (mục 7.4).
- Trên giao diện hiện tại, màn tờ khai thu nhập cá nhân có thể chưa có. Tờ khai chưa xuất được tệp để nộp.

## 8.6 Hóa đơn điện tử và đối chiếu với Cổng

- VAB không phát hành hóa đơn điện tử. Hóa đơn bán ra phát hành bằng công cụ khác.
- Chưa có tích hợp tự động với công cụ hóa đơn hoặc Cổng hóa đơn điện tử trong bản này.

## 8.7 Lưu ý khi làm thuế

- Thuế GTGT đầu ra chỉ ghi khi đã có hóa đơn (mục 4.5). Không ghi thuế đầu ra cho hàng đã giao nhưng chưa có hóa đơn.
- Hóa đơn bị thay thế hoặc hủy phải được xử lý bằng chứng từ điều chỉnh. Không sửa số trực tiếp trên chứng từ đã ghi.
- Trước khi khóa kỳ, rà soát bảng kê và tờ khai với sổ cái (mục 9.4).
