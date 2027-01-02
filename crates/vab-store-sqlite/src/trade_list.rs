use crate::codec::*;
use crate::trade::view_of;
use crate::{Db, db};
use time::Date;
use vab_app::AppError;
use vab_app::trade::TradeView;
use vab_domain::VoucherId;
use vab_domain::permission::Actor;

impl Db {
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn list_trades_page(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        from: Date,
        to: Date,
        limit: i64,
        offset: i64,
        status: Option<&str>,
        text: Option<&str>,
    ) -> Result<Vec<TradeView>, AppError> {
        let (status, text) = list_filters(status, text)?;
        let mut r = self.read().await?;
        let sql = crate::sqlsafe::sql(&[
            "SELECT t.voucher_id ",
            TRADE_LIST_WHERE,
            " ORDER BY t.doc_date DESC, t.voucher_id DESC LIMIT ?6 OFFSET ?7",
        ]);
        let ids: Vec<Vec<u8>> = sqlx::query_scalar(sql)
            .bind(d2s(from))
            .bind(d2s(to))
            .bind(kind.map(str::trim).filter(|s| !s.is_empty()))
            .bind(status)
            .bind(text)
            .bind(limit.clamp(1, 1000))
            .bind(offset.max(0))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for b in ids {
            out.push(view_of(&mut r, VoucherId::from_uuid(uuid_of(&b)?)).await?);
        }
        Ok(out)
    }

    pub(crate) async fn count_trades(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        from: Date,
        to: Date,
        status: Option<&str>,
        text: Option<&str>,
    ) -> Result<i64, AppError> {
        let (status, text) = list_filters(status, text)?;
        let mut r = self.read().await?;
        let sql = crate::sqlsafe::sql(&["SELECT COUNT(*) ", TRADE_LIST_WHERE]);
        let n: (i64,) = sqlx::query_as(sql)
            .bind(d2s(from))
            .bind(d2s(to))
            .bind(kind.map(str::trim).filter(|s| !s.is_empty()))
            .bind(status)
            .bind(text)
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
        Ok(n.0)
    }
}

const TRADE_LIST_WHERE: &str = "FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id \
     JOIN accounting_object o ON o.id = t.partner_id \
     WHERE v.status <> 'cancelled' AND t.doc_date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR t.kind = ?3) \
     AND (?4 IS NULL OR (?4 = 'active' AND v.status = 'posted' AND v.reversed_by IS NULL) \
          OR (?4 = 'draft' AND v.status = 'draft') OR (?4 = 'cancelled' AND v.status = 'posted' AND v.reversed_by IS NOT NULL)) \
     AND (?5 IS NULL OR instr(lower(v.voucher_no), ?5) > 0 OR instr(lower(t.invoice_no), ?5) > 0 \
          OR instr(lower(o.code), ?5) > 0 OR instr(lower(o.name), ?5) > 0)";

fn list_filters(
    status: Option<&str>,
    text: Option<&str>,
) -> Result<(Option<&'static str>, Option<String>), AppError> {
    let status = match status.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some("active") => Some("active"),
        Some("draft") => Some("draft"),
        Some("cancelled") => Some("cancelled"),
        Some(s) => {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Trạng thái lọc không hợp lệ: {s} (chọn active, draft hoặc cancelled)."),
            ));
        }
    };
    let text = text
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty());
    Ok((status, text))
}
