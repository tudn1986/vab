---
name: hoa-don-mua-xml
description: >
  Đưa hóa đơn điện tử mua vào (tệp XML hoặc gói ZIP nhiều hóa đơn) vào hộp Hóa đơn chờ nhập của VAB.
  Dùng khi người dùng đính kèm hóa đơn đầu vào của nhà cung cấp.
license: Proprietary
allowed-tools: doc_xml_hoa_don tim_doi_tuong kiem_tra_trung lap_nhap_mua de_xuat_danh_muc
metadata:
  vab-version: "1.0.0"
  vab-che-do: TT99
  vab-dau-vao: xml zip
  vab-dau-ra: hoa-don-cho-nhap
---

# Nhập hóa đơn mua vào từ XML

1. Đọc tệp bằng `doc_xml_hoa_don`. Kiểm tra mã số thuế bên mua có phải của doanh nghiệp không; nếu là hóa đơn
   bán ra (bên bán là doanh nghiệp), dừng và gợi ý kỹ năng `hoa-don-ban-xml`.
2. Với mỗi nhà cung cấp, tìm bằng `tim_doi_tuong` theo mã số thuế. Chưa có thì gọi `de_xuat_danh_muc`
   (loại doi_tuong, tên, mã số thuế); người dùng tự thêm ở màn hình danh mục.
3. Gọi `kiem_tra_trung` với tệp để biết tệp đã từng lập nháp chưa.
4. Lập bản xem trước bằng `lap_nhap_mua` với tệp. Số tiền lấy từ chính XML, không ghi lại số.
5. Kết thúc bằng `xem_truoc`: số hóa đơn, tổng thanh toán (trích nguồn T1:HD1.tong_thanh_toan…), cảnh báo nếu có.
   Nhắc rằng sau khi tạo nháp, hóa đơn nằm trong Hóa đơn chờ nhập để hạch toán.
