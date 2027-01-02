use crate::codec::*;
use crate::stock::{bad, clean_code, pks};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::advance::ReasonInput;
use vab_app::comparative::*;
use vab_app::input::VoucherLineInput;
use vab_domain::ObjectId;
use vab_domain::VoucherId;
use vab_domain::period::fiscal_year_code_for;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;

pub(crate) async fn saved(
    c: &mut SqliteConnection,
    statement: &str,
    from: Date,
    to: Date,
) -> Result<Option<ComparativeSaved>, AppError> {
    let head: Option<(String, String, String)> = sqlx::query_as(
        "SELECT note, updated_by, updated_at FROM comparative_set WHERE statement = ?1 AND from_date = ?2 AND to_date = ?3",
    )
    .bind(statement)
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((note, updated_by, updated_at)) = head else {
        return Ok(None);
    };
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT code, amount FROM comparative_figure WHERE statement = ?1 AND from_date = ?2 AND to_date = ?3 ORDER BY code",
    )
    .bind(statement)
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(Some(ComparativeSaved {
        note,
        updated_by,
        updated_at,
        figures: rows
            .into_iter()
            .map(|(code, amount)| ComparativeFigure { code, amount })
            .collect(),
    }))
}

async fn blank_rows(
    c: &mut SqliteConnection,
    statement: &str,
) -> Result<Vec<ComparativeRow>, AppError> {
    if statement == "TK" {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT code, name FROM account a WHERE substr(code, 1, 1) IN ('5','6','7','8') AND active = 1 \
             AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id) ORDER BY code",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        return Ok(rows
            .into_iter()
            .map(|(code, name)| ComparativeRow {
                code,
                name,
                level: 1,
                entry: true,
                amount: 0,
                parts: Vec::new(),
            })
            .collect());
    }
    let catalog = crate::package::catalog(c).await?;
    let def = STATEMENTS
        .contains(&statement)
        .then(|| catalog.statement(statement))
        .flatten()
        .ok_or_else(|| AppError::not_found(&format!("báo cáo {statement}")))?;
    Ok(def
        .indicators
        .iter()
        .map(|i| {
            let parts = formula_parts(&i.formula);
            ComparativeRow {
                code: i.code.clone(),
                name: i.name.clone(),
                level: i.level,
                entry: parts.is_none(),
                amount: 0,
                parts: parts.unwrap_or_default(),
            }
        })
        .collect())
}

fn fill_totals(rows: &mut [ComparativeRow]) {
    let mut values: BTreeMap<String, i64> =
        rows.iter().map(|r| (r.code.clone(), r.amount)).collect();
    for _ in 0..rows.len() {
        let mut moved = false;
        for r in rows.iter_mut().filter(|r| !r.entry) {
            let n = r
                .parts
                .iter()
                .map(|p| p.sign * values.get(&p.code).copied().unwrap_or(0))
                .sum();
            if n != r.amount {
                r.amount = n;
                values.insert(r.code.clone(), n);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
}

async fn form(
    c: &mut SqliteConnection,
    statement: &str,
    from: Date,
    to: Date,
) -> Result<ComparativeForm, AppError> {
    let mut rows = blank_rows(c, statement).await?;
    let set = saved(c, statement, from, to).await?;
    if let Some(s) = &set {
        for f in &s.figures {
            if let Some(r) = rows.iter_mut().find(|r| r.code == f.code) {
                r.amount = f.amount;
            }
        }
    }
    fill_totals(&mut rows);
    let start = crate::load::settings(c).await?.books_start_date;
    Ok(ComparativeForm {
        statement: statement.to_owned(),
        from: d2s(from),
        to: d2s(to),
        books_start: d2s(start),
        saved: set.is_some(),
        note: set.as_ref().map(|s| s.note.clone()).unwrap_or_default(),
        updated_by: set.as_ref().map(|s| s.updated_by.clone()),
        updated_at: set.map(|s| s.updated_at),
        rows,
    })
}

struct Acct {
    object_kind: Option<String>,
}

async fn leaf(c: &mut SqliteConnection, code: &str, no: usize) -> Result<Acct, AppError> {
    let r: Option<(Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT object_kind, active, (SELECT COUNT(*) FROM account k WHERE k.parent_id = a.id) FROM account a WHERE code = ?1",
    )
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match r {
        Some((object_kind, 1, 0)) => Ok(Acct { object_kind }),
        Some((_, _, 0)) => Err(bad(format!("Dòng {no}: TK {code} đã ngừng theo dõi."))),
        Some(_) => Err(bad(format!(
            "Dòng {no}: TK {code} còn tài khoản chi tiết, hãy chọn tài khoản chi tiết."
        ))),
        None => Err(bad(format!("Dòng {no}: không có TK {code}."))),
    }
}

async fn original_lines(
    c: &mut SqliteConnection,
    lines: &[VoucherLineInput],
) -> Result<Vec<VoucherLineInput>, AppError> {
    if lines.is_empty() {
        return Err(bad("Điều chỉnh cần ít nhất một dòng hạch toán."));
    }
    let mut out = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        let no = i + 1;
        if l.tax.is_some() || l.original.is_some() {
            return Err(bad(format!(
                "Dòng {no}: điều chỉnh hồi tố không nhập hóa đơn thuế và ngoại tệ."
            )));
        }
        if l.amount.unwrap_or(0) <= 0 {
            return Err(bad(format!("Dòng {no}: số tiền phải lớn hơn 0.")));
        }
        let mut codes = [String::new(), String::new()];
        for (k, (id, code, object)) in [
            (l.debit_account, &l.debit_code, l.debit_object),
            (l.credit_account, &l.credit_code, l.credit_object),
        ]
        .into_iter()
        .enumerate()
        {
            let code = match (id, code.as_deref().map(str::trim)) {
                (Some(id), _) => {
                    sqlx::query_scalar::<_, String>("SELECT code FROM account WHERE id = ?1")
                        .bind(id.blob())
                        .fetch_optional(&mut *c)
                        .await
                        .map_err(db)?
                        .unwrap_or_default()
                }
                (None, Some(s)) => s.to_owned(),
                _ => String::new(),
            };
            if code.is_empty() {
                return Err(bad(format!(
                    "Dòng {no}: thiếu tài khoản {}.",
                    if k == 0 { "Nợ" } else { "Có" }
                )));
            }
            for (p, why) in [
                (
                    "111",
                    "tiền của năm trước đã đối chiếu, không điều chỉnh hồi tố được",
                ),
                (
                    "112",
                    "tiền của năm trước đã đối chiếu, không điều chỉnh hồi tố được",
                ),
                (
                    "113",
                    "tiền của năm trước đã đối chiếu, không điều chỉnh hồi tố được",
                ),
                ("911", "hãy dùng thẳng TK doanh thu, chi phí"),
                ("4212", "lợi nhuận năm trước là 4211"),
            ] {
                if code.starts_with(p) {
                    return Err(bad(format!("Dòng {no}: không dùng TK {code}, {why}.")));
                }
            }
            if leaf(c, &code, no).await?.object_kind.is_some() && object.is_none() {
                return Err(bad(format!("Dòng {no}: TK {code} cần chọn đối tượng.")));
            }
            codes[k] = code;
        }
        let [d, k] = codes;
        if d == k && l.debit_object == l.credit_object {
            return Err(bad(format!("Dòng {no}: TK Nợ và TK Có giống nhau.")));
        }
        out.push(VoucherLineInput {
            debit_account: None,
            credit_account: None,
            debit_code: Some(d),
            credit_code: Some(k),
            rate: None,
            memo: l.memo.trim().to_owned(),
            ..l.clone()
        });
    }
    Ok(out)
}

fn codes(l: &VoucherLineInput) -> (&str, &str) {
    (
        l.debit_code.as_deref().unwrap_or(""),
        l.credit_code.as_deref().unwrap_or(""),
    )
}

fn posted_line(l: &VoucherLineInput) -> Option<VoucherLineInput> {
    let (d, k) = codes(l);
    let (d, k) = (posted_account(d), posted_account(k));
    if d == k && d == "4211" {
        return None;
    }
    Some(VoucherLineInput {
        debit_code: Some(d.to_owned()),
        credit_code: Some(k.to_owned()),
        ..l.clone()
    })
}

struct Stored {
    id: i64,
    code: String,
    voucher: Option<VoucherId>,
    voucher_no: Option<String>,
    posting: Date,
    error: Date,
    description: String,
    lines: Vec<VoucherLineInput>,
}

async fn stored(c: &mut SqliteConnection, id: Option<i64>) -> Result<Vec<Stored>, AppError> {
    let rows = sqlx::query(
        "SELECT r.*, v.voucher_no FROM retro_adjustment r LEFT JOIN voucher v ON v.id = r.voucher_id \
         WHERE (?1 IS NULL OR r.id = ?1) ORDER BY r.posting_date DESC, r.code",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(Stored {
                id: col(r, "id")?,
                code: col(r, "code")?,
                voucher: opt_blob_id(r, "voucher_id", VoucherId::from_uuid)?,
                voucher_no: col(r, "voucher_no")?,
                posting: s2d(&col::<String>(r, "posting_date")?)?,
                error: s2d(&col::<String>(r, "error_date")?)?,
                description: col(r, "description")?,
                lines: serde_json::from_str(&col::<String>(r, "lines")?)
                    .map_err(AppError::internal)?,
            })
        })
        .collect()
}

async fn object_of(
    c: &mut SqliteConnection,
    id: Option<ObjectId>,
) -> Result<Option<RetroObject>, AppError> {
    let Some(id) = id else { return Ok(None) };
    let r: Option<(String, String)> =
        sqlx::query_as("SELECT code, name FROM accounting_object WHERE id = ?1")
            .bind(id.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    Ok(r.map(|(code, name)| RetroObject { id, code, name }))
}

async fn retro_line(c: &mut SqliteConnection, l: &VoucherLineInput) -> Result<RetroLine, AppError> {
    let (d, k) = codes(l);
    let mut objects = [None, None];
    for (i, (code, id)) in [(d, l.debit_object), (k, l.credit_object)]
        .into_iter()
        .enumerate()
    {
        let tracked: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM account WHERE code = ?1 AND object_kind IS NOT NULL",
        )
        .bind(code)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        if tracked > 0 {
            objects[i] = object_of(c, id).await?;
        }
    }
    let [debit_object, credit_object] = objects;
    Ok(RetroLine {
        debit: d.to_owned(),
        credit: k.to_owned(),
        amount: l.amount.unwrap_or(0),
        debit_object,
        credit_object,
    })
}

pub(crate) async fn retro_effects(c: &mut SqliteConnection) -> Result<Vec<RetroEffect>, AppError> {
    let mut out = Vec::new();
    for s in stored(c, None).await? {
        let (mut original, mut posted) = (Vec::new(), Vec::new());
        for l in &s.lines {
            original.push(retro_line(c, l).await?);
            if let Some(p) = posted_line(l) {
                posted.push(retro_line(c, &p).await?);
            }
        }
        out.push(RetroEffect {
            code: s.code,
            description: s.description,
            posting_date: s.posting,
            error_date: s.error,
            original,
            posted,
        });
    }
    Ok(out)
}

async fn view_of(c: &mut SqliteConnection, s: Stored) -> Result<RetroView, AppError> {
    let mut lines = Vec::with_capacity(s.lines.len());
    let mut effect = 0i64;
    for l in &s.lines {
        let (d, k) = codes(l);
        let amount = l.amount.unwrap_or(0);
        let equity = |x: &str| is_result(x) || x.starts_with("421");
        effect += i64::from(equity(k)) * amount - i64::from(equity(d)) * amount;
        let posted = posted_line(l);
        let name = |o: Option<RetroObject>| o.map(|o| format!("{} - {}", o.code, o.name));
        lines.push(RetroLineView {
            debit: d.to_owned(),
            credit: k.to_owned(),
            amount,
            debit_object: name(object_of(c, l.debit_object).await?),
            credit_object: name(object_of(c, l.credit_object).await?),
            memo: l.memo.clone(),
            posted_debit: posted.as_ref().and_then(|p| p.debit_code.clone()),
            posted_credit: posted.and_then(|p| p.credit_code),
        });
    }
    Ok(RetroView {
        id: s.id,
        code: s.code,
        posting_date: d2s(s.posting),
        error_date: d2s(s.error),
        description: s.description,
        voucher_id: s.voucher.map(|v| v.to_string()),
        voucher_no: s.voucher_no,
        retained_effect: effect,
        lines,
    })
}

async fn retro_by_id(c: &mut SqliteConnection, id: i64) -> Result<Stored, AppError> {
    stored(c, Some(id))
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found("điều chỉnh hồi tố"))
}

async fn check_dates(c: &mut SqliteConnection, i: &RetroInput) -> Result<(), AppError> {
    let s = crate::load::settings(c).await?;
    let year = |d: Date| fiscal_year_code_for(d, s.fy_start_month);
    if year(i.error_date) >= year(i.posting_date) {
        return Err(bad(
            "Điều chỉnh hồi tố dùng cho sai sót của năm tài chính trước: ngày sai sót phải thuộc năm trước năm ghi sổ.",
        ));
    }
    if i.error_date < s.books_start_date {
        return Ok(());
    }
    if let Some((p, closed)) = crate::load::period_for(c, i.error_date).await?
        && !p.is_locked_on(i.error_date)
        && !closed
    {
        return Err(AppError::conflict(
            "retro_period_open",
            format!(
                "Kỳ của ngày sai sót {} còn mở trong VAB: hãy sửa thẳng chứng từ của kỳ đó. Nếu báo cáo năm đó đã nộp, khóa sổ năm đó trước rồi điều chỉnh hồi tố.",
                d2s(i.error_date)
            ),
        ));
    }
    Ok(())
}

impl Db {
    pub(crate) async fn list_comparatives(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<ComparativeSetInfo>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT s.*, (SELECT COUNT(*) FROM comparative_figure f WHERE f.statement = s.statement AND f.from_date = s.from_date \
             AND f.to_date = s.to_date) AS n FROM comparative_set s ORDER BY s.from_date DESC, s.to_date DESC, s.statement",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(ComparativeSetInfo {
                    statement: col(x, "statement")?,
                    from: col(x, "from_date")?,
                    to: col(x, "to_date")?,
                    note: col(x, "note")?,
                    figures: col(x, "n")?,
                    updated_by: col(x, "updated_by")?,
                    updated_at: col(x, "updated_at")?,
                })
            })
            .collect()
    }

    pub(crate) async fn comparative_form(
        &self,
        _actor: &Actor,
        statement: &str,
        from: Date,
        to: Date,
    ) -> Result<ComparativeForm, AppError> {
        let mut r = self.read().await?;
        form(&mut r, statement, from, to).await
    }

    pub(crate) async fn save_comparative(
        &self,
        actor: &Actor,
        input: &ComparativeInput,
    ) -> Result<ComparativeForm, AppError> {
        if input.from > input.to {
            return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
        }
        if input.note.chars().count() > 500 {
            return Err(bad("Ghi chú tối đa 500 ký tự."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let rows = blank_rows(c, &input.statement).await?;
            let start = crate::load::settings(c).await?.books_start_date;
            if input.from >= start {
                return Err(bad(format!(
                    "Kỳ này bắt đầu từ ngày mở sổ {} trở đi: số so sánh lấy từ sổ cái, không nhập tay.",
                    d2s(start)
                )));
            }
            let mut figures: BTreeMap<&str, i64> = BTreeMap::new();
            for f in &input.figures {
                let code = f.code.trim();
                match rows.iter().find(|r| r.code == code) {
                    Some(r) if r.entry => {}
                    Some(_) => {
                        return Err(bad(format!("Chỉ tiêu {code} do VAB cộng, không nhập.")));
                    }
                    None => {
                        return Err(bad(format!(
                            "Không có chỉ tiêu hoặc tài khoản {code} để nhập."
                        )));
                    }
                }
                if figures.insert(code, f.amount).is_some() {
                    return Err(bad(format!("Chỉ tiêu {code} được nhập hai lần.")));
                }
            }
            sqlx::query("DELETE FROM comparative_set WHERE statement = ?1 AND from_date = ?2 AND to_date = ?3")
                .bind(&input.statement)
                .bind(d2s(input.from))
                .bind(d2s(input.to))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if !figures.is_empty() {
                sqlx::query(
                    "INSERT INTO comparative_set (statement, from_date, to_date, note, updated_by, updated_at) VALUES (?1,?2,?3,?4,?5,?6)",
                )
                .bind(&input.statement)
                .bind(d2s(input.from))
                .bind(d2s(input.to))
                .bind(input.note.trim())
                .bind(&actor.username)
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            for (code, amount) in &figures {
                sqlx::query(
                    "INSERT INTO comparative_figure (statement, from_date, to_date, code, amount) VALUES (?1,?2,?3,?4,?5)",
                )
                .bind(&input.statement)
                .bind(d2s(input.from))
                .bind(d2s(input.to))
                .bind(*code)
                .bind(amount)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                if figures.is_empty() {
                    "comparative_deleted"
                } else {
                    "comparative_saved"
                },
                &input.statement,
                &format!(
                    "{}..{}: {} số",
                    d2s(input.from),
                    d2s(input.to),
                    figures.len()
                ),
            )
            .await?;
            form(c, &input.statement, input.from, input.to).await
        })
    }

    pub(crate) async fn list_retro_adjustments(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<RetroView>, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let mut out = Vec::new();
        for s in stored(c, None).await? {
            out.push(view_of(c, s).await?);
        }
        Ok(out)
    }

    pub(crate) async fn create_retro_adjustment(
        &self,
        actor: &Actor,
        input: &RetroInput,
    ) -> Result<RetroView, AppError> {
        let code = clean_code(&input.code, "điều chỉnh hồi tố")?;
        let description = input.description.trim().to_owned();
        if description.is_empty() || description.chars().count() > 500 {
            return Err(bad(
                "Bản chất sai sót là bắt buộc (dùng cho thuyết minh), tối đa 500 ký tự.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            check_dates(c, input).await?;
            let dup: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM retro_adjustment WHERE code = ?1")
                    .bind(&code)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if dup > 0 {
                return Err(AppError::conflict(
                    "retro_code_taken",
                    format!("Mã điều chỉnh {code} đã được dùng."),
                ));
            }
            let lines = original_lines(c, &input.lines).await?;
            let posted: Vec<VoucherLineInput> = lines.iter().filter_map(posted_line).collect();
            let voucher = if posted.is_empty() {
                None
            } else {
                let v = pks(
                    input.posting_date,
                    format!("Điều chỉnh hồi tố {code}: {description}"),
                    posted,
                );
                let saved = save_in_tx(c, actor, None, &v, None).await?;
                act_in_tx(
                    c,
                    actor,
                    saved.voucher.id,
                    WorkflowAction::SelfPost,
                    "",
                    None,
                )
                .await?;
                Some(saved.voucher.id)
            };
            let id = sqlx::query(
                "INSERT INTO retro_adjustment (code, voucher_id, posting_date, error_date, description, lines, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )
            .bind(&code)
            .bind(voucher.map(|v| v.blob()))
            .bind(d2s(input.posting_date))
            .bind(d2s(input.error_date))
            .bind(&description)
            .bind(serde_json::to_string(&lines).map_err(AppError::internal)?)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(c, &actor.username, "retro_adjusted", &code, &description).await?;
            let s = retro_by_id(c, id).await?;
            view_of(c, s).await
        })
    }

    pub(crate) async fn cancel_retro_adjustment(
        &self,
        actor: &Actor,
        id: i64,
        input: &ReasonInput,
    ) -> Result<(), AppError> {
        let reason = input.reason.trim();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do bỏ điều chỉnh.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let s = retro_by_id(c, id).await?;
            sqlx::query("DELETE FROM retro_adjustment WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if let Some(v) = s.voucher {
                act_in_tx(c, actor, v, WorkflowAction::Cancel, reason, None).await?;
            }
            audit::append(c, &actor.username, "retro_cancelled", &s.code, reason).await?;
            Ok::<(), AppError>(())
        })
    }
}

vab_app::comparative_ops!(impl_port);

impl Db {
    pub fn comparative(&self) -> vab_app::service::ComparativeService<'_, Db> {
        vab_app::service::ComparativeService::new(self)
    }
}
