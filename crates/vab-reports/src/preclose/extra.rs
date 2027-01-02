use super::*;

const MOVES: &str = "Phiếu xuất, chuyển kho đã tính giá vốn";

pub(super) fn all(facts: &CloseFacts, from: Date, to: Date) -> Vec<PreCloseCheck> {
    vec![
        pc13_costed(facts, from, to),
        pc14_stock(facts, to),
        pc15_neighbours(facts),
        pc16_suspense(facts),
        pc17_opening(facts),
        pc18_depreciation(facts, from),
        pc19_payroll(facts, from),
    ]
}

fn month(d: Date) -> String {
    dmy(&format_date(d))[3..].to_owned()
}

fn verdict(
    code: &'static str,
    name: &'static str,
    level: Level,
    message: impl Into<String>,
    details: Vec<String>,
) -> PreCloseCheck {
    if details.is_empty() {
        pass(code, name, level, "Đạt.")
    } else {
        check(code, name, level, Outcome::Fail, message, details)
    }
}

pub(super) async fn pc12_package<R: CloseSource>(
    db_: &R,
    cat: &Catalog,
) -> Result<PreCloseCheck, AppError> {
    const NAME: &str = "Mức đối chiếu của gói quy tắc và các điểm người lập phải tự xem";
    let mut look = Vec::new();
    let long_accounts = db_
        .account_term_classes()
        .await?
        .iter()
        .any(|(_, class)| class == "long");
    if !long_accounts && db_.long_term_objects().await?.is_empty() {
        look.push(
            "Nợ phải thu, phải trả đang xếp hết vào ngắn hạn vì chưa đối tượng, tài khoản nào đánh dấu dài hạn."
                .to_owned(),
        );
    }
    look.push("Thuyết minh: phần chữ do người lập viết, máy chỉ điền các bảng số.".to_owned());
    let status = cat.review_status.trim();
    let low = status.to_lowercase();
    let outcome = if low.is_empty() || low.starts_with("draft") || low.contains("chưa đối chiếu")
    {
        Outcome::Fail
    } else {
        Outcome::Ok
    };
    Ok(check(
        "PC-12",
        NAME,
        Level::Warn,
        outcome,
        format!("Gói {} {}: {status}", cat.code, cat.version),
        look,
    ))
}

fn pc13_costed(f: &CloseFacts, from: Date, to: Date) -> PreCloseCheck {
    if !f.uses_stock {
        return skip("PC-13", MOVES, Level::Block, "Dữ liệu không dùng kho.");
    }
    let named: HashSet<&str> = f
        .uncosted
        .iter()
        .map(|m| m.voucher_no.as_str())
        .filter(|no| !no.is_empty())
        .collect();
    let count = named.len()
        + f.uncosted
            .iter()
            .filter(|m| m.voucher_no.is_empty())
            .count();
    let first = format_date(from);
    let when = if f.uncosted.iter().all(|m| m.date >= first) {
        format!("trong tháng {}", month(to))
    } else {
        format!("tính đến hết tháng {}", month(to))
    };
    let what = if f.uncosted.iter().any(|m| m.kind == "transfer_out") {
        "phiếu xuất, chuyển kho"
    } else {
        "phiếu xuất"
    };
    verdict(
        "PC-13",
        MOVES,
        Level::Block,
        format!("Còn {count} {what} chưa tính giá vốn {when}. Vào Kho ▸ Tính giá vốn."),
        f.uncosted
            .iter()
            .map(|m| {
                let label = if m.kind == "transfer_out" {
                    "Phiếu chuyển kho"
                } else {
                    "Phiếu xuất"
                };
                format!(
                    "{} ngày {}: mặt hàng {}",
                    format!("{label} {}", m.voucher_no).trim_end(),
                    dmy(&m.date),
                    m.item
                )
            })
            .collect(),
    )
}

fn pc14_stock(f: &CloseFacts, to: Date) -> PreCloseCheck {
    const NAME: &str = "Giá trị tồn trên sổ kho khớp sổ cái (TK 151–158)";
    if !f.uses_stock {
        return skip("PC-14", NAME, Level::Warn, "Dữ liệu không dùng kho.");
    }
    verdict(
        "PC-14",
        NAME,
        Level::Warn,
        format!(
            "Sổ kho lệch sổ cái ở {} tài khoản tại ngày {}. Xem Kho ▸ Đối chiếu kho với sổ cái.",
            f.stock_gaps.len(),
            dmy(&format_date(to))
        ),
        f.stock_gaps
            .iter()
            .map(|g| {
                format!(
                    "TK {}: sổ kho {} đồng, sổ cái {} đồng, lệch {} đồng",
                    g.account,
                    vnd(g.stock),
                    vnd(g.ledger),
                    vnd(g.ledger - g.stock)
                )
            })
            .collect(),
    )
}

fn pc15_neighbours(f: &CloseFacts) -> PreCloseCheck {
    let of = |d: &String| dmy(d)[3..].to_owned();
    let details = f
        .open_before
        .iter()
        .map(|d| format!("Tháng {} chưa khóa", of(d)))
        .chain(
            f.locked_after
                .iter()
                .map(|d| format!("Tháng {} đang khóa", of(d))),
        )
        .collect();
    verdict(
        "PC-15",
        "Các kỳ trước đã khóa, các kỳ sau chưa khóa",
        Level::Warn,
        format!(
            "Còn {} kỳ trước chưa khóa, {} kỳ sau đang khóa. Khóa lần lượt từ kỳ sớm nhất.",
            f.open_before.len(),
            f.locked_after.len()
        ),
        details,
    )
}

fn pc16_suspense(f: &CloseFacts) -> PreCloseCheck {
    verdict(
        "PC-16",
        "Không còn dòng ở tài khoản chờ xử lý",
        Level::Warn,
        format!(
            "Còn {} chứng từ ghi tạm vào tài khoản chờ. Chọn đúng tài khoản rồi ghi lại.",
            f.on_suspense.len()
        ),
        f.on_suspense
            .iter()
            .map(|(no, day, note)| {
                let note = if note.is_empty() {
                    String::new()
                } else {
                    format!(": {note}")
                };
                format!("{no} ngày {}{note}", dmy(day))
            })
            .collect(),
    )
}

fn pc17_opening(f: &CloseFacts) -> PreCloseCheck {
    const NAME: &str = "Số dư đầu kỳ đã cân";
    if f.opening_gap == 0 {
        return pass("PC-17", NAME, Level::Warn, "Đạt.");
    }
    check(
        "PC-17",
        NAME,
        Level::Warn,
        Outcome::Fail,
        format!(
            "Số dư đầu kỳ lệch {} đồng, đang treo ở tài khoản chờ. Sửa số dư đầu kỳ cho cân.",
            vnd(f.opening_gap)
        ),
        vec![],
    )
}

fn pc18_depreciation(f: &CloseFacts, from: Date) -> PreCloseCheck {
    let sum: i64 = f.undepreciated.iter().map(|a| a.1).sum();
    verdict(
        "PC-18",
        "Đã trích khấu hao, phân bổ chi phí trả trước của tháng",
        Level::Warn,
        format!(
            "Tháng {} còn {} tài sản, khoản trả trước chưa trích, tổng {} đồng. Vào Tài sản ▸ Tính khấu hao.",
            month(from),
            f.undepreciated.len(),
            vnd(sum)
        ),
        f.undepreciated
            .iter()
            .map(|(code, n)| format!("{code}: {} đồng", vnd(*n)))
            .collect(),
    )
}

fn pc19_payroll(f: &CloseFacts, from: Date) -> PreCloseCheck {
    const NAME: &str = "Đã ghi sổ bảng lương của tháng";
    if f.unpaid_staff == 0 {
        return pass("PC-19", NAME, Level::Warn, "Đạt.");
    }
    let state = if f.payroll_draft {
        "bảng lương còn là nháp"
    } else {
        "chưa lập bảng lương"
    };
    check(
        "PC-19",
        NAME,
        Level::Warn,
        Outcome::Fail,
        format!(
            "Tháng {} {state} trong khi có {} người đang làm việc.",
            month(from),
            f.unpaid_staff
        ),
        vec![],
    )
}
