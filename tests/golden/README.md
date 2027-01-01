# Bộ kiểm số liệu (VAB-GOV-002, phiếu PGV-26)

So mọi chỉ tiêu báo cáo của VAB với một bảng tính độc lập, mỗi lần gộp mã. Không đợi chữ ký: theo quyết định
ngày 30/12/2026, số đúng do bảng tính độc lập và bộ sổ sinh tự động xác định.

```
bash tests/golden/chay.sh        # 20 bộ sinh mới (khi gộp mã)
bash tests/golden/chay.sh 500    # khi phát hành
```

## Gồm những gì

| Đường dẫn | Nội dung |
| --- | --- |
| `tools/tinh.py` | Bảng tính độc lập: tự định khoản từ sự kiện nghiệp vụ, tính số dư, B01, B02, B03, 01/GTGT, giá vốn, khấu hao, lương, thuế TNCN. Chỉ dùng Python chuẩn, không đọc, không gọi mã VAB |
| `tools/chuyen.py` | Đổi sự kiện thành lời gọi API. Không tính số |
| `tools/sinh.py` | Sinh bộ sổ ngẫu nhiên theo hạt giống: cùng hạt giống ra đúng bộ cũ |
| `tools/bo_mau.py` | Bộ A đến F và ví dụ Thông tư 45; kiểm bảng tính khớp số tính tay trước khi ghi `bo.json` |
| `A/`, `B/`, `C/`, `D/`, `E/`, `F/`, `TT45/` | Mỗi bộ một `bo.json`: sự kiện, lời gọi API, kết quả mong đợi |
| `luu/` | Bộ sổ giữ lại từ những lần lệch |
| `lech-da-biet.csv` | Chỗ lệch đã biết, mỗi dòng ghi mã lỗi và phiếu sẽ sửa |
| `CAN-CU.md` | Căn cứ của từng cách tính, và phần chưa phủ |
| `cai_loi.py` | Cài 15 lỗi có chủ ý vào bản thử để đo độ nhạy |
| `../../crates/vab-testkit/tests/it/golden_a.rs` | Nhập từng bộ vào VAB (trong tiến trình) và so |

## Quy tắc luôn đúng được kiểm

- Nợ bằng Có; tổng tài sản bằng tổng nguồn vốn (khi tiền âm thì lệch đúng bằng phần âm); tiền cuối kỳ của B03 bằng B01.
- Từng tháng của B02 khớp bảng tính, và các tháng cộng lại bằng cả kỳ.
- Kết chuyển không đổi B02.
- Ghi rồi hủy một chứng từ, tách một dòng thành hai, nhập chứng từ theo thứ tự khác: báo cáo không đổi.

## Khi bộ kiểm báo đỏ

1. Xem dòng `bộ | báo cáo mã: VAB x | bảng tính y`. Bộ sổ nằm ở `target/golden-lech/`.
2. VAB sai: ghi lỗi mới, thêm một dòng vào `lech-da-biet.csv` kèm phiếu sẽ sửa, chép bộ sổ vào `luu/`.
3. Bảng tính sai: sửa `tools/tinh.py`, ghi căn cứ vào `CAN-CU.md`, chạy lại `python3 tools/bo_mau.py`.
4. Không sửa đáp số bằng tay. `chay.sh` so lại `bo.json` với bảng tính và đỏ nếu khác.

Cột `vab_bang` trong `lech-da-biet.csv` là tên một số phụ của bảng tính. Dòng chỉ bỏ qua chỗ lệch khi VAB ra
đúng số đó, nên VAB sai thêm kiểu khác vẫn đỏ.

## Giới hạn

Hai cách tính cùng hiểu sai một quy định thì vẫn khớp nhau. Bộ kiểm không thay việc kế toán trưởng soát căn cứ.
