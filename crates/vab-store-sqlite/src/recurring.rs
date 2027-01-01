use crate::codec::*;
use crate::invoice_lines::{TaxedLine, expand};
use crate::posting::context_for;
use crate::stock::{bad, clean_code};
use crate::vouchers::{act_in_tx, load_voucher, save_in_tx, unpost_for_edit_in_tx};
use crate::{Db, audit, db, in_tx};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use time::Date;
use vab_app::AppError;
use vab_app::advance::LineInvoice;
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::recurring::*;
use vab_domain::amortization::Month;
use vab_domain::permission::{Actor, Function};
use vab_domain::tax::{TaxDirection, TaxRole, TaxRules, compute_vat};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId, VoucherStatus};

mod invoice;
use invoice::{clean_invoice, invoice_of, with_invoice};

const SELECT: &str = "SELECT id, code, name, voucher_type, day_of_month, start_month, end_month, active, template FROM recurring_voucher";

#[derive(Clone, Serialize, Deserialize)]
struct Body {
    memo: String,
    object_id: Option<ObjectId>,
    currency: Option<String>,
    lines: Vec<VoucherLineInput>,
    #[serde(default)]
    invoice: Option<RecurringInvoiceTemplate>,
}

#[derive(Clone)]
struct Tpl {
    id: i64,
    code: String,
    name: String,
    voucher_type: String,
    day: u32,
    start: Month,
    end: Option<Month>,
    active: bool,
    body: Body,
}

impl Tpl {
    fn in_range(&self, m: Month) -> bool {
        m >= self.start && self.end.is_none_or(|e| m <= e)
    }

    fn date_in(&self, m: Month) -> Date {
        let last = m.last_day();
        let d = self.day.min(u32::from(last.day()));
        Date::from_calendar_date(m.year(), last.month(), u8::try_from(d).unwrap_or(1))
            .unwrap_or(last)
    }

    fn voucher_for(&self, m: Month) -> VoucherInput {
        let date = self.date_in(m);
        let sub = |s: &str| {
            s.replace("{MM}", &format!("{:02}", m.month()))
                .replace("{YYYY}", &m.year().to_string())
        };
        VoucherInput {
            memo: sub(&self.body.memo),
            object_id: self.body.object_id,
            currency: self.body.currency.clone(),
            ..VoucherInput::new(
                self.voucher_type.clone(),
                date,
                date,
                self.body
                    .lines
                    .iter()
                    .map(|l| VoucherLineInput {
                        memo: sub(&l.memo),
                        ..l.clone()
                    })
                    .collect(),
            )
        }
    }
}

fn month_arg(s: &str, what: &str) -> Result<Month, AppError> {
    Month::parse(s).ok_or_else(|| bad(format!("{what} phải có dạng yyyy-MM.")))
}

fn tpl_of(r: &SqliteRow) -> Result<Tpl, AppError> {
    let start: String = col(r, "start_month")?;
    let end: Option<String> = col(r, "end_month")?;
    let body: String = col(r, "template")?;
    Ok(Tpl {
        id: col(r, "id")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        voucher_type: col(r, "voucher_type")?,
        day: u32::try_from(col::<i64>(r, "day_of_month")?).unwrap_or(1),
        start: Month::parse(&start).ok_or_else(|| AppError::internal("recurring start_month"))?,
        end: end
            .map(|e| Month::parse(&e).ok_or_else(|| AppError::internal("recurring end_month")))
            .transpose()?,
        active: col::<i64>(r, "active")? != 0,
        body: serde_json::from_str(&body).map_err(AppError::internal)?,
    })
}

async fn load_all(c: &mut SqliteConnection) -> Result<Vec<Tpl>, AppError> {
    let rows = sqlx::query(crate::sqlsafe::sql(&[SELECT, " ORDER BY code"]))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    rows.iter().map(tpl_of).collect()
}

async fn load_one(c: &mut SqliteConnection, id: i64) -> Result<Tpl, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[SELECT, " WHERE id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("mẫu chứng từ định kỳ"))?;
    tpl_of(&r)
}

async fn account_code(
    c: &mut SqliteConnection,
    id: vab_domain::AccountId,
) -> Result<String, AppError> {
    sqlx::query_scalar::<_, String>("SELECT code FROM account WHERE id = ?1")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| bad("Tài khoản không tồn tại."))
}

async fn object_label(c: &mut SqliteConnection, id: Option<ObjectId>) -> Result<String, AppError> {
    let Some(id) = id else {
        return Ok(String::new());
    };
    let r: Option<(String, String)> =
        sqlx::query_as("SELECT code, name FROM accounting_object WHERE id = ?1")
            .bind(id.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    Ok(r.map(|(code, name)| format!("{code} - {name}"))
        .unwrap_or_default())
}

async fn normalize_lines(
    c: &mut SqliteConnection,
    lines: &[VoucherLineInput],
) -> Result<Vec<VoucherLineInput>, AppError> {
    if lines.is_empty() {
        return Err(bad("Mẫu cần ít nhất một dòng hạch toán."));
    }
    let mut out = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        if l.tax.is_some() {
            return Err(bad(format!(
                "Dòng {}: hóa đơn thuế khai ở phần Hóa đơn của mẫu, không gắn vào từng dòng; số và ngày hóa đơn nhập khi lập chứng từ mỗi tháng.",
                i + 1
            )));
        }
        let debit = match (l.debit_account, l.debit_code.as_deref().map(str::trim)) {
            (Some(id), _) => Some(account_code(c, id).await?),
            (None, Some(code)) if !code.is_empty() => Some(code.to_owned()),
            _ => None,
        };
        let credit = match (l.credit_account, l.credit_code.as_deref().map(str::trim)) {
            (Some(id), _) => Some(account_code(c, id).await?),
            (None, Some(code)) if !code.is_empty() => Some(code.to_owned()),
            _ => None,
        };
        out.push(VoucherLineInput {
            debit_account: None,
            credit_account: None,
            debit_code: debit,
            credit_code: credit,
            rate: None,
            tax: None,
            ..l.clone()
        });
    }
    Ok(out)
}

async fn view_of(c: &mut SqliteConnection, t: &Tpl) -> Result<RecurringView, AppError> {
    let mut lines = Vec::with_capacity(t.body.lines.len());
    let mut total = 0i64;
    for l in &t.body.lines {
        total += l.original.or(l.amount).unwrap_or(0);
        lines.push(RecurringLineView {
            debit_account: l.debit_code.clone().unwrap_or_default(),
            credit_account: l.credit_code.clone().unwrap_or_default(),
            amount: l.amount.unwrap_or(0),
            original: l.original,
            debit_object: l.debit_object.map(|x| x.to_string()),
            credit_object: l.credit_object.map(|x| x.to_string()),
            debit_object_label: object_label(c, l.debit_object).await?,
            credit_object_label: object_label(c, l.credit_object).await?,
            memo: l.memo.clone(),
            dims: l.dims,
        });
    }
    let (runs, last): (i64, Option<String>) =
        sqlx::query_as("SELECT COUNT(*), MAX(month) FROM recurring_run WHERE recurring_id = ?1")
            .bind(t.id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    Ok(RecurringView {
        id: t.id,
        code: t.code.clone(),
        name: t.name.clone(),
        voucher_type: t.voucher_type.clone(),
        day_of_month: t.day,
        start_month: t.start.to_string(),
        end_month: t.end.map(|m| m.to_string()),
        active: t.active,
        memo: t.body.memo.clone(),
        object_id: t.body.object_id.map(|x| x.to_string()),
        object_label: object_label(c, t.body.object_id).await?,
        currency: t.body.currency.clone(),
        lines,
        invoice: t.body.invoice.clone(),
        total,
        runs: u32::try_from(runs).unwrap_or(0),
        last_month: last,
    })
}

async fn done_voucher(
    c: &mut SqliteConnection,
    id: i64,
    month: Month,
) -> Result<Option<(VoucherId, String)>, AppError> {
    let r: Option<(Vec<u8>, String)> = sqlx::query_as(
        "SELECT v.id, v.voucher_no FROM recurring_run r JOIN voucher v ON v.id = r.voucher_id \
         WHERE r.recurring_id = ?1 AND r.month = ?2 AND v.status <> 'cancelled' AND v.reversed_by IS NULL",
    )
    .bind(id)
    .bind(month.to_string())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    r.map(|(b, no)| Ok::<_, AppError>((VoucherId::from_uuid(uuid_of(&b)?), no)))
        .transpose()
}

pub(crate) async fn cash_flows(
    c: &mut SqliteConnection,
    as_of: Date,
    to: Date,
) -> Result<Vec<(Date, String, String, i64)>, AppError> {
    let rules = crate::load::tax_rules(c).await?;
    let cash = |a: &Option<String>| {
        a.as_deref()
            .is_some_and(|a| ["111", "112", "113"].iter().any(|p| a.starts_with(p)))
    };
    let mut out = Vec::new();
    for t in load_all(c)
        .await?
        .into_iter()
        .filter(|t| t.active && t.body.currency.is_none())
    {
        let mut m = Month::of(as_of);
        while m <= Month::of(to) {
            let date = t.date_in(m);
            if t.in_range(m)
                && date > as_of
                && date <= to
                && done_voucher(c, t.id, m).await?.is_none()
            {
                let rate = t
                    .body
                    .invoice
                    .as_ref()
                    .and_then(|i| rules.rate_on(&i.vat_code, date))
                    .map(|r| r.percent);
                let mut net = 0i64;
                for l in &t.body.lines {
                    let base = l.amount.unwrap_or(0);
                    let vat = rate.map_or(Ok(0), |p| compute_vat(base, p))?;
                    let sign = i64::from(cash(&l.debit_code)) - i64::from(cash(&l.credit_code));
                    net += sign * (base + vat);
                }
                if net != 0 {
                    out.push((date, t.code.clone(), t.name.clone(), net));
                }
            }
            m = m.plus(1);
        }
    }
    Ok(out)
}

async fn invoice_missing(
    c: &mut SqliteConnection,
    id: i64,
    month: Month,
    voucher: VoucherId,
) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM recurring_run WHERE recurring_id = ?1 AND month = ?2 AND invoice_missing = 1 \
         AND NOT EXISTS (SELECT 1 FROM invoice_line i WHERE i.voucher_id = ?3)",
    )
    .bind(id)
    .bind(month.to_string())
    .bind(voucher.blob())
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

struct Parsed {
    code: String,
    name: String,
    voucher_type: String,
    day: u32,
    start: Month,
    end: Option<Month>,
    active: bool,
    body: Body,
}

async fn parse_input(c: &mut SqliteConnection, i: &RecurringInput) -> Result<Parsed, AppError> {
    let name = i.name.trim();
    if name.is_empty() {
        return Err(bad("Tên mẫu không được để trống."));
    }
    let voucher_type = i.voucher_type.trim();
    if voucher_type.is_empty() {
        return Err(bad("Chưa chọn loại chứng từ."));
    }
    if !(1..=31).contains(&i.day_of_month) {
        return Err(bad("Ngày trong tháng phải từ 1 đến 31."));
    }
    let start = month_arg(&i.start_month, "Tháng bắt đầu")?;
    let end = i
        .end_month
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| month_arg(s, "Tháng kết thúc"))
        .transpose()?;
    if end.is_some_and(|e| e < start) {
        return Err(bad("Tháng kết thúc không được trước tháng bắt đầu."));
    }
    Ok(Parsed {
        code: clean_code(&i.code, "mẫu chứng từ định kỳ")?,
        name: name.to_owned(),
        voucher_type: voucher_type.to_owned(),
        day: i.day_of_month,
        start,
        end,
        active: i.active,
        body: Body {
            memo: i.memo.trim().to_owned(),
            object_id: i.object_id,
            currency: i
                .currency
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            lines: normalize_lines(c, &i.lines).await?,
            invoice: i
                .invoice
                .as_ref()
                .map(|x| clean_invoice(x, i.currency.as_deref()))
                .transpose()?,
        },
    })
}

fn tpl_from(id: i64, p: &Parsed) -> Tpl {
    Tpl {
        id,
        code: p.code.clone(),
        name: p.name.clone(),
        voucher_type: p.voucher_type.clone(),
        day: p.day,
        start: p.start,
        end: p.end,
        active: p.active,
        body: p.body.clone(),
    }
}

impl Db {
    async fn recurring_dry_run(&self, actor: &Actor, t: &Tpl) -> Result<(), AppError> {
        let mut input = t.voucher_for(t.start);
        let mut tx = self.begin().await?;
        let r = async {
            let c = tx.c();
            if let Some(i) = &t.body.invoice {
                let sample = RecurringInvoiceData {
                    number: "0".into(),
                    date: d2s(input.voucher_date),
                    series: "MAU".into(),
                    ..RecurringInvoiceData::default()
                };
                let rules = context_for(c, input.posting_date, None).await?.tax;
                input.lines = with_invoice(&input.lines, i, &sample, &rules)?;
            }
            save_in_tx(c, actor, None, &input, None).await
        }
        .await;
        tx.rollback().await;
        match r {
            Ok(_) => Ok(()),
            Err(e) if matches!(e.code, "period_closed" | "period_locked") => Ok(()),
            Err(mut e) => {
                e.message_vi = format!("Mẫu chưa hợp lệ: {}", e.message_vi);
                Err(e)
            }
        }
    }

    pub(crate) async fn list_recurring(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<RecurringView>, AppError> {
        let mut r = self.read().await?;
        let mut out = Vec::new();
        for t in load_all(&mut r).await? {
            out.push(view_of(&mut r, &t).await?);
        }
        Ok(out)
    }

    pub(crate) async fn recurring_due(
        &self,
        _actor: &Actor,
        month: &str,
    ) -> Result<Vec<RecurringDueView>, AppError> {
        let m = month_arg(month, "Tháng")?;
        let mut r = self.read().await?;
        let mut out = Vec::new();
        let rules = crate::load::tax_rules(&mut r).await?;
        for t in load_all(&mut r).await? {
            let done = done_voucher(&mut r, t.id, m).await?;
            let invoice_state = match (&done, &t.body.invoice) {
                (Some((v, _)), _) if invoice_missing(&mut r, t.id, m, *v).await? => "missing",
                (_, None) => "none",
                (Some(_), Some(_)) => "done",
                (None, Some(_)) => "needed",
            };
            let vat = t
                .body
                .invoice
                .as_ref()
                .and_then(|i| rules.rate_on(&i.vat_code, t.date_in(m)))
                .map(|rate| {
                    t.body
                        .lines
                        .iter()
                        .map(|l| compute_vat(l.amount.unwrap_or(0), rate.percent))
                        .sum::<Result<i64, _>>()
                })
                .transpose()?
                .unwrap_or(0);
            let state = if !t.in_range(m) {
                "out_of_range"
            } else if done.is_some() {
                "done"
            } else if !t.active {
                "inactive"
            } else {
                "pending"
            };
            out.push(RecurringDueView {
                id: t.id,
                code: t.code.clone(),
                name: t.name.clone(),
                voucher_type: t.voucher_type.clone(),
                date: d2s(t.date_in(m)),
                state: state.to_owned(),
                voucher_id: done.as_ref().map(|(v, _)| v.to_string()),
                voucher_no: done.map(|(_, no)| no),
                vat,
                invoice_state: invoice_state.to_owned(),
                total: t
                    .body
                    .lines
                    .iter()
                    .map(|l| l.original.or(l.amount).unwrap_or(0))
                    .sum(),
                currency: t.body.currency.clone(),
            });
        }
        Ok(out)
    }

    pub(crate) async fn create_recurring(
        &self,
        actor: &Actor,
        input: &RecurringInput,
    ) -> Result<RecurringView, AppError> {
        self.insert_recurring(actor, input).await
    }

    async fn insert_recurring(
        &self,
        actor: &Actor,
        input: &RecurringInput,
    ) -> Result<RecurringView, AppError> {
        let p = {
            let mut c = self.write_conn().await?;
            parse_input(&mut c, input).await?
        };
        self.recurring_dry_run(actor, &tpl_from(0, &p)).await?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let dup: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM recurring_voucher WHERE code = ?1")
                    .bind(&p.code)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if dup > 0 {
                return Err(AppError::conflict(
                    "recurring_code_taken",
                    format!("Mã mẫu {} đã được dùng.", p.code),
                ));
            }
            let id = sqlx::query(
                "INSERT INTO recurring_voucher (code, name, voucher_type, day_of_month, start_month, end_month, active, template, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )
            .bind(&p.code)
            .bind(&p.name)
            .bind(&p.voucher_type)
            .bind(i64::from(p.day))
            .bind(p.start.to_string())
            .bind(p.end.map(|m| m.to_string()))
            .bind(i64::from(p.active))
            .bind(serde_json::to_string(&p.body).map_err(AppError::internal)?)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(c, &actor.username, "recurring_created", &p.code, "").await?;
            view_of(c, &tpl_from(id, &p)).await
        })
    }

    pub(crate) async fn update_recurring(
        &self,
        actor: &Actor,
        id: i64,
        input: &RecurringInput,
    ) -> Result<RecurringView, AppError> {
        let p = {
            let mut c = self.write_conn().await?;
            load_one(&mut c, id).await?;
            parse_input(&mut c, input).await?
        };
        self.recurring_dry_run(actor, &tpl_from(id, &p)).await?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = load_one(c, id).await?;
            let dup: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM recurring_voucher WHERE code = ?1 AND id <> ?2",
            )
            .bind(&p.code)
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if dup > 0 {
                return Err(AppError::conflict(
                    "recurring_code_taken",
                    format!("Mã mẫu {} đã được dùng.", p.code),
                ));
            }
            sqlx::query(
                "UPDATE recurring_voucher SET code=?2, name=?3, voucher_type=?4, day_of_month=?5, start_month=?6, end_month=?7, \
                 active=?8, template=?9 WHERE id=?1",
            )
            .bind(id)
            .bind(&p.code)
            .bind(&p.name)
            .bind(&p.voucher_type)
            .bind(i64::from(p.day))
            .bind(p.start.to_string())
            .bind(p.end.map(|m| m.to_string()))
            .bind(i64::from(p.active))
            .bind(serde_json::to_string(&p.body).map_err(AppError::internal)?)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "recurring_updated", &old.code, &p.code).await?;
            view_of(c, &tpl_from(id, &p)).await
        })
    }

    pub(crate) async fn create_recurring_from_voucher(
        &self,
        actor: &Actor,
        input: &RecurringFromVoucher,
    ) -> Result<RecurringView, AppError> {
        let v = {
            let mut c = self.write_conn().await?;
            load_voucher(&mut c, input.voucher_id).await?.0
        };
        let invoice = invoice_of(&v.lines)?;
        let mut lines = Vec::with_capacity(v.lines.len());
        for l in &v.lines {
            if l.tax.as_ref().is_some_and(|t| t.role == TaxRole::Vat) {
                continue;
            }
            lines.push(VoucherLineInput {
                debit_account: Some(l.debit_account),
                credit_account: Some(l.credit_account),
                amount: l.amount.foreign.is_none().then_some(l.amount.amount.get()),
                original: l.amount.foreign.as_ref().map(|f| f.original.get()),
                debit_object: l.debit_object,
                credit_object: l.credit_object,
                memo: l.memo.clone(),
                dims: l.dims,
                ..VoucherLineInput::default()
            });
        }
        let invoice = match invoice {
            Some((mut t, vat)) => {
                if let Some(id) = vat {
                    let mut c = self.write_conn().await?;
                    t.vat_account = account_code(&mut c, id).await?;
                }
                Some(t)
            }
            None => None,
        };
        self.insert_recurring(
            actor,
            &RecurringInput {
                code: input.code.clone(),
                name: input.name.clone(),
                voucher_type: v.voucher_type.as_str().to_owned(),
                day_of_month: input.day_of_month,
                start_month: input.start_month.clone(),
                end_month: input.end_month.clone(),
                active: true,
                memo: v.memo.clone(),
                object_id: v.object_id,
                currency: v.currency.map(|c| c.to_string()),
                lines,
                invoice,
            },
        )
        .await
    }

    pub(crate) async fn delete_recurring(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let t = load_one(c, id).await?;
            sqlx::query("DELETE FROM recurring_run WHERE recurring_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM recurring_voucher WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "recurring_deleted", &t.code, "").await?;
            Ok::<(), AppError>(())
        })
    }

    async fn recurring_run_one(
        &self,
        actor: &Actor,
        t: &Tpl,
        month: Month,
        input: &RecurringRunInput,
    ) -> Result<(bool, String), AppError> {
        let post = input.post;
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some((_, no)) = done_voucher(c, t.id, month).await? {
                return Ok::<(bool, String), AppError>((false, no));
            }
            let mut voucher = t.voucher_for(month);
            let data = input.invoices.iter().find(|x| x.id == t.id);
            let missing = match (&t.body.invoice, data) {
                (Some(i), Some(x)) => {
                    let rules = context_for(c, voucher.posting_date, None).await?.tax;
                    voucher.lines = with_invoice(&voucher.lines, i, &x.invoice, &rules)?;
                    false
                }
                (Some(_), None) if !input.without_invoice => {
                    return Err(AppError::bad_request(
                        "recurring_invoice_needed",
                        "Cần số và ngày hóa đơn, hoặc chọn lập trước khi hóa đơn về.",
                    ));
                }
                (i, _) => i.is_some(),
            };
            let saved = save_in_tx(c, actor, None, &voucher, None).await?;
            let v = if post {
                act_in_tx(
                    c,
                    actor,
                    saved.voucher.id,
                    WorkflowAction::SelfPost,
                    "",
                    None,
                )
                .await?
            } else {
                saved
            };
            sqlx::query(
                "INSERT OR REPLACE INTO recurring_run (recurring_id, month, voucher_id, created_by, created_at, invoice_missing) VALUES (?1,?2,?3,?4,?5,?6)",
            )
            .bind(t.id)
            .bind(month.to_string())
            .bind(v.voucher.id.blob())
            .bind(&actor.username)
            .bind(t2s(now()))
            .bind(i64::from(missing))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "recurring_run",
                &t.code,
                &month.to_string(),
            )
            .await?;
            Ok((true, v.voucher.voucher_no.as_str().to_owned()))
        })
    }

    pub(crate) async fn recurring_run(
        &self,
        actor: &Actor,
        input: &RecurringRunInput,
    ) -> Result<RecurringRunView, AppError> {
        let month = month_arg(&input.month, "Tháng")?;
        let tpls = {
            let mut r = self.read().await?;
            load_all(&mut r).await?
        };
        let mut view = RecurringRunView {
            month: month.to_string(),
            created: 0,
            skipped: 0,
            failed: 0,
            items: Vec::new(),
        };
        for t in tpls.iter().filter(|t| {
            t.active && t.in_range(month) && (input.ids.is_empty() || input.ids.contains(&t.id))
        }) {
            let (status, no, message) = match self.recurring_run_one(actor, t, month, input).await {
                Ok((true, no)) => {
                    view.created += 1;
                    ("created", Some(no), String::new())
                }
                Ok((false, no)) => {
                    view.skipped += 1;
                    ("skipped", Some(no), "Tháng này đã có chứng từ.".to_owned())
                }
                Err(e) => {
                    view.failed += 1;
                    ("error", None, e.message_vi)
                }
            };
            view.items.push(RecurringRunItem {
                id: t.id,
                code: t.code.clone(),
                name: t.name.clone(),
                status: status.to_owned(),
                voucher_no: no,
                message,
            });
        }
        Ok(view)
    }

    pub(crate) async fn recurring_add_invoice(
        &self,
        actor: &Actor,
        id: i64,
        input: &RecurringInvoiceInput,
    ) -> Result<RecurringRunItem, AppError> {
        let month = month_arg(&input.month, "Tháng")?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let t = load_one(c, id).await?;
            let (vid, no) = done_voucher(c, id, month).await?.ok_or_else(|| {
                bad(format!(
                    "Mẫu {} chưa lập chứng từ của tháng {month}.",
                    t.code
                ))
            })?;
            let tpl = match &t.body.invoice {
                Some(i) if invoice_missing(c, id, month, vid).await? => i,
                _ => {
                    return Err(AppError::conflict(
                        "recurring_invoice_done",
                        format!("Chứng từ {no} đã có hóa đơn hoặc mẫu không có phần hóa đơn."),
                    ));
                }
            };
            let (v, _, rate_reason) = load_voucher(c, vid).await?;
            let posted = v.status == VoucherStatus::Posted;
            if posted {
                unpost_for_edit_in_tx(
                    c,
                    actor,
                    vid,
                    Function::GeneralJournal,
                    "Bổ sung hóa đơn định kỳ",
                )
                .await?;
            }
            let mut lines = Vec::with_capacity(v.lines.len());
            for l in &v.lines {
                lines.push(VoucherLineInput {
                    debit_code: Some(account_code(c, l.debit_account).await?),
                    credit_code: Some(account_code(c, l.credit_account).await?),
                    amount: Some(l.amount.amount.get()),
                    debit_object: l.debit_object,
                    credit_object: l.credit_object,
                    memo: l.memo.clone(),
                    dims: l.dims,
                    ..VoucherLineInput::default()
                });
            }
            let rules = context_for(c, v.posting_date, None).await?.tax;
            let voucher = VoucherInput {
                voucher_no: Some(v.voucher_no.as_str().to_owned()),
                memo: v.memo.clone(),
                object_id: v.object_id,
                rate_reason,
                ..VoucherInput::new(
                    v.voucher_type.as_str().to_owned(),
                    v.voucher_date,
                    v.posting_date,
                    with_invoice(&lines, tpl, &input.invoice, &rules)?,
                )
            };
            let saved = save_in_tx(c, actor, Some(vid), &voucher, None).await?;
            if posted {
                act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
            }
            sqlx::query("UPDATE recurring_run SET invoice_missing = 0 WHERE recurring_id = ?1 AND month = ?2")
                .bind(id)
                .bind(month.to_string())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "recurring_invoice_added",
                &t.code,
                &month.to_string(),
            )
            .await?;
            let notes: Vec<String> = saved.warnings.into_iter().map(|w| w.message).collect();
            Ok(RecurringRunItem {
                id,
                code: t.code.clone(),
                name: t.name.clone(),
                status: "created".to_owned(),
                voucher_no: Some(no),
                message: notes.join(" "),
            })
        })
    }
}

vab_app::recurring_ops!(impl_port);

impl Db {
    pub fn recurring(&self) -> vab_app::service::RecurringService<'_, Db> {
        vab_app::service::RecurringService::new(self)
    }
}
