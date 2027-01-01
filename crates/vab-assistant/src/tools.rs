use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct ToolDef {
    pub name: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    #[serde(skip)]
    pub schema: &'static str,
    pub drafts: bool,
    pub payroll: bool,
    pub base: bool,
}

const TEP: &str = r#"{"type":"string","description":"Tệp đính kèm: nhãn T1, T2… hoặc tên tệp"}"#;

macro_rules! tool {
    ($n:literal, $g:literal, $d:literal, $s:expr, drafts=$dr:literal, payroll=$p:literal, base=$b:literal) => {
        ToolDef {
            name: $n,
            group: $g,
            description: $d,
            schema: $s,
            drafts: $dr,
            payroll: $p,
            base: $b,
        }
    };
}

pub const ALL: &[ToolDef] = &[
    tool!(
        "doc_excel",
        "Đọc tệp",
        "Đọc trang tính của tệp xlsx/xls trong cuộc trò chuyện. Trả về các ô khác rỗng kèm địa chỉ (Trang!H45); số tiền trích dẫn bằng địa chỉ ô này. Đọc từng đoạn tối đa 200 dòng.",
        r#"{"type":"object","properties":{"tep":TEP,"trang":{"type":"string","description":"Tên trang tính; bỏ trống để xem danh sách trang"},"tu_dong":{"type":"integer"},"den_dong":{"type":"integer"}},"required":["tep"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "doc_csv",
        "Đọc tệp",
        "Đọc tệp CSV (sao kê ngân hàng…). Ô có địa chỉ dạng csv!C12.",
        r#"{"type":"object","properties":{"tep":TEP,"tu_dong":{"type":"integer"},"den_dong":{"type":"integer"}},"required":["tep"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "doc_xml_hoa_don",
        "Đọc tệp",
        "Đọc hóa đơn điện tử XML (hoặc gói ZIP nhiều hóa đơn): bên bán, bên mua, ký hiệu, số, ngày, tiền hàng, thuế, tổng. Số tiền trích dẫn dạng T1:HD1.tong_thanh_toan.",
        r#"{"type":"object","properties":{"tep":TEP},"required":["tep"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "doc_pdf",
        "Đọc tệp",
        "Đọc lớp chữ của tệp PDF (không nhận dạng ảnh quét). Chỉ để hiểu nội dung; số tiền trong PDF không dùng làm nguồn lập chứng từ.",
        r#"{"type":"object","properties":{"tep":TEP},"required":["tep"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "tim_doi_tuong",
        "Tra cứu",
        "Tìm khách hàng, nhà cung cấp, đối tượng theo mã, tên hoặc mã số thuế.",
        r#"{"type":"object","properties":{"tu_khoa":{"type":"string"}},"required":["tu_khoa"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "tim_vat_tu",
        "Tra cứu",
        "Tìm vật tư, hàng hóa theo mã hoặc tên.",
        r#"{"type":"object","properties":{"tu_khoa":{"type":"string"}},"required":["tu_khoa"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "tim_tai_khoan",
        "Tra cứu",
        "Tìm tài khoản kế toán theo số hoặc tên; cho biết tài khoản chi tiết nhất được hạch toán.",
        r#"{"type":"object","properties":{"tu_khoa":{"type":"string"}},"required":["tu_khoa"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "tim_nhan_vien",
        "Tra cứu",
        "Tìm nhân viên theo mã hoặc bộ phận. Chỉ trả mã nhân viên, bộ phận và tài khoản chi phí; không trả họ tên, số định danh.",
        r#"{"type":"object","properties":{"tu_khoa":{"type":"string"},"bo_phan":{"type":"string"}}}"#,
        drafts = false,
        payroll = true,
        base = false
    ),
    tool!(
        "tim_chung_tu",
        "Tra cứu",
        "Tìm chứng từ theo số, diễn giải, loại và khoảng ngày. Trả liên kết mở chứng từ.",
        r#"{"type":"object","properties":{"tu_khoa":{"type":"string"},"loai":{"type":"string"},"tu_ngay":{"type":"string"},"den_ngay":{"type":"string"}}}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "xem_so_du",
        "Tra cứu",
        "Bảng cân đối phát sinh trong khoảng ngày (có thể lọc theo tài khoản). Số dư trích dẫn được dạng SD:131.du_no_cuoi.",
        r#"{"type":"object","properties":{"tu_ngay":{"type":"string"},"den_ngay":{"type":"string"},"tai_khoan":{"type":"string"}},"required":["tu_ngay","den_ngay"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "xem_so_cai",
        "Tra cứu",
        "Sổ cái một tài khoản trong khoảng ngày: số dư đầu, các dòng phát sinh, số dư cuối.",
        r#"{"type":"object","properties":{"tai_khoan":{"type":"string"},"tu_ngay":{"type":"string"},"den_ngay":{"type":"string"}},"required":["tai_khoan","tu_ngay","den_ngay"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "xem_bao_cao",
        "Tra cứu",
        "Xem báo cáo: can_doi_phat_sinh (cấp 1) hoặc kiem_tra_khoa_so của một kỳ.",
        r#"{"type":"object","properties":{"loai":{"type":"string","enum":["can_doi_phat_sinh","kiem_tra_khoa_so"]},"tu_ngay":{"type":"string"},"den_ngay":{"type":"string"},"ky":{"type":"string","description":"YYYY-MM"}},"required":["loai"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "doi_chieu_tong",
        "Tính",
        "Cộng các ô nguồn bằng mã tất định và so với ô tổng của tệp. Dùng thay cho tự cộng.",
        r#"{"type":"object","properties":{"cac_nguon":{"type":"array","items":{"type":"string"}},"tong_nguon":{"type":"string"}},"required":["cac_nguon"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "tinh_tong",
        "Tính",
        "Tính cộng và trừ các số nguồn bằng mã tất định; kết quả trích dẫn được dạng KQn.ket_qua.",
        r#"{"type":"object","properties":{"cong":{"type":"array","items":{"type":"string"}},"tru":{"type":"array","items":{"type":"string"}}},"required":["cong"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "tinh_trich_theo_luong",
        "Tính",
        "Tính các khoản trích theo lương (BHXH, BHYT, BHTN, KPCĐ) phần doanh nghiệp và phần người lao động theo tỷ lệ hiện hành, cho từng nhóm bộ phận.",
        r#"{"type":"object","properties":{"nhom":{"type":"array","items":{"type":"object","properties":{"ma":{"type":"string"},"tk_chi_phi":{"type":"string"},"luong_nguon":{"type":"string","description":"Ô hoặc kết quả: tổng lương đóng bảo hiểm của nhóm"}},"required":["ma","tk_chi_phi","luong_nguon"]}}},"required":["nhom"]}"#,
        drafts = false,
        payroll = true,
        base = false
    ),
    tool!(
        "kiem_tra_trung",
        "Tính",
        "Kiểm tra tệp đã từng lập nháp chưa và có chứng từ cùng ngày, cùng số tiền, cùng diễn giải không.",
        r#"{"type":"object","properties":{"tep":TEP,"ngay":{"type":"string"},"so_tien_nguon":{"type":"string"},"dien_giai":{"type":"string"}}}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "lap_nhap_chung_tu",
        "Lập xem trước",
        "Lập bản xem trước một chứng từ kế toán (PKT, PT, PC, BC, BN). Mỗi dòng ghi nguồn số tiền (ô tệp hoặc kết quả tính); VAB tự lấy số tiền từ nguồn và kiểm tra.",
        r#"{"type":"object","properties":{"loai":{"type":"string","enum":["PKT","PT","PC","BC","BN"]},"ngay":{"type":"string"},"dien_giai":{"type":"string"},"doi_tuong":{"type":"string"},"tong_nguon":{"type":"string","description":"Ô tổng của tệp để đối chiếu"},"dong":{"type":"array","items":{"type":"object","properties":{"no":{"type":"string"},"co":{"type":"string"},"nguon":{"type":"string"},"dien_giai":{"type":"string"},"doi_tuong_no":{"type":"string"},"doi_tuong_co":{"type":"string"}},"required":["no","co","nguon"]}}},"required":["loai","ngay","dien_giai","dong"]}"#,
        drafts = true,
        payroll = false,
        base = false
    ),
    tool!(
        "lap_nhap_bang_luong",
        "Lập xem trước",
        "Lập bản xem trước chứng từ hạch toán lương (PKT); như lap_nhap_chung_tu.",
        r#"{"type":"object","properties":{"ngay":{"type":"string"},"dien_giai":{"type":"string"},"tong_nguon":{"type":"string"},"dong":{"type":"array","items":{"type":"object","properties":{"no":{"type":"string"},"co":{"type":"string"},"nguon":{"type":"string"},"dien_giai":{"type":"string"}},"required":["no","co","nguon"]}}},"required":["ngay","dien_giai","dong"]}"#,
        drafts = true,
        payroll = true,
        base = false
    ),
    tool!(
        "lap_nhap_mua",
        "Lập xem trước",
        "Lập bản xem trước nhập hóa đơn mua vào từ tệp XML: khi người dùng bấm Tạo nháp, hóa đơn vào hộp Hóa đơn chờ nhập.",
        r#"{"type":"object","properties":{"tep":TEP},"required":["tep"]}"#,
        drafts = true,
        payroll = false,
        base = false
    ),
    tool!(
        "lap_nhap_ban",
        "Lập xem trước",
        "Lập bản xem trước nhập hóa đơn bán ra từ tệp XML vào hộp Hóa đơn chờ nhập.",
        r#"{"type":"object","properties":{"tep":TEP},"required":["tep"]}"#,
        drafts = true,
        payroll = false,
        base = false
    ),
    tool!(
        "lap_nhap_ngan_hang",
        "Lập xem trước",
        "Lập bản xem trước các giấy báo có (thu) và báo nợ (chi) từ sao kê ngân hàng; mỗi dòng sao kê một chứng từ.",
        r#"{"type":"object","properties":{"tk_ngan_hang":{"type":"string","description":"Tài khoản tiền gửi, ví dụ 1121"},"chung_tu":{"type":"array","items":{"type":"object","properties":{"chieu":{"type":"string","enum":["thu","chi"]},"ngay":{"type":"string"},"nguon":{"type":"string"},"tk_doi_ung":{"type":"string"},"doi_tuong":{"type":"string"},"dien_giai":{"type":"string"}},"required":["chieu","ngay","nguon","tk_doi_ung","dien_giai"]}}},"required":["tk_ngan_hang","chung_tu"]}"#,
        drafts = true,
        payroll = false,
        base = false
    ),
    tool!(
        "de_xuat_danh_muc",
        "Lập xem trước",
        "Đề xuất thêm đối tượng hoặc vật tư còn thiếu. Chỉ là đề xuất: người dùng tự thêm ở màn hình danh mục.",
        r#"{"type":"object","properties":{"loai":{"type":"string","enum":["doi_tuong","vat_tu"]},"ma":{"type":"string"},"ten":{"type":"string"},"ma_so_thue":{"type":"string"},"ly_do":{"type":"string"}},"required":["loai","ten","ly_do"]}"#,
        drafts = false,
        payroll = false,
        base = false
    ),
    tool!(
        "chay_kiem_tra",
        "Rà soát",
        "Chạy bộ kiểm tra trước khóa sổ của một kỳ (YYYY-MM) và trả các kiểm tra chưa đạt.",
        r#"{"type":"object","properties":{"ky":{"type":"string"}},"required":["ky"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "ghi_phat_hien",
        "Rà soát",
        "Ghi một phát hiện rà soát (mã R1–R14, mức độ, mô tả, liên kết chứng từ) vào kết quả.",
        r#"{"type":"object","properties":{"ma":{"type":"string"},"muc_do":{"type":"string","enum":["cao","trung_binh","thap"]},"mo_ta":{"type":"string"},"lien_ket":{"type":"string"}},"required":["ma","mo_ta"]}"#,
        drafts = false,
        payroll = false,
        base = false
    ),
    tool!(
        "hoi_nguoi_dung",
        "Hội thoại",
        "Hỏi lại người dùng một câu có các lựa chọn ngắn (thẻ chọn). Lượt dừng lại chờ câu trả lời.",
        r#"{"type":"object","properties":{"cau_hoi":{"type":"string"},"lua_chon":{"type":"array","items":{"type":"string"}}},"required":["cau_hoi"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "xem_truoc",
        "Hội thoại",
        "Kết thúc lượt và trình các bản xem trước đã lập cho người dùng duyệt.",
        r#"{"type":"object","properties":{"loi_nhan":{"type":"string"}}}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
];

pub const SKILL_TOOLS: &[ToolDef] = &[
    tool!(
        "chon_ky_nang",
        "Kỹ năng",
        "Chọn kỹ năng phù hợp theo tên trong danh sách; VAB nạp hướng dẫn SKILL.md của kỹ năng đó.",
        r#"{"type":"object","properties":{"ten":{"type":"string"}},"required":["ten"]}"#,
        drafts = false,
        payroll = false,
        base = true
    ),
    tool!(
        "doc_tai_lieu_ky_nang",
        "Kỹ năng",
        "Đọc tệp references/… hoặc assets/… của kỹ năng đang dùng.",
        r#"{"type":"object","properties":{"duong_dan":{"type":"string"}},"required":["duong_dan"]}"#,
        drafts = false,
        payroll = false,
        base = false
    ),
];

pub fn find(name: &str) -> Option<&'static ToolDef> {
    ALL.iter().find(|t| t.name == name)
}

pub fn find_any(name: &str) -> Option<&'static ToolDef> {
    find(name).or_else(|| SKILL_TOOLS.iter().find(|t| t.name == name))
}

pub fn schema(t: &ToolDef) -> Value {
    serde_json::from_str(&t.schema.replace("TEP", TEP)).expect("tool schema is valid JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_schema_parses_and_no_write_tool_exists() {
        for t in ALL.iter().chain(SKILL_TOOLS) {
            let s = schema(t);
            assert_eq!(s["type"], "object", "{}", t.name);
            for bad in [
                "ghi_so",
                "bo_ghi",
                "xoa",
                "khoa_so",
                "sua_danh_muc",
                "goi_mang",
            ] {
                assert!(!t.name.contains(bad), "{}", t.name);
            }
        }
        assert!(find("lap_nhap_chung_tu").unwrap().drafts);
        assert!(find("chon_ky_nang").is_none() && find_any("chon_ky_nang").is_some());
    }
}
