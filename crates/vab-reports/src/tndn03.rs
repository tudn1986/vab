use crate::qtt05::Edit;
use std::collections::{BTreeMap, BTreeSet};
use vab_app::AppError;
use vab_app::cit::CitReturnInputs;
use vab_domain::cit as rules;

pub const REVIEW: &str = "DRAFT: cấu trúc, nhãn và công thức theo mẫu 03/TNDN kèm Thông tư 89/2026/TT-BTC đăng lại trên mạng, CHƯA đối chiếu bản gốc; mẫu Thông tư 80/2021/TT-BTC cho các kỳ trước chưa có. A1 lấy theo lợi nhuận kế toán các TK loại 5-8 (không kể 621, 622, 623, 627, 821); B2..B12a và C2 lấy từ các khoản điều chỉnh đã nhập (mỗi khoản xếp vào một chỉ tiêu); chỉ có một thuế suất phổ thông (C7a); ưu đãi, miễn giảm, hoạt động chuyển nhượng bất động sản, quỹ khoa học công nghệ, thuế nộp ở nước ngoài là ô nhập tay. G2 mặc định là thuế tạm tính đã ghi sổ (không phải số đã nộp thực tế). Kế toán trưởng / chuyên gia thuế phải duyệt trước khi dùng để kê khai.";

mod edits;
mod model;
use edits::{Values, apply_losses};
pub use model::*;

fn money(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    if v < 0 { format!("-{out}") } else { out }
}

fn cell(code: &str, amount: i64, source: &'static str) -> Tndn03Cell {
    Tndn03Cell {
        code: code.to_owned(),
        amount,
        unit: "vnd",
        source,
        editable: false,
        overridden: false,
    }
}

type PushRow<'a> = dyn FnMut(&str, &str, &'static str, &str, Option<Tndn03Cell>) + 'a;

pub fn build(inp: &CitReturnInputs, manual: &Manual) -> Tndn03Form {
    let mut form = make(inp, manual, false, &[]);
    if !manual.is_empty() {
        form.base = make(inp, &Manual::new(), false, &[]).base;
    }
    form
}

pub fn build_with(inp: &CitReturnInputs, edits: &[Edit]) -> Result<Tndn03Form, AppError> {
    let mut given = Manual::new();
    for e in edits.iter().filter(|e| e.sheet.is_empty()) {
        let v = e.value.trim().parse().map_err(|_| {
            AppError::bad_request(
                "invalid_input",
                format!("Chỉ tiêu {}: số không hợp lệ ({}).", e.code, e.value),
            )
        })?;
        given.insert(e.code.clone(), v);
    }
    apply_losses(&[], edits)?;
    let mut form = make(inp, &given, true, edits);
    if edits.is_empty() {
        return Ok(form);
    }
    let base = make(inp, &Manual::new(), true, &[]);
    form.base = base.base;
    form.base_losses = base.losses;
    let differ: Vec<&str> = form
        .rows
        .iter()
        .filter_map(|r| r.cell.as_ref())
        .filter(|c| form.base.get(&c.code) != Some(&c.amount))
        .map(|c| c.code.as_str())
        .collect();
    if !differ.is_empty() {
        let line = format!(
            "Chỉ tiêu khác số tổng hợp từ sổ do người lập sửa: [{}].",
            differ.join("], [")
        );
        form.warnings.push(line);
    }
    Ok(form)
}

#[allow(clippy::too_many_lines)]
fn make(inp: &CitReturnInputs, manual: &Manual, all: bool, edits: &[Edit]) -> Tndn03Form {
    let year = inp.year;
    let mut warnings: Vec<String> = Vec::new();
    if year < 2026 {
        warnings.push(format!(
            "Năm {year} thuộc kỳ tính thuế trước 01/07/2026 nên phải dùng mẫu 03/TNDN của Thông tư 80/2021/TT-BTC; mẫu hiển thị là mẫu Thông tư 89/2026/TT-BTC (chưa có mẫu cũ)."
        ));
    }
    let sum = |dir: &str, cat: &str| -> i64 {
        inp.adjustments
            .iter()
            .filter(|a| a.direction == dir && a.category == cat)
            .map(|a| a.amount)
            .sum()
    };
    let reasons = |cat: &str| -> String {
        inp.adjustments
            .iter()
            .filter(|a| a.category == cat)
            .map(|a| a.reason.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    };

    let mut used: BTreeSet<&str> = BTreeSet::new();
    let mut edit = |code: &'static str, auto: i64, source: &'static str| -> Tndn03Cell {
        used.insert(code);
        match manual.get(code) {
            Some(v) => Tndn03Cell {
                code: code.to_owned(),
                amount: *v,
                unit: if code == "C8a" { "bp" } else { "vnd" },
                source: "nhập tay",
                editable: true,
                overridden: true,
            },
            None => Tndn03Cell {
                code: code.to_owned(),
                amount: auto,
                unit: if code == "C8a" { "bp" } else { "vnd" },
                source,
                editable: true,
                overridden: false,
            },
        }
    };

    let mut v = Values::new(manual, all);

    let a1 = v.source("A1", inp.profit);
    let (b2, b3, b4, b5, b6, b7) = (
        v.source("B2", sum("add", "B2")),
        v.source("B3", sum("add", "B3")),
        v.source("B4", sum("add", "B4")),
        v.source("B5", sum("add", "B5")),
        v.source("B6", sum("add", "B6")),
        v.source("B7", sum("add", "B7")),
    );
    let b1 = v.formula("B1", b2 + b3 + b4 + b5 + b6 + b7);
    let (b9, b10, b11) = (
        v.source("B9", sum("sub", "B9")),
        v.source("B10", sum("sub", "B10")),
        v.source("B11", sum("sub", "B11")),
    );
    let b12a = v.source("B12a", sum("sub", "B12a"));
    let b12 = v.formula("B12", sum("sub", "B12") + b12a);
    let b8 = v.formula("B8", b9 + b10 + b11 + b12);
    let b13 = v.formula("B13", a1 + b1 - b8);
    let c15b = edit("B15", 0, "nhập tay");
    let b15 = c15b.amount;
    let b14 = v.formula("B14", b13 - b15);
    if b15 > b13.max(0) {
        warnings.push(format!(
            "B15 ({}) lớn hơn tổng thu nhập chịu thuế B13 ({}): B14 âm.",
            money(b15),
            money(b13)
        ));
    }

    let c1 = v.formula("C1", b14);
    let c2 = v.source("C2", sum("sub", "C2"));
    let c3b_cell = edit("C3b", 0, "nhập tay");
    let c3b = c3b_cell.amount;
    let (c3a, uses): (i64, Vec<(i32, i64)>) = match &inp.year_run {
        Some(run) => (
            run.loss_used,
            run.losses.iter().map(|l| (l.year, l.amount)).collect(),
        ),
        None => {
            let left: Vec<(i32, i64)> = inp
                .losses
                .iter()
                .map(|l| (l.year, l.amount - l.used_before - l.used_now))
                .collect();
            rules::use_losses((c1 - c2).max(0), year, &left)
        }
    };
    let auto_losses: Vec<LossRow> = inp
        .losses
        .iter()
        .map(|l| LossRow {
            year: l.year,
            amount: l.amount,
            used_before: l.used_before,
            used_now: if inp.year_run.is_some() {
                l.used_now
            } else {
                uses.iter()
                    .find(|(y, _)| *y == l.year)
                    .map_or(0, |(_, a)| *a)
            },
            remaining: 0,
            last_year: l.year + rules::LOSS_YEARS,
        })
        .map(|mut r| {
            r.remaining = r.amount - r.used_before - r.used_now;
            r
        })
        .collect();
    let (losses, removed_losses) =
        apply_losses(&auto_losses, edits).unwrap_or_else(|_| (auto_losses.clone(), Vec::new()));
    let used_now = |rows: &[LossRow]| rows.iter().map(|r| r.used_now).sum::<i64>();
    let c3a = v.source("C3a", c3a + used_now(&losses) - used_now(&auto_losses));
    let c3 = v.formula("C3", c3a + c3b);
    let c4 = v.formula("C4", c1 - c2 - c3);
    let c5_cell = edit("C5", 0, "nhập tay");
    let c5 = if all {
        c5_cell.amount
    } else {
        c5_cell.amount.min(c4.max(0))
    };
    if c5_cell.amount > c5 {
        warnings.push(format!(
            "C5 ({}) vượt thu nhập tính thuế C4 ({}): lấy bằng {}.",
            money(c5_cell.amount),
            money(c4),
            money(c5)
        ));
    }
    if all && c5 > c4.max(0) {
        warnings.push(format!(
            "C5 ({}) vượt thu nhập tính thuế C4 ({}): kiểm tra lại.",
            money(c5),
            money(c4)
        ));
    }
    let c6 = v.formula("C6", c4 - c5);
    let c8_cell = edit("C8", 0, "nhập tay");
    let c8 = if all {
        c8_cell.amount
    } else {
        c8_cell.amount.min(c6.max(0))
    };
    if all && c8 > c6.max(0) {
        warnings.push(format!(
            "C8 ({}) vượt C6 ({}): kiểm tra lại.",
            money(c8),
            money(c6)
        ));
    }
    if c8_cell.amount > c8 {
        warnings.push(format!(
            "C8 ({}) vượt C6 ({}): lấy bằng {}.",
            money(c8_cell.amount),
            money(c6),
            money(c8)
        ));
    }
    let c7 = v.formula("C7", c6 - c8);
    let c7a = v.source("C7a", inp.rate_bp);
    let c8a_cell = edit("C8a", 0, "nhập tay");
    let c8a = c8a_cell.amount;
    if c8 > 0 && !c8a_cell.overridden {
        warnings.push(
            "C8 có số nhưng chưa nhập thuế suất C8a (đơn vị 1/100 %, 1000 = 10 %): thuế của phần C8 đang tính 0."
                .into(),
        );
    }
    let c9 = v.formula("C9", rules::tax(c7.max(0), c7a) + rules::tax(c8, c8a));
    let (c11c, c12c, c13c) = (
        edit("C11", 0, "nhập tay"),
        edit("C12", 0, "nhập tay"),
        edit("C13", 0, "nhập tay"),
    );
    let c10 = v.formula("C10", c11c.amount + c12c.amount + c13c.amount);
    let (c14c, c15c, c16c) = (
        edit("C14", 0, "nhập tay"),
        edit("C15", 0, "nhập tay"),
        edit("C16", 0, "nhập tay"),
    );
    let raw17 = c9 - c10 - c14c.amount - c15c.amount - c16c.amount;
    let c17 = v.formula("C17", raw17.max(0));
    if raw17 < 0 {
        warnings.push(format!(
            "Các khoản miễn, giảm, đã nộp ở nước ngoài (C10, C14, C15, C16) vượt thuế C9 ({}): C17 lấy bằng 0.",
            money(c9)
        ));
    }
    if c4 < 0 {
        warnings.push(format!(
            "Thu nhập tính thuế C4 âm ({}): năm lỗ; lỗ chuyển sang các năm sau khi ghi sổ lần quyết toán năm (Thuế ▸ Thuế TNDN).",
            money(c4)
        ));
    }

    let d1 = v.formula("D1", b15);
    let (d2a_c, d2b_c) = (edit("D2a", 0, "nhập tay"), edit("D2b", 0, "nhập tay"));
    let d2 = v.formula("D2", d2a_c.amount + d2b_c.amount);
    let d3 = v.formula("D3", d1 - d2);
    let d4_cell = edit("D4", 0, "nhập tay");
    let d4 = if all {
        d4_cell.amount
    } else {
        d4_cell.amount.min(d3.max(0))
    };
    if all && d4 > d3.max(0) {
        warnings.push(format!(
            "D4 ({}) vượt D3 ({}): kiểm tra lại.",
            money(d4),
            money(d3)
        ));
    }
    if d4_cell.amount > d4 {
        warnings.push(format!(
            "D4 ({}) vượt D3 ({}): lấy bằng {}.",
            money(d4_cell.amount),
            money(d3),
            money(d4)
        ));
    }
    let d5 = v.formula("D5", d3 - d4);
    let d6 = v.formula("D6", rules::tax(d5, c7a));
    let d7_cell = edit("D7", 0, "nhập tay");
    let d7 = if all {
        d7_cell.amount
    } else {
        d7_cell.amount.min(d6)
    };
    if all && d7 > d6 {
        warnings.push(format!(
            "D7 ({}) vượt D6 ({}): kiểm tra lại.",
            money(d7),
            money(d6)
        ));
    }
    let d8 = v.formula("D8", d6 - d7);

    let e1 = v.formula("E1", c17);
    let e3 = v.formula("E3", d8);
    let e4_c = edit("E4", 0, "nhập tay");
    let e2 = v.formula("E2", e3 + e4_c.amount);
    let e5_c = edit("E5", 0, "nhập tay");
    let e6_c = edit("E6", 0, "nhập tay");
    let e = v.formula("E", e1 + e2 + e5_c.amount);
    let g1_c = edit("G1", 0, "nhập tay");
    let g2_c = edit("G2", inp.provisional_recorded, "tạm tính");
    let (g3_c, g4_c, g5_c) = (
        edit("G3", 0, "nhập tay"),
        edit("G4", 0, "nhập tay"),
        edit("G5", 0, "nhập tay"),
    );
    let g = v.formula(
        "G",
        g1_c.amount + g2_c.amount + g3_c.amount + g4_c.amount + g5_c.amount,
    );
    let h1 = v.formula("H1", e1 + e5_c.amount - g2_c.amount);
    let h2 = v.formula("H2", e3 - g4_c.amount);
    let h3 = v.formula("H3", e4_c.amount - g5_c.amount);
    let i1 = v.formula("I1", e1 + e5_c.amount - g1_c.amount - g2_c.amount);
    let i2 = v.formula("I2", e2 - g3_c.amount - g4_c.amount - g5_c.amount);
    let i = v.formula("I", i1 + i2);
    if !g2_c.overridden && inp.provisional_recorded > 0 {
        warnings.push(
            "G2 đang lấy theo thuế TNDN tạm tính đã ghi sổ các quý (hạch toán phải nộp); số đã nộp thực tế vào ngân sách có thể khác, hãy nhập đè.".into(),
        );
    }
    for k in manual.keys() {
        if !used.contains(k.as_str()) && !v.seen(k) {
            warnings.push(format!("Chỉ tiêu {k} không có trong mẫu, bỏ qua."));
        }
    }
    if let Some(run) = &inp.year_run
        && run.accounting_profit != a1
    {
        warnings.push(format!(
            "Lần quyết toán năm {year} đã ghi sổ dùng lợi nhuận kế toán {} nhưng sổ hiện tại là {}: số liệu thay đổi sau khi ghi sổ thuế.",
            money(run.accounting_profit),
            money(a1)
        ));
    }

    let mut rows: Vec<Tndn03Row> = Vec::new();
    let mut push =
        |stt: &str, label: &str, kind: &'static str, formula: &str, c: Option<Tndn03Cell>| {
            rows.push(Tndn03Row {
                stt: stt.to_owned(),
                label: label.to_owned(),
                kind,
                formula: formula.to_owned(),
                cell: c,
            });
        };
    let line = |stt: &str, label: &str, formula: &str, c: Tndn03Cell, push: &mut PushRow| {
        push(stt, label, "line", formula, Some(c));
    };
    push(
        "A",
        "Kết quả kinh doanh ghi nhận theo báo cáo tài chính",
        "heading",
        "",
        None,
    );
    line(
        "",
        "Tổng lợi nhuận kế toán trước thuế thu nhập doanh nghiệp",
        "",
        cell("A1", a1, "sổ cái"),
        &mut push,
    );
    push(
        "B",
        "Xác định thu nhập chịu thuế theo Luật thuế thu nhập doanh nghiệp",
        "heading",
        "",
        None,
    );
    let adj = |c: &str, v: i64| cell(c, v, "điều chỉnh");
    line(
        "1",
        "Điều chỉnh tăng tổng lợi nhuận trước thuế thu nhập doanh nghiệp",
        "B1=B2+B3+B4+B5+B6+B7",
        cell("B1", b1, "công thức"),
        &mut push,
    );
    line(
        "1.1",
        "Các khoản điều chỉnh tăng doanh thu",
        "",
        adj("B2", b2),
        &mut push,
    );
    line(
        "1.2",
        "Chi phí của phần doanh thu điều chỉnh giảm",
        "",
        adj("B3", b3),
        &mut push,
    );
    line(
        "1.3",
        "Các khoản chi không được trừ khi xác định thu nhập chịu thuế",
        "",
        adj("B4", b4),
        &mut push,
    );
    line(
        "1.4",
        "Thuế thu nhập đã nộp cho phần thu nhập nhận được ở nước ngoài",
        "",
        adj("B5", b5),
        &mut push,
    );
    line(
        "1.5",
        "Điều chỉnh tăng lợi nhuận do xác định giá thị trường đối với giao dịch liên kết",
        "",
        adj("B6", b6),
        &mut push,
    );
    line(
        "1.6",
        "Các khoản điều chỉnh làm tăng lợi nhuận trước thuế khác",
        "",
        adj("B7", b7),
        &mut push,
    );
    line(
        "2",
        "Điều chỉnh giảm tổng lợi nhuận trước thuế thu nhập doanh nghiệp",
        "B8=B9+B10+B11+B12",
        cell("B8", b8, "công thức"),
        &mut push,
    );
    line(
        "2.1",
        "Giảm trừ các khoản doanh thu đã tính thuế năm trước",
        "",
        adj("B9", b9),
        &mut push,
    );
    line(
        "2.2",
        "Chi phí của phần doanh thu điều chỉnh tăng",
        "",
        adj("B10", b10),
        &mut push,
    );
    line(
        "2.3",
        "Chi phí lãi vay không được trừ kỳ trước được chuyển sang kỳ này của doanh nghiệp có giao dịch liên kết",
        "",
        adj("B11", b11),
        &mut push,
    );
    line(
        "2.4",
        "Các khoản điều chỉnh làm giảm lợi nhuận trước thuế khác",
        "",
        adj("B12", b12),
        &mut push,
    );
    line(
        "",
        "Trong đó: chi phí được trừ bổ sung của hoạt động nghiên cứu và phát triển",
        "",
        adj("B12a", b12a),
        &mut push,
    );
    line(
        "3",
        "Tổng thu nhập chịu thuế",
        "B13=A1+B1-B8",
        cell("B13", b13, "công thức"),
        &mut push,
    );
    line(
        "3.1",
        "Thu nhập chịu thuế từ hoạt động sản xuất kinh doanh",
        "B14=B13-B15",
        cell("B14", b14, "công thức"),
        &mut push,
    );
    line(
        "3.2",
        "Thu nhập chịu thuế từ hoạt động chuyển nhượng bất động sản",
        "",
        c15b,
        &mut push,
    );
    push(
        "C",
        "Thuế thu nhập doanh nghiệp phải nộp từ hoạt động sản xuất kinh doanh",
        "heading",
        "",
        None,
    );
    line(
        "1",
        "Thu nhập chịu thuế",
        "C1=B14",
        cell("C1", c1, "công thức"),
        &mut push,
    );
    line(
        "2",
        "Thu nhập miễn thuế",
        "",
        cell("C2", c2, "điều chỉnh"),
        &mut push,
    );
    let exempt = reasons("C2");
    if !exempt.is_empty() {
        push(
            "",
            &format!("Loại thu nhập miễn thuế: {exempt}"),
            "memo",
            "",
            None,
        );
    }
    line(
        "3",
        "Chuyển lỗ và bù trừ lãi, lỗ",
        "C3=C3a+C3b",
        cell("C3", c3, "công thức"),
        &mut push,
    );
    line(
        "3a",
        "Lỗ từ hoạt động sản xuất kinh doanh được chuyển trong kỳ",
        "",
        cell("C3a", c3a, "lỗ"),
        &mut push,
    );
    line(
        "3b",
        "Lỗ từ chuyển nhượng bất động sản được bù trừ với lãi của hoạt động sản xuất kinh doanh",
        "",
        c3b_cell,
        &mut push,
    );
    line(
        "4",
        "Thu nhập tính thuế",
        "C4=C1-C2-C3",
        cell("C4", c4, "công thức"),
        &mut push,
    );
    line(
        "5",
        "Trích lập quỹ khoa học công nghệ (nếu có)",
        "",
        Tndn03Cell {
            amount: c5,
            ..c5_cell
        },
        &mut push,
    );
    line(
        "6",
        "Thu nhập tính thuế sau khi đã trích lập quỹ khoa học công nghệ",
        "C6=C4-C5=C7+C8",
        cell("C6", c6, "công thức"),
        &mut push,
    );
    line(
        "7",
        "Thu nhập tính thuế áp dụng thuế suất phổ thông",
        "C7=C6-C8",
        cell("C7", c7, "công thức"),
        &mut push,
    );
    line(
        "",
        "Thuế suất phổ thông (%)",
        "",
        Tndn03Cell {
            unit: "bp",
            ..cell("C7a", c7a, "thuế suất")
        },
        &mut push,
    );
    line(
        "8",
        "Thu nhập tính thuế tính theo thuế suất không ưu đãi khác",
        "",
        Tndn03Cell {
            amount: c8,
            ..c8_cell
        },
        &mut push,
    );
    line(
        "",
        "Thuế suất không ưu đãi khác (%)",
        "",
        c8a_cell,
        &mut push,
    );
    line(
        "9",
        "Thuế thu nhập doanh nghiệp từ hoạt động sản xuất kinh doanh tính theo thuế suất không ưu đãi",
        "C9=C7×C7a+C8×C8a",
        cell("C9", c9, "công thức"),
        &mut push,
    );
    line(
        "10",
        "Thuế thu nhập doanh nghiệp được ưu đãi theo Luật thuế thu nhập doanh nghiệp",
        "C10=C11+C12+C13",
        cell("C10", c10, "công thức"),
        &mut push,
    );
    line(
        "10.1",
        "Thuế thu nhập doanh nghiệp chênh lệch do áp dụng mức thuế suất ưu đãi",
        "",
        c11c,
        &mut push,
    );
    line(
        "10.2",
        "Thuế thu nhập doanh nghiệp được miễn trong kỳ",
        "",
        c12c,
        &mut push,
    );
    line(
        "10.3",
        "Thuế thu nhập doanh nghiệp được giảm trong kỳ",
        "",
        c13c,
        &mut push,
    );
    line(
        "11",
        "Thuế thu nhập doanh nghiệp được miễn, giảm theo Hiệp định thuế",
        "",
        c14c,
        &mut push,
    );
    line(
        "12",
        "Thuế thu nhập doanh nghiệp được miễn, giảm theo từng thời kỳ",
        "",
        c15c,
        &mut push,
    );
    line(
        "13",
        "Thuế thu nhập doanh nghiệp đã nộp đối với thu nhập ở nước ngoài được trừ trong kỳ tính thuế",
        "",
        c16c,
        &mut push,
    );
    line(
        "14",
        "Thuế thu nhập doanh nghiệp phải nộp của hoạt động sản xuất kinh doanh",
        "C17=C9-C10-C14-C15-C16",
        cell("C17", c17, "công thức"),
        &mut push,
    );
    push(
        "D",
        "Thuế thu nhập doanh nghiệp phải nộp từ hoạt động chuyển nhượng bất động sản",
        "heading",
        "",
        None,
    );
    line(
        "1",
        "Thu nhập chịu thuế",
        "D1=B15",
        cell("D1", d1, "công thức"),
        &mut push,
    );
    line(
        "2",
        "Chuyển lỗ và bù trừ lãi, lỗ",
        "D2=D2a+D2b",
        cell("D2", d2, "công thức"),
        &mut push,
    );
    line(
        "2a",
        "Lỗ từ hoạt động chuyển nhượng bất động sản được chuyển trong kỳ",
        "",
        d2a_c,
        &mut push,
    );
    line(
        "2b",
        "Lỗ từ hoạt động sản xuất kinh doanh được bù trừ với lãi từ chuyển nhượng bất động sản",
        "",
        d2b_c,
        &mut push,
    );
    line(
        "3",
        "Thu nhập tính thuế",
        "D3=D1-D2",
        cell("D3", d3, "công thức"),
        &mut push,
    );
    line(
        "4",
        "Trích lập quỹ khoa học công nghệ (nếu có)",
        "",
        Tndn03Cell {
            amount: d4,
            ..d4_cell
        },
        &mut push,
    );
    line(
        "5",
        "Thu nhập tính thuế sau khi đã trích lập quỹ khoa học công nghệ",
        "D5=D3-D4",
        cell("D5", d5, "công thức"),
        &mut push,
    );
    line(
        "6",
        "Thuế thu nhập doanh nghiệp phải nộp của hoạt động chuyển nhượng bất động sản trong kỳ",
        "D6=D5×thuế suất",
        cell("D6", d6, "công thức"),
        &mut push,
    );
    line(
        "7",
        "Thuế thu nhập doanh nghiệp chênh lệch do áp dụng mức thuế suất ưu đãi đối với thu nhập từ thực hiện dự án đầu tư",
        "",
        Tndn03Cell {
            amount: d7,
            ..d7_cell
        },
        &mut push,
    );
    line(
        "8",
        "Thuế thu nhập doanh nghiệp của hoạt động chuyển nhượng bất động sản còn phải nộp kỳ này",
        "D8=D6-D7",
        cell("D8", d8, "công thức"),
        &mut push,
    );
    push(
        "E",
        "Số thuế thu nhập doanh nghiệp phải nộp quyết toán trong kỳ",
        "heading",
        "",
        None,
    );
    line(
        "",
        "Tổng số thuế phải nộp quyết toán",
        "E=E1+E2+E5",
        cell("E", e, "công thức"),
        &mut push,
    );
    line(
        "1",
        "Thuế thu nhập doanh nghiệp của hoạt động sản xuất kinh doanh",
        "E1=C17",
        cell("E1", e1, "công thức"),
        &mut push,
    );
    line(
        "2",
        "Thuế thu nhập doanh nghiệp từ hoạt động chuyển nhượng bất động sản",
        "E2=E3+E4",
        cell("E2", e2, "công thức"),
        &mut push,
    );
    line(
        "2.1",
        "Thuế thu nhập doanh nghiệp từ hoạt động chuyển nhượng bất động sản",
        "E3=D8",
        cell("E3", e3, "công thức"),
        &mut push,
    );
    line(
        "2.2",
        "Thuế thu nhập doanh nghiệp từ hoạt động chuyển nhượng cơ sở hạ tầng, nhà có thu tiền theo tiến độ",
        "",
        e4_c,
        &mut push,
    );
    line(
        "3",
        "Thuế thu nhập doanh nghiệp phải nộp khác (nếu có)",
        "",
        e5_c,
        &mut push,
    );
    line(
        "",
        "Trong đó thuế thu nhập doanh nghiệp từ xử lý Quỹ phát triển khoa học công nghệ",
        "",
        e6_c,
        &mut push,
    );
    push(
        "G",
        "Số thuế thu nhập doanh nghiệp đã tạm nộp",
        "heading",
        "",
        None,
    );
    line(
        "",
        "Tổng số thuế đã tạm nộp",
        "G=G1+G2+G3+G4+G5",
        cell("G", g, "công thức"),
        &mut push,
    );
    line(
        "1",
        "Thuế thu nhập doanh nghiệp nộp thừa kỳ trước chuyển sang kỳ này (hoạt động sản xuất kinh doanh)",
        "",
        g1_c,
        &mut push,
    );
    line(
        "2",
        "Thuế thu nhập doanh nghiệp đã tạm nộp trong năm (hoạt động sản xuất kinh doanh)",
        "",
        g2_c,
        &mut push,
    );
    line(
        "3",
        "Thuế thu nhập doanh nghiệp nộp thừa kỳ trước chuyển sang kỳ này của hoạt động chuyển nhượng bất động sản",
        "",
        g3_c,
        &mut push,
    );
    line(
        "4",
        "Thuế thu nhập doanh nghiệp đã tạm nộp trong năm của hoạt động chuyển nhượng bất động sản",
        "",
        g4_c,
        &mut push,
    );
    line(
        "5",
        "Thuế thu nhập doanh nghiệp đã tạm nộp các kỳ trước và trong năm quyết toán (chuyển nhượng cơ sở hạ tầng, nhà có thu tiền theo tiến độ)",
        "",
        g5_c,
        &mut push,
    );
    push(
        "H",
        "Chênh lệch giữa số thuế phải nộp và số thuế đã tạm nộp",
        "heading",
        "",
        None,
    );
    line(
        "1",
        "Hoạt động sản xuất kinh doanh",
        "H1=E1+E5-G2",
        cell("H1", h1, "công thức"),
        &mut push,
    );
    line(
        "2",
        "Hoạt động chuyển nhượng bất động sản",
        "H2=E3-G4",
        cell("H2", h2, "công thức"),
        &mut push,
    );
    line(
        "3",
        "Hoạt động chuyển nhượng cơ sở hạ tầng, nhà có thu tiền theo tiến độ",
        "H3=E4-G5",
        cell("H3", h3, "công thức"),
        &mut push,
    );
    push(
        "I",
        "Số thuế thu nhập doanh nghiệp còn phải nộp đến thời hạn nộp hồ sơ khai quyết toán",
        "heading",
        "",
        None,
    );
    line(
        "",
        "Tổng số còn phải nộp (âm là nộp thừa)",
        "I=E-G=I1+I2",
        cell("I", i, "công thức"),
        &mut push,
    );
    line(
        "1",
        "Hoạt động sản xuất kinh doanh",
        "I1=E1+E5-G1-G2",
        cell("I1", i1, "công thức"),
        &mut push,
    );
    line(
        "2",
        "Hoạt động chuyển nhượng bất động sản",
        "I2=E2-G3-G4-G5",
        cell("I2", i2, "công thức"),
        &mut push,
    );

    if all {
        for c in rows.iter_mut().filter_map(|r| r.cell.as_mut()) {
            c.editable = true;
            if manual.contains_key(&c.code) {
                c.overridden = true;
                c.source = "nhập tay";
            }
        }
    }
    warnings.extend(v.off_formula_warning());
    let base = rows
        .iter()
        .filter_map(|r| r.cell.as_ref())
        .map(|c| (c.code.clone(), c.amount))
        .collect();

    Tndn03Form {
        year,
        from: format!("{year:04}-01-01"),
        to: format!("{year:04}-12-31"),
        form: "TT89",
        form_name: "Mẫu số 03/TNDN (Thông tư 89/2026/TT-BTC)",
        rows,
        base_losses: auto_losses,
        removed_losses,
        losses,
        base,
        warnings,
        review: crate::review::text(crate::review::TNDN03).to_owned(),
    }
}
