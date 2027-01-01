use std::collections::BTreeMap;
use std::sync::LazyLock;
use vab_app::review::ReviewDef;
use vab_catalog::{Catalog, mau_chuan, trang_thai};

pub const PACK: &str = "pack-tt99";
pub const GTGT01: &str = "gtgt01";
pub const TNDN03: &str = "tndn03";
pub const KK05: &str = "kk05";
pub const QTT05: &str = "qtt05";
pub const TAX_XML: &str = "tax-xml";
pub const TAX_PL031A: &str = "tax-pl031a";
pub const VAT_S61: &str = "vat-s61";
pub const VAT_SUMMARY: &str = "vat-summary";
pub const NOTES_B09: &str = "notes-b09";
pub const NOTES_TEXT_B09: &str = "notes-text-b09";
pub const NOTES_B09A: &str = "notes-b09a";
pub const PAYROLL_PARAMS: &str = "payroll-params";
pub const GOLDEN_DATA: &str = "golden-data";
pub const PRECLOSE: &str = "preclose";

const K1: &str = "K-1 Gói quy tắc TT99";
const K2: &str = "K-2 Dữ liệu vàng và đối chiếu";
const K3: &str = "K-3 Lương và bảo hiểm";
const K4: &str = "K-4 Tờ khai thuế và sổ thuế";
const K5: &str = "K-5 Thuyết minh báo cáo tài chính";
const K6: &str = "K-6 Kiểm tra trước khóa sổ";

fn def(code: &str, group: &str, title: &str, text: &str) -> ReviewDef {
    ReviewDef {
        code: code.to_owned(),
        group: group.to_owned(),
        title: title.to_owned(),
        text: text.to_owned(),
    }
}

fn cach_lam(code: &str) -> Option<&'static str> {
    Some(match code {
        GTGT01 => crate::gtgt01::REVIEW,
        TNDN03 => crate::tndn03::REVIEW,
        KK05 => crate::kk05::REVIEW,
        QTT05 => crate::qtt05::REVIEW,
        TAX_XML => crate::tax_xml::REVIEW,
        TAX_PL031A => crate::tax_xml::PL031A_REVIEW,
        VAT_S61 => crate::vat::S61_REVIEW,
        VAT_SUMMARY => crate::vat::SUMMARY_REVIEW,
        NOTES_B09 => crate::notes::REVIEW,
        NOTES_TEXT_B09 => crate::notes_text::REVIEW,
        NOTES_B09A => crate::notes_interim::REVIEW,
        GOLDEN_DATA => {
            "CHƯA CÓ: ba bộ dữ liệu mẫu do kế toán trưởng lập (đủ nghiệp vụ, số tính tay) và biên bản đối chiếu từng sổ và báo cáo tài chính với số của VAB. Cho đến khi có, các số liệu chỉ được kiểm bằng test do người lập trình viết."
        }
        PAYROLL_PARAMS => {
            "DRAFT: biểu thuế thu nhập cá nhân, mức giảm trừ, lương cơ sở, lương tối thiểu vùng, tỷ lệ và mức trần bảo hiểm của các bộ tham số 2024, 2026, 2027 là bản nháp; quy tắc nghỉ dài ngày (thai sản, ốm đau) và bảng kê biến động lao động tham gia bảo hiểm chưa đối chiếu mẫu D02-LT của cơ quan bảo hiểm xã hội. Chuyên gia thuế và bảo hiểm phải duyệt."
        }
        PRECLOSE => {
            "DRAFT: các phép kiểm tra trước khóa sổ PC-01…PC-12 và cách ghi thanh lý tài sản cố định (khoản thu, thuế đầu ra, chi phí thanh lý) chờ kế toán trưởng và chuyên gia thuế xác nhận. (Mã số thuế 12 số — số định danh cá nhân — đã được kế toán trưởng/chuyên gia thuế xác nhận: phần mềm chấp nhận, chỉ cảnh báo khi sai định dạng, không chặn lưu.)"
        }
        _ => return None,
    })
}

fn cau_doi_chieu(code: &str) -> Option<String> {
    let mau = match code {
        GTGT01 => return Some(mau_chuan::cau_to_khai("01/GTGT")),
        TNDN03 => return Some(mau_chuan::cau_to_khai("03/TNDN")),
        TAX_XML => {
            return Some(
                "Tệp XML tờ khai chưa kiểm bằng lược đồ XSD, vì chưa tìm được nơi cơ quan thuế công bố lược đồ."
                    .to_owned(),
            );
        }
        KK05 => "05/KK-TNCN",
        QTT05 => "05/QTT-TNCN",
        TAX_PL031A => "03-1A/TNDN",
        VAT_S61 => "S61-DN",
        NOTES_B09 | NOTES_TEXT_B09 => "B09-DN",
        NOTES_B09A => "B09a-DN",
        _ => return None,
    };
    Some(mau_chuan::cau_to_khai(mau))
}

pub fn text(code: &str) -> &'static str {
    static CAU: LazyLock<BTreeMap<&'static str, String>> = LazyLock::new(|| {
        MOI_MA
            .iter()
            .filter_map(|ma| {
                let nd = cach_lam(ma)?;
                let cau = cau_doi_chieu(ma)
                    .map_or_else(|| trang_thai::noi_dung(nd), |c| trang_thai::dung(&c, nd));
                Some((*ma, cau))
            })
            .collect()
    });
    CAU.get(code).map_or(
        "Mẫu này chưa đối chiếu và chưa khai câu trạng thái.",
        String::as_str,
    )
}

const MOI_MA: [&str; 14] = [
    GTGT01,
    TNDN03,
    KK05,
    QTT05,
    TAX_XML,
    TAX_PL031A,
    VAT_S61,
    VAT_SUMMARY,
    NOTES_B09,
    NOTES_TEXT_B09,
    NOTES_B09A,
    PAYROLL_PARAMS,
    GOLDEN_DATA,
    PRECLOSE,
];

pub fn catalog(pack: &Catalog) -> Vec<ReviewDef> {
    let (k1, pack_title) = match pack.regime.as_str() {
        "TT133" => (
            "K-1 Gói quy tắc TT133".to_owned(),
            "Gói quy tắc TT133: danh mục tài khoản, kết chuyển, công thức B01a-DNN, B02-DNN, B03-DNN".to_owned(),
        ),
        "TT58" => (
            "K-1 Gói quy tắc TT58".to_owned(),
            "Gói quy tắc TT58: tài khoản ghi sổ kép bên dưới, kết chuyển, công thức B01-DNSN, B02-DNSN, các sổ S1-DNSN đến S4d-DNSN".to_owned(),
        ),
        _ => (
            K1.to_owned(),
            "Gói quy tắc TT99: danh mục tài khoản, kết chuyển, công thức B01, B02, B03".to_owned(),
        ),
    };
    vec![
        def(PACK, &k1, &pack_title, &pack.review_status),
        def(
            GOLDEN_DATA,
            K2,
            "Ba bộ dữ liệu vàng (A, B, C) và biên bản đối chiếu mọi sổ, báo cáo tài chính",
            text(GOLDEN_DATA),
        ),
        def(
            PAYROLL_PARAMS,
            K3,
            "Tham số lương 2024, 2026, 2027; quy tắc nghỉ dài ngày; mẫu biến động lao động",
            text(PAYROLL_PARAMS),
        ),
        def(
            GTGT01,
            K4,
            "Tờ khai 01/GTGT (mã chỉ tiêu và công thức)",
            text(GTGT01),
        ),
        def(
            TNDN03,
            K4,
            "Tờ khai quyết toán 03/TNDN (mã chỉ tiêu và công thức)",
            text(TNDN03),
        ),
        def(
            KK05,
            K4,
            "Tờ khai khấu trừ thuế TNCN 05/KK-TNCN",
            text(KK05),
        ),
        def(
            QTT05,
            K4,
            "Tờ khai quyết toán thuế TNCN 05/QTT-TNCN và bảng kê 05-1, 05-2, 05-3",
            text(QTT05),
        ),
        def(
            TAX_XML,
            K4,
            "Tệp XML tờ khai 01/GTGT, 03/TNDN để nhập vào HTKK",
            text(TAX_XML),
        ),
        def(VAT_S61, K4, "Sổ chi tiết thuế GTGT S61-DN", text(VAT_S61)),
        def(
            VAT_SUMMARY,
            K4,
            "Bảng tổng hợp thuế GTGT theo hóa đơn đã ghi sổ",
            text(VAT_SUMMARY),
        ),
        def(
            NOTES_B09,
            K5,
            "Thuyết minh B 09-DN: các bảng số liệu từ sổ cái",
            text(NOTES_B09),
        ),
        def(
            NOTES_TEXT_B09,
            K5,
            "Thuyết minh B 09-DN: khung mục chữ",
            text(NOTES_TEXT_B09),
        ),
        def(
            NOTES_B09A,
            K5,
            "Thuyết minh chọn lọc giữa niên độ B 09a-DN",
            text(NOTES_B09A),
        ),
        def(
            PRECLOSE,
            K6,
            "Kiểm tra trước khóa sổ PC-01…PC-12, thanh lý tài sản cố định",
            text(PRECLOSE),
        ),
    ]
}
