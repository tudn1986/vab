use super::interest::{object_id, vn};
use super::*;
use crate::stock::pks;
use crate::vouchers::act_in_tx;
use crate::vouchers::save_in_tx;
use vab_app::input::VoucherLineInput;
use vab_domain::VoucherId;
use vab_domain::workflow::WorkflowAction;

pub(super) async fn list(
    c: &mut SqliteConnection,
    contract: Option<i64>,
    id: Option<i64>,
) -> Result<Vec<LoanVoucherView>, AppError> {
    let rows = sqlx::query(
        "SELECT l.id, l.contract_id, l.kind, l.doc_date, l.principal, l.accrued, l.interest, l.voucher_id, v.voucher_no, v.voucher_type, \
         l.principal_fc, l.accrued_fc, l.interest_fc, l.rate \
         FROM loan_voucher l JOIN voucher v ON v.id = l.voucher_id \
         WHERE (?1 IS NULL OR l.contract_id = ?1) AND (?2 IS NULL OR l.id = ?2) ORDER BY l.doc_date DESC, l.id DESC",
    )
    .bind(contract)
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(LoanVoucherView {
                id: col(r, "id")?,
                contract_id: col(r, "contract_id")?,
                kind: col(r, "kind")?,
                date: col(r, "doc_date")?,
                principal: col(r, "principal")?,
                accrued: col(r, "accrued")?,
                interest: col(r, "interest")?,
                voucher_id: get_voucher_id(r, "voucher_id")?.to_string(),
                voucher_no: col(r, "voucher_no")?,
                voucher_type: col(r, "voucher_type")?,
                principal_fc: col(r, "principal_fc")?,
                accrued_fc: col(r, "accrued_fc")?,
                interest_fc: col(r, "interest_fc")?,
                rate: col(r, "rate")?,
            })
        })
        .collect()
}

pub(super) async fn tracks_fx(c: &mut SqliteConnection, code: &str) -> Result<bool, AppError> {
    let t: Option<bool> = sqlx::query_scalar("SELECT track_fx FROM account WHERE code = ?1")
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    Ok(t.unwrap_or(false))
}

fn old_dong_accrual(
    ctx: &vab_domain::posting::PostingContext,
    account: &str,
    currency: vab_domain::CurrencyCode,
    object: ObjectId,
    lend: bool,
    accrued: i64,
    accrued_dong: i64,
) -> (i64, i64) {
    let Some(id) = ctx
        .accounts
        .values()
        .find(|a| a.account.code.to_string() == account)
        .map(|a| a.account.id)
    else {
        return (0, 0);
    };
    let k = if lend { 1 } else { -1 };
    let plain = k * ctx
        .plain_balances
        .get(&(id, Some(object)))
        .copied()
        .unwrap_or(0);
    let on_book = ctx
        .book_balances
        .get(&(id, currency, Some(object)))
        .map_or(0, |b| (k * b.fc_net).max(0));
    if on_book >= accrued || plain <= 0 {
        return (0, 0);
    }
    let missing = accrued - on_book;
    (
        missing,
        fx::share(accrued_dong, missing, accrued).min(plain),
    )
}

fn line(
    account: &str,
    cash: &str,
    money_in: bool,
    object: Option<ObjectId>,
    amount: i64,
    memo: &str,
) -> VoucherLineInput {
    let (debit, credit) = if money_in {
        (cash, account)
    } else {
        (account, cash)
    };
    VoucherLineInput {
        debit_code: Some(debit.to_owned()),
        credit_code: Some(credit.to_owned()),
        debit_object: object.filter(|_| !money_in),
        credit_object: object.filter(|_| money_in),
        amount: Some(amount),
        memo: memo.to_owned(),
        ..VoucherLineInput::default()
    }
}

async fn check_after_cancelled_draw(
    c: &mut SqliteConnection,
    v: &LoanVoucherView,
) -> Result<(), AppError> {
    let items = load(c).await?;
    let it = items
        .iter()
        .find(|x| x.id == v.contract_id)
        .ok_or_else(|| AppError::not_found("khế ước"))?;
    let kind = (cur_filter(&items, it), it.foreign());
    let days = balances_from(
        c,
        &it.account,
        &it.lender_code,
        it.lend,
        s2d(&v.date)?,
        kind,
    )
    .await?;
    let Some((day, short)) = days.into_iter().find(|x| x.1 < 0) else {
        return Ok(());
    };
    let by: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT v.voucher_no FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         JOIN account a ON a.id = l.account_id JOIN accounting_object o ON o.id = l.object_id JOIN voucher v ON v.id = e.voucher_id \
         WHERE e.voided = 0 AND e.posting_date = ?3 AND a.code = ?1 AND o.code = ?2 AND l.side = ?4 ORDER BY v.voucher_no LIMIT 5",
    )
    .bind(&it.account)
    .bind(&it.lender_code)
    .bind(d2s(day))
    .bind(if it.lend { "C" } else { "D" })
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let (gave, back) = if it.lend {
        ("giải ngân", "thu nợ")
    } else {
        ("nhận nợ", "trả nợ")
    };
    let vouchers = if by.is_empty() {
        String::new()
    } else {
        format!(" {}", by.join(", "))
    };
    Err(AppError::conflict(
        "loan_over_paid",
        format!(
            "Hủy {} thì dư nợ của {} âm {} đồng vào ngày {}, vì đã có {back} dựa vào lần {gave} này. Hãy hủy chứng từ {back}{vouchers} trước.",
            v.voucher_no,
            it.lender_code,
            -short,
            vn(day)
        ),
    ))
}

impl Db {
    pub(crate) async fn create_loan_voucher(
        &self,
        actor: &Actor,
        id: i64,
        input: &LoanVoucherInput,
    ) -> Result<LoanVoucherView, AppError> {
        let draw = match input.kind.as_str() {
            "draw" => true,
            "settle" => false,
            _ => {
                return Err(bad(
                    "Loại chứng từ phải là nhận nợ, giải ngân hoặc trả nợ, thu nợ.",
                ));
            }
        };
        let date = date_arg("Ngày chứng từ", &input.date)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let items = load(c).await?;
            let it = items
                .iter()
                .find(|x| x.id == id)
                .ok_or_else(|| AppError::not_found("khế ước"))?;
            if !it.active() {
                return Err(bad(format!(
                    "Khế ước {} đã tất toán: mở lại khế ước trước khi lập chứng từ.",
                    it.code
                )));
            }
            let (principal, accrued, interest) = if it.foreign() {
                (input.principal_fc, input.accrued_fc, input.interest_fc)
            } else {
                (input.principal, input.accrued, input.interest)
            };
            if principal < 0 || accrued < 0 || interest < 0 {
                return Err(bad("Số tiền không được âm."));
            }
            if draw && (principal == 0 || accrued != 0 || interest != 0) {
                return Err(bad(
                    "Chứng từ nhận tiền vay, giải ngân chỉ ghi số gốc, lớn hơn 0.",
                ));
            }
            if principal + accrued + interest == 0 {
                return Err(bad(if it.foreign() {
                    format!("Nhập số gốc hoặc số lãi theo {}.", it.currency)
                } else {
                    "Nhập số gốc hoặc số lãi.".into()
                }));
            }
            if date < it.start {
                return Err(bad(format!(
                    "Ngày chứng từ trước ngày vay {} của khế ước.",
                    vn(it.start)
                )));
            }
            let cash = input.cash_account.trim();
            let bank = cash.starts_with("112");
            if !bank && !cash.starts_with("111") {
                return Err(bad("Chọn tài khoản tiền mặt (111) hoặc tiền gửi (112)."));
            }
            account_ok(c, cash, "tiền", &["asset"]).await?;
            let kind = (cur_filter(&items, it), it.foreign());
            let days = balances_from(c, &it.account, &it.lender_code, it.lend, date, kind).await?;
            if draw {
                let (day, pair) = days
                    .iter()
                    .copied()
                    .max_by_key(|x| x.1)
                    .unwrap_or((date, 0));
                let limit: i64 = items
                    .iter()
                    .filter(|x| {
                        x.active()
                            && x.account == it.account
                            && x.lender_code == it.lender_code
                            && x.currency == it.currency
                    })
                    .map(Item::units)
                    .sum();
                if pair + principal > limit {
                    return Err(AppError::conflict(
                        "loan_over_limit",
                        format!(
                            "Dư nợ {pair} ở ngày {} cộng số nhận {} vượt tổng số tiền {limit} của các khế ước đang hiệu lực với {}. Hãy giảm số gốc, hoặc sửa số tiền của khế ước.",
                            vn(day),
                            principal,
                            it.lender_code
                        ),
                    ));
                }
            } else if principal > 0 {
                let (day, pair) = days
                    .iter()
                    .copied()
                    .min_by_key(|x| x.1)
                    .unwrap_or((date, 0));
                if principal > pair {
                    let hint = if day > date {
                        " Sau ngày chứng từ đã có trả nợ, thu nợ khác: hãy giảm số gốc, hoặc hủy chứng từ ghi sau rồi lập lại theo thứ tự ngày."
                    } else {
                        " Hãy giảm số gốc, hoặc ghi chứng từ nhận nợ, giải ngân còn thiếu trước."
                    };
                    return Err(AppError::conflict(
                        "loan_over_paid",
                        format!(
                            "Số gốc {} lớn hơn dư nợ trên sổ ({}) đến ngày {}.{hint}",
                            principal,
                            pair.max(0),
                            vn(day)
                        ),
                    ));
                }
            }
            let open_dong = accruals(c).await?.get(&id).map_or(0, |x| x.0);
            let open = if it.foreign() {
                accruals_fc(c).await?.get(&id).copied().unwrap_or(0)
            } else {
                open_dong
            };
            if accrued > open {
                return Err(AppError::conflict(
                    "loan_over_accrued",
                    format!(
                        "Lãi đã ghi nhận chưa thanh toán của khế ước {} còn {open}: phần lãi vượt ghi vào ô lãi ghi thẳng.",
                        it.code
                    ),
                ));
            }
            let (interest_account, accrual_account) =
                interest_accounts(c, it.lend, &it.interest_account, &it.accrual_account).await?;
            let object = object_id(c, &it.lender_code).await?;
            let money_in = draw != it.lend;
            let default_memo = format!(
                "{} khế ước {}",
                match (draw, it.lend) {
                    (true, false) => "Nhận tiền vay",
                    (true, true) => "Giải ngân cho vay",
                    (false, false) => "Trả nợ vay",
                    (false, true) => "Thu nợ cho vay",
                },
                it.code
            );
            let memo = match input.memo.trim() {
                "" => default_memo,
                m => m.to_owned(),
            };
            let voucher_type = match (money_in, bank) {
                (true, true) => "BC",
                (true, false) => "PT",
                (false, true) => "BN",
                (false, false) => "PC",
            };
            let no = input
                .voucher_no
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let mut lines = Vec::new();
            for (account, object, amount, what) in [
                (&it.account, Some(object), principal, "gốc"),
                (&accrual_account, Some(object), accrued, "lãi đã ghi nhận"),
                (&interest_account, None, interest, "lãi"),
            ] {
                if amount > 0 {
                    let text = if draw {
                        memo.clone()
                    } else {
                        format!("{memo}: {what}")
                    };
                    let mut l = line(account, cash, money_in, object, amount, &text);
                    if it.foreign() {
                        l.amount = None;
                        l.original = Some(amount);
                    }
                    if what == "lãi" {
                        l.dims = input.dims;
                    }
                    lines.push((what, l));
                }
            }
            let mut v = pks(date, memo, Vec::new());
            v.voucher_type = voucher_type.to_owned();
            v.voucher_no = no;
            v.object_id = Some(object);
            let mut booked = (principal, accrued, interest);
            let mut fc = None;
            if it.foreign() {
                let money = fx::Fx::load(c, &it.currency).await?;
                let rate = money.rate(c, &input.rate, date).await?.ok_or_else(|| {
                    bad(format!(
                        "Chưa có tỷ giá {} tại ngày chứng từ: nhập tỷ giá.",
                        it.currency
                    ))
                })?;
                v.currency = Some(it.currency.clone());
                v.exchange_rate = Some(rate.to_string());
                v.rate_reason = format!("Tỷ giá giao dịch của khế ước {}", it.code);
                v.cash_functional = input.cash_functional;
                let accrued_dong = if accrued == open {
                    open_dong
                } else {
                    fx::share(open_dong, accrued, open)
                };
                let accrual_tracked = tracks_fx(c, &accrual_account).await?;
                let ctx = crate::posting::context_for(c, date, Some("PKT")).await?;
                let (old_fc, old_dong) = if accrual_tracked && accrued > 0 {
                    old_dong_accrual(
                        &ctx,
                        &accrual_account,
                        money.currency.code,
                        object,
                        it.lend,
                        accrued,
                        accrued_dong,
                    )
                } else {
                    (0, 0)
                };
                let cash_in_dong = input.cash_functional || !tracks_fx(c, cash).await?;
                if old_fc > 0 && !cash_in_dong {
                    return Err(bad(format!(
                        "Lãi của khế ước {} còn phần ghi bằng đồng từ bản trước: chọn thu, trả bằng tiền đồng, hoặc hủy lần tính lãi rồi tính lại.",
                        it.code
                    )));
                }
                if let Some(at) = lines.iter().position(|x| x.0 == "lãi đã ghi nhận") {
                    if !accrual_tracked {
                        lines[at].1.amount = Some(accrued_dong);
                    } else if old_fc > 0 {
                        let mut old = lines[at].1.clone();
                        old.original = None;
                        old.amount = Some(old_dong);
                        old.dong_only = true;
                        if old_fc == accrued {
                            lines[at] = ("lãi đã ghi nhận", old);
                        } else {
                            lines[at].1.original = Some(accrued - old_fc);
                            lines.insert(at + 1, ("lãi đã ghi nhận", old));
                        }
                    }
                }
                booked = (
                    money.dong(principal, rate)?,
                    accrued_dong,
                    money.dong(interest, rate)?,
                );
                fc = Some((principal, accrued, interest, rate.to_string()));
                let diff = if !accrual_tracked {
                    money.dong(accrued, rate)? - accrued_dong
                } else if old_fc > 0 {
                    money.dong(old_fc, rate)? - old_dong
                } else {
                    0
                };
                if cash_in_dong && diff != 0 {
                    let gain = (diff > 0) == money_in;
                    let account = if gain {
                        ctx.fx_gain_account
                    } else {
                        ctx.fx_loss_account
                    }
                    .ok_or_else(|| bad("Chưa khai báo tài khoản chênh lệch tỷ giá (515/635)."))?;
                    let cash_id = ctx
                        .accounts
                        .values()
                        .find(|a| a.account.code.to_string() == cash)
                        .map(|a| a.account.id);
                    let (debit, credit) = if gain {
                        (cash_id, Some(account))
                    } else {
                        (Some(account), cash_id)
                    };
                    lines.push((
                        "chênh lệch",
                        VoucherLineInput {
                            debit_account: debit,
                            credit_account: credit,
                            amount: Some(diff.abs()),
                            memo: "Chênh lệch tỷ giá thực hiện".into(),
                            dong_only: true,
                            ..VoucherLineInput::default()
                        },
                    ));
                }
            }
            v.lines = lines.into_iter().map(|x| x.1).collect();
            let saved = save_in_tx(c, actor, None, &v, None).await?;
            let vid = saved.voucher.id;
            act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
            let no = saved.voucher.voucher_no.as_str().to_owned();
            if it.foreign() {
                booked.0 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(l.amount), 0) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
                     JOIN account a ON a.id = l.account_id WHERE e.voucher_id = ?1 AND e.voided = 0 AND a.code = ?2",
                )
                .bind(vid.blob())
                .bind(&it.account)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            }
            let row = sqlx::query(
                "INSERT INTO loan_voucher (contract_id, kind, doc_date, principal, accrued, interest, voucher_id, created_by, created_at, \
                 principal_fc, accrued_fc, interest_fc, rate) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            )
            .bind(id)
            .bind(&input.kind)
            .bind(d2s(date))
            .bind(booked.0)
            .bind(booked.1)
            .bind(booked.2)
            .bind(vid.blob())
            .bind(&actor.username)
            .bind(t2s(now()))
            .bind(fc.as_ref().map(|x| x.0))
            .bind(fc.as_ref().map(|x| x.1))
            .bind(fc.as_ref().map(|x| x.2))
            .bind(fc.as_ref().map(|x| x.3.clone()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(c, &actor.username, "loan_voucher", &it.code, &no).await?;
            list(c, None, Some(row))
                .await?
                .pop()
                .ok_or_else(|| AppError::not_found("chứng từ của khế ước"))
        })
    }

    pub(crate) async fn cancel_loan_voucher(
        &self,
        actor: &Actor,
        id: i64,
        input: &LoanCancelInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = list(c, None, Some(id))
                .await?
                .pop()
                .ok_or_else(|| AppError::not_found("chứng từ của khế ước"))?;
            sqlx::query("DELETE FROM loan_voucher WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let vid: VoucherId = v.voucher_id.parse().map_err(AppError::from)?;
            act_in_tx(c, actor, vid, WorkflowAction::Cancel, &input.reason, None).await?;
            if v.kind == "draw" {
                check_after_cancelled_draw(c, &v).await?;
            }
            audit::append(
                c,
                &actor.username,
                "loan_voucher_cancelled",
                &v.voucher_no,
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}
