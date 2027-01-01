use crate::codec::*;
use crate::stock::pks;
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::stock::StockCancelInput;
use vab_app::vat::*;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

async fn balances(
    c: &mut SqliteConnection,
    prefix: &str,
    to: Date,
) -> Result<Vec<(String, i64)>, AppError> {
    sqlx::query_as(
        "SELECT a.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date <= ?2 AND a.code LIKE ?1 || '%' \
         GROUP BY a.code HAVING net <> 0 ORDER BY a.code",
    )
    .bind(prefix)
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

async fn balance(c: &mut SqliteConnection, prefix: &str, to: Date) -> Result<i64, AppError> {
    Ok(balances(c, prefix, to).await?.iter().map(|(_, n)| n).sum())
}

async fn output_left(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Vec<(String, i64)>, AppError> {
    sqlx::query_as(
        "SELECT a.code, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN account ca ON ca.id = l.contra_account_id \
         WHERE e.voided = 0 AND e.kind <> 'opening' AND e.posting_date BETWEEN ?1 AND ?2 AND a.code LIKE '33311%' \
           AND NOT (l.side = 'D' AND (COALESCE(ca.code, '') LIKE '111%' OR COALESCE(ca.code, '') LIKE '112%')) \
         GROUP BY a.code HAVING net <> 0 ORDER BY a.code",
    )
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

fn pair(output: &[(String, i64)], input: &[(String, i64)]) -> Vec<(String, String, i64)> {
    let total = |side: &[(String, i64)]| side.iter().map(|(_, n)| n).sum::<i64>();
    let mut left = total(output).min(total(input)).max(0);
    let mut have: Vec<(&str, i64)> = input
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(a, n)| (a.as_str(), *n))
        .collect();
    let mut out = Vec::new();
    for (debit, n) in output.iter().filter(|(_, n)| *n > 0) {
        let mut need = (*n).min(left);
        for (credit, m) in &mut have {
            let x = need.min(*m);
            if x > 0 {
                out.push((debit.clone(), (*credit).to_owned(), x));
                *m -= x;
                need -= x;
                left -= x;
            }
        }
    }
    out
}

fn why_nothing(output: i64, input: i64, payable: i64) -> String {
    let old = if payable > 0 {
        " Số còn phải nộp trên TK 33311 là của các kỳ trước: lập phiếu nộp thuế, không khấu trừ vào kỳ này."
    } else {
        ""
    };
    if output <= 0 {
        format!(
            "Trong kỳ không còn thuế GTGT đầu ra (TK 33311) chưa khấu trừ nên không lập bút toán; thuế đầu vào chuyển sang kỳ sau.{old}"
        )
    } else if input <= 0 {
        "Đến cuối kỳ TK 133 không còn số dư Nợ để khấu trừ nên không lập bút toán; thuế đầu ra của kỳ phải nộp cả. Còn hóa đơn mua chưa ghi sổ thì ghi sổ rồi khấu trừ lại."
            .to_owned()
    } else {
        "Không có số nào để khấu trừ trong kỳ.".to_owned()
    }
}

fn view(
    row: (i64, String, String, i64, Option<String>, i64),
    payable: i64,
    carry: i64,
) -> VatOffsetView {
    VatOffsetView {
        id: row.0,
        from: row.1,
        to: row.2,
        amount: row.3,
        voucher_no: row.4,
        active: row.5 == 1,
        payable_after: payable,
        carry_forward_after: carry,
        reason: None,
    }
}

const SELECT: &str = "SELECT o.id, o.from_date, o.to_date, o.amount, v.voucher_no, o.active \
                      FROM vat_offset o JOIN voucher v ON v.id = o.voucher_id";

async fn after(c: &mut SqliteConnection, to: Date) -> Result<(i64, i64), AppError> {
    let payable = -balance(c, "33311", to).await?;
    let carry = balance(c, "1331", to).await? + balance(c, "1332", to).await?;
    Ok((payable, carry))
}

impl Db {
    pub(crate) async fn vat_offset_post(
        &self,
        actor: &Actor,
        input: &VatOffsetInput,
    ) -> Result<VatOffsetView, AppError> {
        if input.from > input.to {
            return Err(AppError::bad_request(
                "invalid_input",
                "Ngày bắt đầu kỳ phải trước hoặc bằng ngày kết thúc.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let last: Option<String> =
                sqlx::query_scalar("SELECT MAX(to_date) FROM vat_offset WHERE active = 1")
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if last.as_deref().is_some_and(|l| l >= d2s(input.to).as_str()) {
                return Err(AppError::conflict(
                    "vat_offset_order",
                    "Đã có kết chuyển thuế đến cùng ngày hoặc muộn hơn. Hãy hủy kết chuyển đó trước, hoặc chọn kỳ sau.",
                ));
            }
            let output = output_left(c, input.from, input.to).await?;
            let mut deductible = balances(c, "1331", input.to).await?;
            deductible.extend(balances(c, "1332", input.to).await?);
            let pairs = pair(&output, &deductible);
            let total: i64 = pairs.iter().map(|(_, _, n)| n).sum();
            if total == 0 {
                let (p, k) = after(c, input.to).await?;
                let sum = |side: &[(String, i64)]| side.iter().map(|(_, n)| n).sum::<i64>();
                return Ok::<VatOffsetView, AppError>(VatOffsetView {
                    id: 0,
                    from: d2s(input.from),
                    to: d2s(input.to),
                    amount: 0,
                    voucher_no: None,
                    active: false,
                    payable_after: p,
                    carry_forward_after: k,
                    reason: Some(why_nothing(sum(&output), sum(&deductible), p)),
                });
            }
            let memo = format!(
                "Kết chuyển thuế GTGT được khấu trừ từ {} đến {}",
                d2s(input.from),
                d2s(input.to)
            );
            let lines = pairs
                .into_iter()
                .map(|(debit, credit, amount)| VoucherLineInput {
                    debit_code: Some(debit),
                    credit_code: Some(credit),
                    amount: Some(amount),
                    memo: memo.clone(),
                    ..Default::default()
                })
                .collect();
            let saved = save_in_tx(c, actor, None, &pks(input.to, memo, lines), None).await?;
            if saved.voucher.status != VoucherStatus::Posted {
                act_in_tx(
                    c,
                    actor,
                    saved.voucher.id,
                    WorkflowAction::SelfPost,
                    "",
                    None,
                )
                .await?;
            }
            let id = sqlx::query(
                "INSERT INTO vat_offset (from_date, to_date, amount, voucher_id, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            )
            .bind(d2s(input.from))
            .bind(d2s(input.to))
            .bind(total)
            .bind(saved.voucher.id.as_uuid().as_bytes().to_vec())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(
                c,
                &actor.username,
                "vat_offset",
                &d2s(input.to),
                &total.to_string(),
            )
            .await?;
            let (p, k) = after(c, input.to).await?;
            Ok(VatOffsetView {
                id,
                from: d2s(input.from),
                to: d2s(input.to),
                amount: total,
                voucher_no: Some(saved.voucher.voucher_no.as_str().to_owned()),
                active: true,
                payable_after: p,
                carry_forward_after: k,
                reason: None,
            })
        })
    }

    pub(crate) async fn vat_offsets(&self, _actor: &Actor) -> Result<Vec<VatOffsetView>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as(crate::sqlsafe::sql(&[
                SELECT,
                " ORDER BY o.to_date DESC, o.id DESC",
            ]))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        Ok(rows.into_iter().map(|x| view(x, 0, 0)).collect())
    }

    pub(crate) async fn vat_offset_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(Vec<u8>, i64, String)> =
                sqlx::query_as("SELECT voucher_id, active, to_date FROM vat_offset WHERE id = ?1")
                    .bind(id)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let Some((vid, active, to)) = row else {
                return Err(AppError::not_found("kết chuyển thuế"));
            };
            if active != 1 {
                return Err(AppError::conflict(
                    "already_cancelled",
                    "Kết chuyển này đã được hủy.",
                ));
            }
            let last: Option<String> =
                sqlx::query_scalar("SELECT MAX(to_date) FROM vat_offset WHERE active = 1")
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if last.as_deref() != Some(to.as_str()) {
                return Err(AppError::conflict(
                    "not_latest_offset",
                    "Chỉ hủy được kết chuyển thuế gần nhất.",
                ));
            }
            let voucher = VoucherId::from_uuid(uuid_of(&vid)?);
            act_in_tx(
                c,
                actor,
                voucher,
                WorkflowAction::Cancel,
                &input.reason,
                input.date,
            )
            .await?;
            sqlx::query("UPDATE vat_offset SET active = 0 WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "vat_offset_cancelled",
                &to,
                &input.reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

vab_app::vat_ops_ops!(impl_port);

impl Db {
    pub fn vat_ops(&self) -> vab_app::service::VatOpsService<'_, Db> {
        vab_app::service::VatOpsService::new(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(x: &[(&str, i64)]) -> Vec<(String, i64)> {
        x.iter().map(|(a, n)| ((*a).to_owned(), *n)).collect()
    }

    #[test]
    fn rep_006_pairs_run_through_both_sides_in_order() {
        let got = pair(
            &side(&[("333111", 50), ("333112", 70)]),
            &side(&[("13311", 60), ("13312", 30)]),
        );
        let want = [
            ("333111", "13311", 50),
            ("333112", "13311", 10),
            ("333112", "13312", 30),
        ]
        .map(|(d, c, n)| (d.to_owned(), c.to_owned(), n));
        assert_eq!(got, want);
        let got = pair(
            &side(&[("333111", 40), ("333112", -10)]),
            &side(&[("1331", 100)]),
        );
        assert_eq!(got, [("333111".to_owned(), "1331".to_owned(), 30)]);
        assert!(pair(&[], &side(&[("1331", 5)])).is_empty());
        assert!(pair(&side(&[("33311", 5)]), &side(&[("1331", -5)])).is_empty());
    }
}
