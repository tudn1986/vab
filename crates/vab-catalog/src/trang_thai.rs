const NGAN: &str = " Cách làm và giới hạn: ";

const CHO_DUYET: [(&str, &str); 13] = [
    (
        " Kế toán trưởng / chuyên gia thuế phải duyệt trước khi dùng để kê khai.",
        "",
    ),
    (
        " Kế toán trưởng / chuyên gia thuế duyệt trước khi dùng.",
        "",
    ),
    (" Kế toán trưởng phải duyệt trước khi dùng.", ""),
    (
        ", Kế toán trưởng phải đối chiếu Phụ lục IV và ký duyệt trước khi dùng thật",
        "",
    ),
    (
        "; kế toán trưởng phải xem lại và sửa cho đúng thực tế trước khi dùng",
        "; người lập xem lại và sửa cho đúng thực tế",
    ),
    ("; kế toán trưởng phải duyệt trước khi dùng.", "."),
    ("; chuyên gia thuế phải duyệt.", "."),
    (" Chuyên gia thuế duyệt cách tính và ánh xạ.", ""),
    (" Chuyên gia thuế và bảo hiểm phải duyệt.", ""),
    ("Giả định cần chuyên gia thuế duyệt:", "Giả định:"),
    (
        "chờ kế toán trưởng và chuyên gia thuế xác nhận",
        "chưa có xác nhận của kế toán trưởng và chuyên gia thuế",
    ),
    (", cũng DRAFT", ""),
    ("là bản nháp", "chưa đối chiếu văn bản gốc"),
];

pub fn noi_dung(text: &str) -> String {
    let t = text.split_once(NGAN).map_or(text, |(_, sau)| sau);
    let t = t
        .strip_prefix("DRAFT")
        .map_or(t, |x| x.trim_start_matches([':', ' ']));
    CHO_DUYET
        .iter()
        .fold(t.to_owned(), |s, (cu, moi)| s.replace(*cu, moi))
        .trim()
        .to_owned()
}

pub fn dung(cau: &str, cach_lam: &str) -> String {
    format!("{cau}{NGAN}{}", noi_dung(cach_lam))
}

pub fn cau(text: &str) -> &str {
    text.split_once(NGAN).map_or("", |(truoc, _)| truoc)
}

pub fn cung_noi_dung(a: &str, b: &str) -> bool {
    noi_dung(a) == noi_dung(b)
}
