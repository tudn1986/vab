# Bộ B: mua, bán, kho, công nợ, thuế GTGT, ngoại tệ, kết chuyển (tháng 01/2026)

Lấy từ ca GOLD-B của hồ sơ audit ngày 29/12/2026. Số tính tay dưới đây là số của hồ sơ audit; `bo_mau.py` bắt
`tinh.py` phải ra đúng các số này.

| Số | Cách tính |
| --- | --- |
| Giá vốn lần bán 120 cái | (10.000.000 + 13.000.000) / 200 × 120 = 13.800.000 |
| Giá vốn thuần | 13.800.000 − 1.150.000 (hàng trả lại) = 12.650.000 |
| Tồn H1 | 90 cái, 10.350.000 |
| Doanh thu thuần | 24.000.000 − 2.000.000 = 22.000.000 |
| Tiền gửi | 800.000.000 + 20.000.000 − 15.000.000 + 1.000 USD × 25.400 = 830.400.000 |
| Lãi tỷ giá | 1.000 USD × (25.400 − 25.000) = 400.000 |
| Lãi trước thuế | 9.350.000 + 400.000 − 5.000.000 + 25.000.000 = 29.750.000 |
| [25] | 1.000.000 + 1.300.000 + 500.000 = 2.800.000 |

Hóa đơn dịch vụ 5.500.000 đồng trả tiền mặt vẫn được khấu trừ trong bộ này. Từ 5 triệu đồng, điều kiện khấu trừ cần
chứng từ thanh toán không dùng tiền mặt. Theo quyết định ngày 30/12/2026, VAB chỉ là công cụ tổng hợp, kế toán quyết
định: người lập không đánh dấu "không được khấu trừ" nên VAB khấu trừ và cảnh báo, không tự loại. Phần cho kế toán
tích chọn điều kiện khấu trừ trên bảng kê là yêu cầu VAB-REQ-002.
