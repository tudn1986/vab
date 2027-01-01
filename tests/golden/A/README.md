# Bộ dữ liệu vàng A (BẢN NHÁP, CHƯA KÝ)

Trạng thái: **DRAFT, chờ Kế toán trưởng (KTT) soát và ký.** Chưa được dùng làm căn cứ nghiệm thu.

Đặc điểm: doanh nghiệp thương mại, một tiền tệ (VND), thuế GTGT 10% khấu trừ, kỳ tháng 01/2026.
Dữ liệu hoàn toàn tổng hợp. Tên, mã số thuế và số tiền đều là giả. Không có dữ liệu của khách hàng thật.

## Cấu trúc

| Đường dẫn | Nội dung |
| --- | --- |
| `input/accounts.csv` | Danh mục tài khoản dùng trong bộ |
| `input/parties.csv` | Đối tượng (1 khách, 1 nhà cung cấp) |
| `input/opening.csv` | Số dư đầu kỳ 01/01/2026, tổng Nợ = tổng Có = 820.000.000 |
| `input/vouchers.csv` | 14 chứng từ, mỗi dòng là một dòng bút toán |
| `expected/*.csv` | Kết quả kỳ vọng, sinh bởi `../tools/compute_expected.py` |
| `GIAI-THICH.md` | Phiếu giải thích cách tính từng số quan trọng |
| `BB-KTT-GOLDEN-A-CHUA-KY.md` | Mẫu biên bản ký, đang để trống chữ ký |

## Nguồn của kết quả kỳ vọng

`compute_expected.py` chỉ dùng thư viện chuẩn Python, đọc đầu vào CSV, không gọi và không đọc mã VAB.
Nhờ vậy kiểm thử không bị vòng lặp. Tuy nhiên script do agent viết, nên **KTT phải đối chiếu với bảng tính riêng của mình trước khi ký**.
Sau khi ký, không sửa tệp. Muốn đổi phải lập bản mới và biên bản mới.

## Chưa có trong bộ A

- Báo cáo B01, B02 theo đúng mã chỉ tiêu TT99: cần KTT điền cột chỉ tiêu, vì bảng ánh xạ tài khoản sang chỉ tiêu thuộc gói quy tắc do KTT ký.
- Thuế TNDN tạm tính và bút toán 821: bộ A cố ý bỏ qua, lợi nhuận kết chuyển là lợi nhuận trước thuế.
- Hóa đơn điện tử, tờ khai XML: thuộc phần chuyên gia thuế.
- Chứng từ bị đảo, ngoại tệ, đối trừ: thuộc bộ B.
