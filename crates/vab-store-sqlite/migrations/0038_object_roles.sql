-- 0038: một đối tượng, nhiều vai trò (ADR 0019, Lô 85). Trước lô này, accounting_object.kind chỉ nhận một giá trị
-- (customer/supplier/employee/other) và ghi sổ đòi đối tượng có đúng loại tài khoản yêu cầu, nên một pháp nhân vừa
-- mua vừa bán phải lập hai bản ghi riêng. Nay vai trò tách khỏi danh tính: một đối tượng có thể có từ 0 đến 4 vai trò.
-- Cột accounting_object.kind vẫn giữ (không xóa, theo quy ước 0031..0037: tệp cũ phải dựng lại được) nhưng từ lô này
-- là cột DẪN XUẤT — ghi lại bằng vai trò đang dùng đầu tiên (customer, supplier, employee, internal_unit; không có
-- vai trò nào thì 'other'), do store layer đồng bộ sau mỗi lần đổi vai trò; logic nghiệp vụ không được đọc cột này.
-- "internal_unit" (đơn vị nội bộ: chi nhánh, đơn vị hạch toán phụ thuộc, dùng cho 136/336) tách khỏi "employee" vì
-- hai loại ghi vào các tài khoản khác nhau — xem adr/0019-doi-tuong-nhieu-vai-tro.md.
-- Không dùng REFERENCES tới accounting_object (theo quy ước 0031..0037: tệp cũ phải dựng lại được); kiểm tra khi lưu.
CREATE TABLE object_role (
  object_id BLOB    NOT NULL,
  role      TEXT    NOT NULL CHECK (role IN ('customer','supplier','employee','internal_unit')),
  active    INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  PRIMARY KEY (object_id, role)
) STRICT;
CREATE INDEX object_role_by_role ON object_role (role, object_id);

-- Mỗi đối tượng có kind khác 'other' được thêm đúng một vai trò bằng kind cũ (ADR 0019 mục 10).
-- Đối tượng 'other' không có vai trò nào.
INSERT INTO object_role (object_id, role, active)
  SELECT id, kind, 1 FROM accounting_object WHERE kind IN ('customer', 'supplier', 'employee');

UPDATE meta SET value = '38' WHERE key = 'schema_version';
