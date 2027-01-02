use super::Kind;
use crate::pairs::soft;
use crate::stock::bad;
use sqlx::SqliteConnection;
use vab_app::AppError;

pub(crate) fn settle_account(kind: Kind, settlement: &str) -> Result<&'static str, AppError> {
    match settlement {
        "credit" | "" => Ok(kind.partner_account()),
        "cash" => Ok("111"),
        "bank" => Ok("112"),
        other => Err(bad(format!(
            "Hình thức thanh toán không hợp lệ: {other} (credit, cash hoặc bank)."
        ))),
    }
}

pub(crate) async fn settle_pick(
    c: &mut SqliteConnection,
    kind: Kind,
    settlement: &str,
    chosen: Option<&str>,
    foreign: Option<bool>,
) -> Result<String, AppError> {
    let base = settle_account(kind, settlement)?;
    let (key, what) = match base {
        "111" => ("cash", "tài khoản tiền mặt"),
        "112" => ("bank", "tài khoản ngân hàng"),
        "131" => ("receivable", "tài khoản phải thu khách hàng"),
        _ => ("payable", "tài khoản phải trả người bán"),
    };
    let Some(code) = chosen.map(str::trim).filter(|s| !s.is_empty()) else {
        let a = crate::leafpick::pick(c, base, Some(key), foreign, what).await?;
        soft::locate(0, "settle");
        return Ok(a);
    };
    let side = if kind == Kind::Sale {
        soft::Side::Debit
    } else {
        soft::Side::Credit
    };
    if base == "111" || base == "112" {
        if !code.starts_with(base) {
            soft::class(
                c,
                0,
                "settle",
                side,
                code,
                format!("Tài khoản {code} không thuộc {base}: thường chọn quỹ tiền mặt hoặc tài khoản ngân hàng."),
            )
            .await?;
        }
        crate::cashcount::leaf_account(c, code, "Tài khoản tiền").await?;
        return Ok(code.to_owned());
    }
    let debt = ["13", "14", "24", "33", "34"]
        .iter()
        .any(|p| code.starts_with(p))
        && !code.starts_with("133")
        && !code.starts_with("333");
    let wrong_side = if base == "131" { "331" } else { "131" };
    if !code.starts_with(base) && (!debt || code.starts_with(wrong_side)) {
        soft::class(
            c,
            0,
            "settle",
            side,
            code,
            format!("Tài khoản {code} ít dùng cho khoản chưa thanh toán: thường là tài khoản thuộc {base}, hoặc tài khoản công nợ khác như 141, 138, 338, 136, 336."),
        )
        .await?;
    }
    crate::cashcount::leaf_account(c, code, "công nợ").await?;
    Ok(code.to_owned())
}
