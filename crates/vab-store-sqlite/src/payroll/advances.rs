use super::posting::cash_voucher;
use super::*;
use std::collections::VecDeque;

struct Ledger {
    open: VecDeque<(Date, i64)>,
    excess: i64,
    last_advance: Option<Date>,
}

impl Ledger {
    fn new() -> Self {
        Self {
            open: VecDeque::new(),
            excess: 0,
            last_advance: None,
        }
    }

    fn debit(&mut self, date: Date, amount: i64) {
        let used = amount.min(self.excess);
        self.excess -= used;
        if amount > used {
            self.open.push_back((date, amount - used));
        }
        self.last_advance = Some(date);
    }

    fn credit(&mut self, amount: i64) {
        let mut left = amount;
        while left > 0 {
            let Some(front) = self.open.front_mut() else {
                self.excess += left;
                return;
            };
            if front.1 > left {
                front.1 -= left;
                return;
            }
            left -= front.1;
            self.open.pop_front();
        }
    }

    fn balance(&self) -> i64 {
        self.open.iter().map(|o| o.1).sum::<i64>() - self.excess
    }
}

pub(super) async fn register(
    c: &mut SqliteConnection,
    date: Date,
    overdue_days: i64,
) -> Result<AdvanceRegister, AppError> {
    let rows: Vec<(i64, String, String, String, String, i64)> = sqlx::query_as(
        "SELECT COALESCE(em.id, 0), o.code, o.name, en.posting_date, l.side, l.amount \
         FROM ledger_line l JOIN ledger_entry en ON en.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id LEFT JOIN employee em ON em.object_id = o.id \
         WHERE a.code LIKE '141%' AND en.voided = 0 AND en.posting_date <= ?1 \
           AND (em.id IS NOT NULL OR o.kind = 'employee') \
         ORDER BY o.code, en.posting_date, en.entry_no, l.line_no",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: Vec<AdvanceRow> = Vec::new();
    let mut cur: Option<(i64, String, String, Ledger)> = None;
    let mut finish = |entry: Option<(i64, String, String, Ledger)>| {
        let Some((id, code, name, l)) = entry else {
            return;
        };
        let balance = l.balance();
        if balance == 0 {
            return;
        }
        let oldest = l.open.front().map(|o| o.0);
        let age = oldest.map(|d| (date - d).whole_days());
        out.push(AdvanceRow {
            employee_id: id,
            code,
            name,
            balance,
            last_date: l.last_advance.map(d2s),
            oldest_date: oldest.map(d2s),
            age_days: age,
            overdue: age.is_some_and(|a| a > overdue_days),
        });
    };
    for (id, code, name, posted, side, amount) in rows {
        if cur.as_ref().is_none_or(|c| c.1 != code) {
            finish(cur.take());
            cur = Some((id, code, name, Ledger::new()));
        }
        let (_, _, _, l) = cur.as_mut().expect("current employee");
        if side == "D" {
            l.debit(s2d(&posted)?, amount);
        } else {
            l.credit(amount);
        }
    }
    finish(cur.take());
    let total = out.iter().map(|r| r.balance).sum();
    let overdue_total = out.iter().filter(|r| r.overdue).map(|r| r.balance).sum();
    Ok(AdvanceRegister {
        date: d2s(date),
        overdue_days,
        rows: out,
        total,
        overdue_total,
    })
}

impl Db {
    pub(crate) async fn advance_register(
        &self,
        _actor: &Actor,
        date: Date,
        overdue_days: i64,
    ) -> Result<AdvanceRegister, AppError> {
        if !(1..=3650).contains(&overdue_days) {
            return Err(bad("Số ngày quá hạn phải từ 1 đến 3650."));
        }
        let mut r = self.read().await?;
        register(&mut r, date, overdue_days).await
    }

    pub(crate) async fn give_advance(
        &self,
        actor: &Actor,
        input: &AdvanceCashInput,
    ) -> Result<AdvanceVoucherView, AppError> {
        cash_move(self, actor, input, true).await
    }

    pub(crate) async fn refund_advance(
        &self,
        actor: &Actor,
        input: &AdvanceCashInput,
    ) -> Result<AdvanceVoucherView, AppError> {
        cash_move(self, actor, input, false).await
    }
}

async fn cash_move(
    db_: &Db,
    actor: &Actor,
    input: &AdvanceCashInput,
    give: bool,
) -> Result<AdvanceVoucherView, AppError> {
    let account = input.account.trim().to_owned();
    if !(account.starts_with("111") || account.starts_with("112")) {
        return Err(bad(
            "Tài khoản tiền phải là tiền mặt (111) hoặc tiền gửi (112).",
        ));
    }
    if input.amount <= 0 {
        return Err(bad("Số tiền phải lớn hơn 0."));
    }
    let memo_extra = input.memo.trim();
    if memo_extra.chars().count() > 200 {
        return Err(bad("Nội dung tối đa 200 ký tự."));
    }
    in_tx!(db_, |tx| {
        let c = tx.c();
        account_ok(
            c,
            &account,
            if give {
                "chi tạm ứng"
            } else {
                "hoàn ứng"
            },
            &["asset"],
        )
        .await?;
        let m = master_by_id(c, input.employee_id).await?;
        let o = object_id(
            &sqlx::query_scalar::<_, Vec<u8>>("SELECT object_id FROM employee WHERE id = ?1")
                .bind(input.employee_id)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?,
        )?;
        let before = register(c, input.date, 3650)
            .await?
            .rows
            .into_iter()
            .find(|r| r.employee_id == input.employee_id)
            .map_or(0, |r| r.balance);
        if !give {
            let least = advance_balances(c, input.date)
                .await?
                .get(&input.employee_id)
                .copied()
                .unwrap_or(0);
            if input.amount > least {
                let later = if least < before {
                    " Sau ngày đó đã có khoản trừ lương hoặc hoàn ứng khác."
                } else {
                    ""
                };
                return Err(AppError::conflict(
                    "advance_over_balance",
                    format!(
                        "{} hoàn ứng {} nhưng số tạm ứng còn hoàn được từ ngày đó chỉ là {}.{later} Hãy giảm số tiền.",
                        m.code,
                        input.amount,
                        least.max(0)
                    ),
                ));
            }
        }
        let base = if give {
            format!("Chi tạm ứng cho {} {}", m.code, m.name)
        } else {
            format!("{} {} hoàn ứng", m.code, m.name)
        };
        let memo = if memo_extra.is_empty() {
            base
        } else {
            format!("{base} — {memo_extra}")
        };
        let line = if give {
            pair("141", &account, input.amount, &memo, Some(o), None)
        } else {
            pair(&account, "141", input.amount, &memo, None, Some(o))
        };
        let v = VoucherInput {
            object_id: Some(o),
            ..cash_voucher(&account, !give, input.date, memo, vec![line])
        };
        let saved = save_in_tx(c, actor, None, &v, None).await?;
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
        sqlx::query(
            "INSERT INTO salary_advance_doc (voucher_id, employee_id, kind, doc_date, amount, account, created_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
        )
        .bind(id_bytes(saved.voucher.id))
        .bind(input.employee_id)
        .bind(if give { "advance" } else { "refund" })
        .bind(d2s(input.date))
        .bind(input.amount)
        .bind(&account)
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
        audit::append(
            c,
            &actor.username,
            if give {
                "advance_given"
            } else {
                "advance_refunded"
            },
            &m.code,
            &input.amount.to_string(),
        )
        .await?;
        let after = if give {
            before + input.amount
        } else {
            before - input.amount
        };
        Ok::<AdvanceVoucherView, AppError>(AdvanceVoucherView {
            voucher_no: saved.voucher.voucher_no.as_str().to_owned(),
            amount: input.amount,
            balance: after,
        })
    })
}
