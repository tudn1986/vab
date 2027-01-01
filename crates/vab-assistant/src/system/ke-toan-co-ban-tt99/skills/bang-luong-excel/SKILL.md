---
name: bang-luong-excel
description: >
  Lập chứng từ nháp hạch toán lương, các khoản trích theo lương và thuế TNCN từ bảng lương Excel.
  Dùng khi người dùng đính kèm bảng lương (xlsx, xls) và muốn hạch toán chi phí lương tháng.
license: Proprietary
allowed-tools: doc_excel tim_nhan_vien tim_tai_khoan tinh_trich_theo_luong doi_chieu_tong tinh_tong kiem_tra_trung lap_nhap_bang_luong lap_nhap_chung_tu
metadata:
  vab-version: "1.0.0"
  vab-che-do: TT99
  vab-dau-vao: xlsx xls
  vab-dau-ra: chung-tu-nhap
---

# Hạch toán bảng lương từ Excel

## Các bước

1. Đọc danh sách trang bằng `doc_excel` (không ghi `trang`), chọn trang bảng lương, rồi đọc từng đoạn tối đa 200 dòng.
2. Xác định các cột: bộ phận, lương đóng bảo hiểm, tổng thu nhập, bảo hiểm người lao động, thuế TNCN, thực lĩnh,
   và dòng tổng cộng của bảng. Họ tên, số định danh đã được che; chỉ dùng mã nhân viên và bộ phận.
3. Nếu bảng không có cột bộ phận, tra `tim_nhan_vien` theo mã để biết bộ phận và tài khoản chi phí.
4. Nhóm theo bộ phận. Tài khoản chi phí: trực tiếp sản xuất 622, quản lý phân xưởng 627, bán hàng 641,
   quản lý doanh nghiệp 6421. Dùng `tim_tai_khoan` để chọn tài khoản chi tiết nhất đang dùng.
5. Cộng lương từng nhóm bằng `tinh_tong` (không tự cộng). Đối chiếu tổng các nhóm với ô tổng của bảng bằng
   `doi_chieu_tong`; nếu lệch thì dừng và báo người dùng ô lệch.
6. Tính trích theo lương bằng `tinh_trich_theo_luong` với lương đóng bảo hiểm của từng nhóm.
7. Gọi `kiem_tra_trung` với tệp và ngày cuối tháng.
8. Lập bằng `lap_nhap_bang_luong` (ngày cuối tháng của bảng lương):
   - Chi phí lương: Nợ 622/627/641/6421, Có 334, nguồn là tổng lương của nhóm.
   - Trích phần doanh nghiệp: Nợ tài khoản chi phí của nhóm, Có 3382 (KPCĐ), 3383 (BHXH), 3384 (BHYT), 3386 (BHTN),
     nguồn là kết quả `KQn.<nhóm>.dn_<khoản>`.
   - Trừ lương phần người lao động: Nợ 334, Có 3383/3384/3386, nguồn `KQn.<nhóm>.nld_<khoản>`.
   - Thuế TNCN khấu trừ: Nợ 334, Có 3335, nguồn là ô tổng thuế TNCN của bảng.
   Có thể lập một chứng từ cho lương và trích theo lương, một chứng từ cho phần khấu trừ.
9. Diễn giải dạng "Hạch toán lương tháng MM/YYYY – bộ phận …". Không ghi họ tên nhân viên vào diễn giải.
10. Kết thúc bằng `xem_truoc`, nói ngắn gọn tổng lương, số chứng từ và các kiểm tra chưa đạt.

## Khi thiếu thông tin

- Không rõ tháng lương: hỏi bằng `hoi_nguoi_dung` với các tháng gần nhất.
- Không rõ bộ phận của một nhóm: hỏi người dùng chọn 622, 627, 641 hay 6421.
