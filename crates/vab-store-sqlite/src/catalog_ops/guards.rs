use super::*;

fn month(p: &Period) -> String {
    format!("{:02}/{}", p.start.month() as u8, p.start.year())
}

pub(super) async fn check_lock_order(c: &mut SqliteConnection, p: &Period) -> Result<(), AppError> {
    let start = load::settings(c).await?.books_start_date;
    let rows = sqlx::query(
        "SELECT * FROM period WHERE locked = 0 AND start_date < ?1 AND end_date >= ?2 ORDER BY start_date",
    )
    .bind(d2s(p.start))
    .bind(d2s(start))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let Some(first) = rows.first() else {
        return Ok(());
    };
    let first = month(&row_period(first)?);
    let more = match rows.len() - 1 {
        0 => String::new(),
        n => format!(" và {n} kỳ sau đó"),
    };
    Err(AppError::conflict(
        "period_not_locked",
        format!(
            "Chưa khóa được kỳ {}: kỳ {first}{more} chưa khóa sổ. Khóa sổ lần lượt từ kỳ {first} trở đi.",
            month(p)
        ),
    ))
}

pub(super) async fn check_unlock_order(
    c: &mut SqliteConnection,
    p: &Period,
) -> Result<(), AppError> {
    let last = sqlx::query(
        "SELECT * FROM period WHERE locked = 1 AND start_date > ?1 ORDER BY start_date DESC LIMIT 1",
    )
    .bind(d2s(p.start))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let partial = load::mid_period_lock(c).await?.filter(|d| *d > p.end);
    let last = match (last, partial) {
        (None, None) => return Ok(()),
        (_, Some(d)) => format!("{:02}/{}", d.month() as u8, d.year()),
        (Some(last), None) => month(&row_period(&last)?),
    };
    Err(AppError::conflict(
        "has_dependents",
        format!(
            "Chưa mở khóa được kỳ {}: kỳ {last} vẫn đang khóa và lấy số dư từ kỳ này. Mở khóa lần lượt từ kỳ {last} trở về trước.",
            month(p)
        ),
    ))
}

pub(super) async fn check_account_unused(
    c: &mut SqliteConnection,
    a: &Account,
) -> Result<(), AppError> {
    let code = a.code.as_str();
    let used = |msg: String| Err(AppError::conflict("account_in_use", msg));
    let nets = crate::account_move::nets(c, a.id).await?;
    if !nets.is_empty() {
        let total: i64 = nets.iter().map(|(_, n)| n).sum();
        let left = match total {
            0 => format!("còn số dư của {} đối tượng", nets.len()),
            n => format!(
                "còn số dư {} {} đồng",
                if n > 0 { "Nợ" } else { "Có" },
                crate::closing_ops::fmt_money(n.abs())
            ),
        };
        return used(format!(
            "TK {code} {left}. Chuyển hết số dư sang tài khoản khác rồi ngừng theo dõi."
        ));
    }
    if crate::closing_rules::uses(c, code).await? {
        return used(format!(
            "TK {code} đang nằm trong cặp kết chuyển cuối kỳ. Đổi ở màn Cặp kết chuyển rồi ngừng theo dõi."
        ));
    }
    let bank: Option<String> =
        sqlx::query_scalar("SELECT code FROM bank_account WHERE gl_account = ?1 AND active = 1")
            .bind(code)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    if let Some(bank) = bank {
        return used(format!(
            "TK {code} đang gắn với tài khoản ngân hàng {bank}. Đổi tài khoản kế toán ở đó rồi ngừng theo dõi."
        ));
    }
    let item: Option<String> = sqlx::query_scalar(
        "SELECT code FROM stock_item WHERE active = 1 AND (inventory_account = ?1 OR cogs_account = ?1) \
         ORDER BY code LIMIT 1",
    )
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some(item) = item {
        return used(format!(
            "TK {code} đang là TK kho hoặc TK giá vốn của mặt hàng {item}. Đổi tài khoản của các mặt hàng đó rồi ngừng theo dõi."
        ));
    }
    Ok(())
}
