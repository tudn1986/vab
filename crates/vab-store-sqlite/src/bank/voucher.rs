use super::rules::{rules, suggest};
use super::*;
use crate::invoice_lines::{TaxedLine, expand};
use crate::posting::context_for;
use crate::stock::pks;
use crate::vouchers::{act_in_tx, save_in_tx};
use vab_app::input::VoucherLineInput;
use vab_domain::tax::TaxDirection;
use vab_domain::workflow::WorkflowAction;

async fn functional_lines(
    c: &mut SqliteConnection,
    input: &BankVoucherInput,
    bank: &str,
    money_in: bool,
    date: Date,
    memo: &str,
) -> Result<Vec<VoucherLineInput>, AppError> {
    let rules = context_for(c, date, None).await?.tax;
    let taxed: Vec<TaxedLine<'_>> = input
        .lines
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let contra = l.account.trim();
            let object = l.object.or(input.object);
            TaxedLine {
                no: k + 1,
                debit: if money_in { bank } else { contra },
                credit: if money_in { contra } else { bank },
                debit_object: if money_in { None } else { object },
                credit_object: if money_in { object } else { None },
                amount: l.amount,
                memo: if l.memo.trim().is_empty() {
                    memo
                } else {
                    l.memo.trim()
                },
                dims: l.dims,
                vat_code: l.vat_code.as_deref(),
                vat_amount: l.vat_amount,
                vat_account: match (money_in, contra) {
                    (true, _) => "33311",
                    (false, a) if a.starts_with("21") || a.starts_with("241") => "1332",
                    (false, _) => "1331",
                },
                non_deductible: l.non_deductible,
                invoice: l.invoice.as_ref(),
            }
        })
        .collect();
    let dir = if money_in {
        TaxDirection::Output
    } else {
        TaxDirection::Input
    };
    expand(&taxed, dir, &rules)
}

fn foreign_lines(
    input: &BankVoucherInput,
    bank: &str,
    money_in: bool,
    memo: &str,
) -> Result<Vec<VoucherLineInput>, AppError> {
    input
        .lines
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let n = k + 1;
            if l.invoice.is_some() || l.vat_code.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                return Err(bad(format!(
                    "Dòng {n}: chứng từ ngoại tệ lập từ sao kê không ghi hóa đơn GTGT; ghi hóa đơn ở chứng từ mua hoặc chứng từ nghiệp vụ khác."
                )));
            }
            if l.amount <= 0 {
                return Err(bad(format!("Dòng {n}: số tiền phải lớn hơn 0.")));
            }
            let contra = l.account.trim().to_owned();
            let object = l.object.or(input.object);
            Ok(VoucherLineInput {
                debit_code: Some(if money_in { bank.to_owned() } else { contra.clone() }),
                credit_code: Some(if money_in { contra } else { bank.to_owned() }),
                debit_object: if money_in { None } else { object },
                credit_object: if money_in { object } else { None },
                original: Some(l.amount),
                memo: if l.memo.trim().is_empty() { memo.to_owned() } else { l.memo.trim().to_owned() },
                dims: l.dims,
                ..VoucherLineInput::default()
            })
        })
        .collect()
}

async fn voucher_from_stmts(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &BankVoucherInput,
) -> Result<BankVoucherResult, AppError> {
    let stmts = open_stmts(c, &input.stmt_ids).await?;
    let (bank, currency) = (stmts[0].account.clone(), stmts[0].currency.clone());
    let money_in = stmts[0].amount > 0;
    if stmts.iter().any(|s| (s.amount > 0) != money_in) {
        return Err(bad(
            "Các dòng sao kê được chọn phải cùng là tiền vào hoặc cùng là tiền ra.",
        ));
    }
    if input.lines.is_empty() {
        return Err(bad("Nhập ít nhất một dòng tài khoản đối ứng."));
    }
    let mut filled = input.clone();
    for (k, l) in filled.lines.iter_mut().enumerate() {
        if l.account.trim().is_empty() {
            let (field, side) = if money_in {
                ("credit", crate::pairs::soft::Side::Credit)
            } else {
                ("debit", crate::pairs::soft::Side::Debit)
            };
            l.account = crate::pairs::soft::missing(
                c,
                k + 1,
                field,
                side,
                Some(&bank),
                "tài khoản đối ứng",
            )
            .await?;
        }
    }
    let input = &filled;
    for (k, l) in input.lines.iter().enumerate() {
        let a = l.account.trim();
        if a == bank {
            return Err(bad(format!(
                "Dòng {}: tài khoản đối ứng trùng tài khoản ngân hàng.",
                k + 1
            )));
        }
    }
    let last = stmts
        .iter()
        .map(|s| s.date.as_str())
        .max()
        .unwrap_or_default();
    let date = match input
        .date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(d) => s2d(d)?,
        None => s2d(last)?,
    };
    let memo = match input.memo.trim() {
        "" => match stmts[0].description.trim() {
            "" if money_in => "Thu tiền gửi theo sao kê ngân hàng".to_owned(),
            "" => "Chi tiền gửi theo sao kê ngân hàng".to_owned(),
            d => d.to_owned(),
        },
        m => m.to_owned(),
    };
    let foreign = !currency.is_empty();
    let lines = if foreign {
        foreign_lines(input, &bank, money_in, &memo)?
    } else {
        functional_lines(c, input, &bank, money_in, date, &memo).await?
    };
    let total = lines
        .iter()
        .try_fold(0i64, |s, l| {
            s.checked_add(if foreign { l.original } else { l.amount }.unwrap_or(0))
        })
        .ok_or_else(|| bad("Tổng số tiền quá lớn."))?;
    let want: i64 = stmts.iter().map(|s| s.amount.abs()).sum();
    if total != want {
        return Err(AppError::conflict(
            "bank_amount_mismatch",
            format!(
                "Tổng các dòng hạch toán (gồm thuế) khác số tiền trên sao kê, lệch {}.",
                total - want
            ),
        ));
    }
    let mut v = pks(date, memo, lines);
    v.voucher_type = if money_in { "BC" } else { "BN" }.to_owned();
    v.voucher_no = input
        .voucher_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    v.object_id = input
        .object
        .or_else(|| input.lines.iter().find_map(|l| l.object));
    if foreign {
        v.currency = Some(currency);
        v.exchange_rate = input
            .exchange_rate
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        v.rate_reason = input.rate_reason.trim().to_owned();
    }
    let saved = save_in_tx(c, actor, None, &v, None).await?;
    let vid = saved.voucher.id;
    act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
    let book: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT e.entry_no, l.line_no FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voucher_id = ?1 AND e.voided = 0 AND a.code = ?2 ORDER BY l.line_no",
    )
    .bind(vid.blob())
    .bind(&bank)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let book: Vec<BankBookRef> = book
        .into_iter()
        .map(|(entry_no, line_no)| BankBookRef { entry_no, line_no })
        .collect();
    let ids: Vec<i64> = stmts.iter().map(|s| s.id).collect();
    write_match(c, actor, &bank, &ids, &book).await?;
    let no = saved.voucher.voucher_no.as_str().to_owned();
    audit::append(
        c,
        &actor.username,
        "bank_voucher",
        &no,
        &format!(
            "{bank}, dòng sao kê {}",
            ids.iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )
    .await?;
    Ok(BankVoucherResult {
        voucher_id: vid.to_string(),
        voucher_no: no,
        voucher_type: v.voucher_type,
        stmt_ids: ids,
    })
}

impl Db {
    pub(crate) async fn bank_voucher(
        &self,
        actor: &Actor,
        input: &BankVoucherInput,
    ) -> Result<BankVoucherResult, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            voucher_from_stmts(c, actor, input).await
        })
    }

    pub(crate) async fn bank_voucher_batch(
        &self,
        actor: &Actor,
        input: &BankBatchInput,
    ) -> Result<BankBatchResult, AppError> {
        if input.stmt_ids.is_empty() || input.stmt_ids.len() > 500 {
            return Err(bad("Chọn từ 1 đến 500 dòng sao kê."));
        }
        let mut out = BankBatchResult {
            created: Vec::new(),
            skipped: Vec::new(),
        };
        for id in &input.stmt_ids {
            let plan = {
                let mut r = self.read().await?;
                let rules = rules(&mut r).await?;
                match open_stmts(&mut r, &[*id]).await {
                    Ok(s) => match suggest(&rules, &s[0]) {
                        Some(g) => Ok(BankVoucherInput {
                            stmt_ids: vec![*id],
                            memo: g.memo,
                            object: g.object,
                            lines: vec![BankVoucherLine {
                                account: g.contra_account,
                                amount: s[0].amount.abs(),
                                ..BankVoucherLine::default()
                            }],
                            ..BankVoucherInput::default()
                        }),
                        None => Err("Chưa có quy tắc nào khớp dòng này.".to_owned()),
                    },
                    Err(e) => Err(e.message_vi),
                }
            };
            let done = match plan {
                Ok(v) => self.bank_voucher(actor, &v).await.map_err(|e| e.message_vi),
                Err(e) => Err(e),
            };
            match done {
                Ok(v) => out.created.push(v),
                Err(reason) => out.skipped.push(BankBatchSkip {
                    stmt_id: *id,
                    reason,
                }),
            }
        }
        Ok(out)
    }
}
