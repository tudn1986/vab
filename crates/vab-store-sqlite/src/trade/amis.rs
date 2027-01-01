use super::*;

pub(super) fn doc_type_name(t: &str) -> &'static str {
    match t {
        "domestic_stock" => "Mua hàng trong nước nhập kho",
        "domestic_direct" => "Mua hàng trong nước không qua kho",
        "import_stock" => "Mua hàng nhập khẩu nhập kho",
        "import_direct" => "Mua hàng nhập khẩu không qua kho",
        "service" => "Mua dịch vụ",
        _ => "Chứng từ mua hàng",
    }
}

pub(super) fn check_amis(kind: Kind, input: &TradeInput) -> Result<(), AppError> {
    let t = |o: &Option<String>| {
        o.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let doc_type = t(&input.doc_type);
    let inv_mode = t(&input.invoice_mode);
    let pay = t(&input.payment_method);
    let rate = t(&input.customs_rate);
    if let Some(p) = pay.as_deref() {
        let need = match p {
            "cash" => "cash",
            "unc" | "check_transfer" | "check_cash" => "bank",
            other => {
                return Err(bad(format!(
                    "Phương thức thanh toán {other} không hợp lệ (cash, unc, check_transfer hoặc check_cash)."
                )));
            }
        };
        if input.settlement.trim() != need {
            return Err(bad(if need == "cash" {
                "Phương thức Tiền mặt cần chọn Thanh toán ngay bằng tiền mặt."
            } else {
                "Ủy nhiệm chi, séc chuyển khoản, séc tiền mặt cần chọn Thanh toán ngay bằng tiền gửi."
            }));
        }
    }
    let purchase_only = kind != Kind::Purchase
        && (doc_type.is_some()
            || inv_mode.is_some()
            || rate.is_some()
            || input.lines.iter().any(|l| {
                l.antidumping_duty.unwrap_or(0) != 0
                    || l.antidumping_account
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                    || l.unreasonable.unwrap_or(false)
            }));
    if purchase_only {
        return Err(bad(
            "Loại chứng từ, hình thức hóa đơn, tỷ giá hải quan, thuế chống bán phá giá và CP không hợp lý chỉ có ở chứng từ mua.",
        ));
    }
    if kind != Kind::Purchase {
        return Ok(());
    }
    if let Some(r) = rate.as_deref() {
        let ok = r
            .parse::<rust_decimal::Decimal>()
            .map(|d| d > rust_decimal::Decimal::ZERO)
            .unwrap_or(false);
        if !ok {
            return Err(bad(format!(
                "Tỷ giá hải quan {r} không hợp lệ: nhập số dương, dấu chấm thập phân."
            )));
        }
        if input.customs.is_none() {
            return Err(bad("Tỷ giá hải quan chỉ nhập khi có tờ khai hải quan."));
        }
    }
    if let Some(m) = inv_mode.as_deref() {
        match m {
            "with" => {
                if input.invoice.is_none() {
                    return Err(bad(
                        "Đã chọn Nhận kèm hóa đơn: nhập mẫu số, ký hiệu, số và ngày hóa đơn.",
                    ));
                }
            }
            "later" | "none" => {
                if input.invoice.is_some() {
                    return Err(bad(
                        "Đã chọn Không kèm hóa đơn hoặc Không có hóa đơn: bỏ thông tin hóa đơn trên chứng từ.",
                    ));
                }
            }
            other => {
                return Err(bad(format!(
                    "Hình thức hóa đơn {other} không hợp lệ (with, later hoặc none)."
                )));
            }
        }
    }
    let Some(dt) = doc_type.as_deref() else {
        return Ok(());
    };
    let (import, stock, service) = match dt {
        "domestic_stock" => (false, true, false),
        "domestic_direct" => (false, false, false),
        "import_stock" => (true, true, false),
        "import_direct" => (true, false, false),
        "service" => (false, false, true),
        other => {
            return Err(bad(format!(
                "Loại chứng từ {other} không hợp lệ (domestic_stock, domestic_direct, import_stock, import_direct hoặc service)."
            )));
        }
    };
    let name = doc_type_name(dt);
    if import {
        if input.invoice.is_some() || inv_mode.is_some() {
            return Err(bad(format!(
                "{name}: thuế GTGT hàng nhập khẩu kê khai theo tờ khai hải quan, không nhập hóa đơn GTGT trên chứng từ này."
            )));
        }
    } else if input.customs.is_some() || rate.is_some() {
        return Err(bad(format!(
            "{name}: không có tờ khai hải quan. Hàng nhập khẩu chọn loại Mua hàng nhập khẩu."
        )));
    }
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let some = |o: &Option<String>| o.as_deref().is_some_and(|s| !s.trim().is_empty());
        let duty = [l.import_duty, l.excise_duty, l.env_duty, l.antidumping_duty]
            .iter()
            .any(|d| d.unwrap_or(0) != 0)
            || some(&l.import_vat_code);
        if !import && duty {
            return Err(bad(format!(
                "Dòng {n}: {name} không có thuế nhập khẩu, chống bán phá giá, TTĐB, BVMT hay GTGT hàng nhập khẩu."
            )));
        }
        if import && some(&l.vat_code) {
            return Err(bad(format!(
                "Dòng {n}: hàng nhập khẩu không ghi % thuế GTGT theo hóa đơn; dùng % GTGT hàng nhập khẩu theo tờ khai."
            )));
        }
        let has_item = some(&l.item);
        let mode = l
            .mode
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("stock");
        if service && has_item {
            return Err(bad(format!(
                "Dòng {n}: Mua dịch vụ không chọn mã hàng tồn kho. Hàng hóa chọn loại Mua hàng nhập kho hoặc không qua kho."
            )));
        }
        if has_item && stock && mode == "direct" {
            return Err(bad(format!(
                "Dòng {n}: {name} ghi hàng vào kho. Hàng dùng ngay chọn loại không qua kho."
            )));
        }
        if has_item && !stock && !service && mode != "direct" {
            return Err(bad(format!(
                "Dòng {n}: {name}: dòng có mã hàng ghi dùng ngay, không nhập kho."
            )));
        }
    }
    if !stock && !input.costs.is_empty() {
        return Err(bad(format!(
            "{name}: chi phí mua hàng chỉ phân bổ vào hàng nhập kho. Bỏ chi phí, hoặc ghi chi phí như một dòng dịch vụ."
        )));
    }
    Ok(())
}
