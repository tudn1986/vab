---
name: hoa-don-ban-xml
description: >
  Đưa hóa đơn điện tử bán ra (tệp XML hoặc gói ZIP) vào hộp Hóa đơn chờ nhập của VAB để lập chứng từ bán hàng.
  Dùng khi người dùng đính kèm hóa đơn đầu ra do doanh nghiệp phát hành.
license: Proprietary
allowed-tools: doc_xml_hoa_don tim_doi_tuong kiem_tra_trung lap_nhap_ban de_xuat_danh_muc
metadata:
  vab-version: "1.0.0"
  vab-che-do: TT99
  vab-dau-vao: xml zip
  vab-dau-ra: hoa-don-cho-nhap
---

# Nhập hóa đơn bán ra từ XML

1. Đọc tệp bằng `doc_xml_hoa_don`. Bên bán phải là doanh nghiệp; nếu không, dừng và gợi ý `hoa-don-mua-xml`.
2. Tìm khách hàng bằng `tim_doi_tuong` theo mã số thuế; chưa có thì `de_xuat_danh_muc`.
   Khách lẻ không có mã số thuế thì không cần đề xuất.
3. Gọi `kiem_tra_trung` với tệp.
4. Lập bản xem trước bằng `lap_nhap_ban` với tệp.
5. Kết thúc bằng `xem_truoc`: số hóa đơn, tổng tiền hàng, thuế, tổng thanh toán theo nguồn trong tệp.
