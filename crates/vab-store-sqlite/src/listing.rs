use crate::codec::*;
use crate::ledger_read::payroll::{MEMO, PayVoucher, hidden_vouchers};
use crate::{Db, audit, db, in_tx};
use serde_json::{Map, Value};
use sqlx::Row;
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::listing::{
    GridGroup, GridPage, GridQuery, GridRec, ViewDefaultInput, ViewTemplateInput,
    ViewTemplateVersion, ViewTemplateView, run,
};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::{VoucherType, dates::parse_date};

const HEAD_SQL: &str = "SELECT v.id, v.voucher_type, v.voucher_no, v.voucher_date, v.posting_date, v.memo, v.status, \
     v.currency, v.exchange_rate, v.source, v.created_at, v.posted_at, (v.reversed_by IS NOT NULL) AS reversed, \
     (v.status = 'draft' AND v.posting_revision > 0) AS unposted, \
     (SELECT COALESCE(SUM(amount),0) FROM voucher_line l WHERE l.voucher_id = v.id) AS total, \
     o.code AS object_code, o.name AS object_name, o.tax_code AS object_tax_code, \
     cu.display_name AS created_by, au.display_name AS approved_by, pu.display_name AS posted_by, \
     b.code AS branch, ci.code AS cash_item \
     FROM voucher v LEFT JOIN accounting_object o ON o.id = v.object_id \
     LEFT JOIN app_user cu ON cu.id = v.created_by LEFT JOIN app_user au ON au.id = v.approved_by \
     LEFT JOIN app_user pu ON pu.id = v.posted_by LEFT JOIN branch b ON b.id = v.branch_id \
     LEFT JOIN voucher_cash_item vci ON vci.voucher_id = v.id LEFT JOIN cash_item ci ON ci.id = vci.item_id \
     WHERE v.status <> 'cancelled' AND instr(?1, ',' || v.voucher_type || ',') > 0 AND (?2 IS NULL OR v.posting_date >= ?2) \
     AND (?3 IS NULL OR v.posting_date <= ?3)";

const LINE_SQL: &str = "SELECT l.voucher_id, l.line_no, l.amount, l.memo AS line_memo, l.fc_currency, l.fc_original, \
     l.fc_rate, da.code AS debit_account, ca.code AS credit_account, dob.code AS debit_object, cob.code AS credit_object, \
     d1.code AS department, d2.code AS expense_item, d3.code AS project, d4.code AS contract, d5.code AS cost_object, \
     d6.code AS statistic, il.form_no AS invoice_form, il.series AS invoice_series, il.number AS invoice_no, \
     il.invoice_date, il.vat_code, CASE WHEN il.role = 'vat' THEN l.amount ELSE 0 END AS vat_amount \
     FROM voucher_line l JOIN voucher v ON v.id = l.voucher_id \
     JOIN account da ON da.id = l.debit_account JOIN account ca ON ca.id = l.credit_account \
     LEFT JOIN accounting_object dob ON dob.id = l.debit_object LEFT JOIN accounting_object cob ON cob.id = l.credit_object \
     LEFT JOIN dimension_value d1 ON d1.id = l.dim_department LEFT JOIN dimension_value d2 ON d2.id = l.dim_expense_item \
     LEFT JOIN dimension_value d3 ON d3.id = l.dim_project LEFT JOIN dimension_value d4 ON d4.id = l.dim_contract \
     LEFT JOIN dimension_value d5 ON d5.id = l.dim_cost_object LEFT JOIN dimension_value d6 ON d6.id = l.dim_statistic \
     LEFT JOIN invoice_line il ON il.voucher_id = l.voucher_id AND il.line_no = l.line_no \
     WHERE v.status <> 'cancelled' AND instr(?1, ',' || v.voucher_type || ',') > 0 AND (?2 IS NULL OR v.posting_date >= ?2) \
     AND (?3 IS NULL OR v.posting_date <= ?3)";

const LINE_ORDER: &str = " ORDER BY l.voucher_id, l.line_no";

const SUM_SQL: &str = "SELECT CASE WHEN v.status = 'draft' AND v.posting_revision > 0 THEN 'unposted' ELSE v.status END AS st, \
     v.voucher_type AS vtype, (v.reversed_by IS NOT NULL) AS reversed, COUNT(*) AS n, \
     SUM((SELECT COUNT(*) FROM voucher_line l WHERE l.voucher_id = v.id)) AS lines, \
     SUM((SELECT COALESCE(SUM(l.amount), 0) FROM voucher_line l WHERE l.voucher_id = v.id)) AS total, \
     MIN(v.voucher_no NOT GLOB '*[^ -~]*') AS plain \
     FROM voucher v WHERE v.status <> 'cancelled' AND v.voucher_type IN (SELECT value FROM json_each(?1)) \
     AND (?2 IS NULL OR v.posting_date >= ?2) AND (?3 IS NULL OR v.posting_date <= ?3) GROUP BY 1, 2, 3";

const PAGE_SQL: &str = " AND v.id IN (SELECT v.id FROM voucher v WHERE v.status <> 'cancelled' \
     AND v.voucher_type IN (SELECT value FROM json_each(?7)) \
     AND (?2 IS NULL OR v.posting_date >= ?2) AND (?3 IS NULL OR v.posting_date <= ?3) \
     AND (?4 IS NULL OR (?4 = 'waiting' AND v.status <> 'posted') \
          OR ?4 = CASE WHEN v.status = 'draft' AND v.posting_revision > 0 THEN 'unposted' ELSE v.status END) ORDER BY ";

fn page_order(sort: &[(String, bool)]) -> Vec<&'static str> {
    let default = [("posting_date".to_owned(), false)];
    let sort = if sort.is_empty() { &default } else { sort };
    let mut out = Vec::new();
    for (k, asc) in sort {
        out.push(match (k.as_str(), *asc) {
            ("posting_date", true) => "v.posting_date, ",
            ("posting_date", false) => "v.posting_date DESC, ",
            ("voucher_date", true) => "v.voucher_date, ",
            ("voucher_date", false) => "v.voucher_date DESC, ",
            ("voucher_no", true) => "lower(v.voucher_no), v.voucher_no, ",
            ("voucher_no", false) => "lower(v.voucher_no) DESC, v.voucher_no DESC, ",
            ("voucher_type", true) => "lower(v.voucher_type), v.voucher_type, ",
            ("voucher_type", false) => "lower(v.voucher_type) DESC, v.voucher_type DESC, ",
            ("status", true) => "v.status, ",
            ("status", false) => "v.status DESC, ",
            ("total", true) => {
                "(SELECT COALESCE(SUM(l.amount), 0) FROM voucher_line l WHERE l.voucher_id = v.id), "
            }
            ("total", false) => {
                "(SELECT COALESCE(SUM(l.amount), 0) FROM voucher_line l WHERE l.voucher_id = v.id) DESC, "
            }
            ("created_at", true) => "v.created_at, ",
            _ => "v.created_at DESC, ",
        });
    }
    out.push("v.posting_date DESC, v.voucher_no DESC, v.id LIMIT ?5 OFFSET ?6)");
    out
}

fn text(r: &SqliteRow, k: &str) -> Value {
    match r.try_get::<Option<String>, _>(k) {
        Ok(Some(s)) => Value::from(s),
        _ => Value::Null,
    }
}

fn num(r: &SqliteRow, k: &str) -> Value {
    match r.try_get::<Option<i64>, _>(k) {
        Ok(Some(n)) => Value::from(n),
        _ => Value::Null,
    }
}

async fn allowed(
    c: &mut SqliteConnection,
    actor: &Actor,
    want: &[String],
) -> Result<String, AppError> {
    let all: Vec<String> = sqlx::query_scalar("SELECT DISTINCT voucher_type FROM voucher")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let keep: Vec<String> = all
        .into_iter()
        .filter(|t| want.is_empty() || want.iter().any(|w| w == t))
        .filter(|t| {
            VoucherType::new(t)
                .is_ok_and(|vt| actor.has(Function::for_voucher_type(&vt), Action::USE))
        })
        .collect();
    Ok(if keep.is_empty() {
        String::new()
    } else {
        format!(",{},", keep.join(","))
    })
}

fn date_param(s: &Option<String>) -> Result<Option<String>, AppError> {
    s.as_deref()
        .map(|d| parse_date(d).map(d2s).map_err(AppError::from))
        .transpose()
}

fn records(heads: &[SqliteRow], lines: &[SqliteRow]) -> Result<Vec<(Vec<u8>, GridRec)>, AppError> {
    let mut recs: Vec<(Vec<u8>, GridRec)> = Vec::with_capacity(heads.len());
    let mut index: HashMap<Vec<u8>, usize> = HashMap::new();
    for h in heads {
        let id: Vec<u8> = col(h, "id")?;
        let mut m = Map::new();
        m.insert(
            "id".into(),
            Value::from(get_voucher_id(h, "id")?.to_string()),
        );
        for k in [
            "voucher_type",
            "voucher_no",
            "voucher_date",
            "posting_date",
            "memo",
            "status",
            "currency",
            "exchange_rate",
            "source",
            "created_at",
            "posted_at",
            "object_code",
            "object_name",
            "object_tax_code",
            "created_by",
            "approved_by",
            "posted_by",
            "branch",
            "cash_item",
        ] {
            m.insert(k.into(), text(h, k));
        }
        m.insert("total".into(), num(h, "total"));
        m.insert(
            "reversed".into(),
            Value::from(col::<i64>(h, "reversed")? != 0),
        );
        m.insert(
            "unposted".into(),
            Value::from(col::<i64>(h, "unposted")? != 0),
        );
        index.insert(id.clone(), recs.len());
        recs.push((
            id,
            GridRec {
                head: m,
                lines: Vec::new(),
            },
        ));
    }
    for l in lines {
        let vid: Vec<u8> = col(l, "voucher_id")?;
        let Some(&i) = index.get(&vid) else { continue };
        recs[i].1.lines.push(line_map(l));
    }
    Ok(recs)
}

async fn hide_pay(
    c: &mut SqliteConnection,
    actor: &Actor,
    recs: &mut [(Vec<u8>, GridRec)],
) -> Result<(), AppError> {
    let hidden = hidden_vouchers(c, actor, None).await?;
    if hidden.is_empty() {
        return Ok(());
    }
    for (id, r) in recs {
        let Some(why) = hidden.get(id) else { continue };
        if *why == PayVoucher::Manual {
            r.head.insert("memo".into(), Value::from(MEMO));
            for k in ["object_code", "object_name", "object_tax_code"] {
                r.head.insert(k.into(), Value::Null);
            }
        }
        let mut kept: Vec<Map<String, Value>> = Vec::new();
        for mut l in std::mem::take(&mut r.lines) {
            for k in ["debit_object", "credit_object"] {
                l.insert(k.into(), Value::Null);
            }
            l.insert("line_memo".into(), Value::from(MEMO));
            let sum = ["amount", "fc_original", "vat_amount"];
            let same = |a: &Map<String, Value>| {
                a.iter().all(|(k, v)| {
                    k == "line_no" || sum.contains(&k.as_str()) || l.get(k) == Some(v)
                })
            };
            match kept.iter_mut().find(|a| same(a)) {
                None => kept.push(l),
                Some(a) => {
                    for k in sum {
                        let of = |m: &Map<String, Value>| m.get(k).and_then(Value::as_i64);
                        if let (Some(x), Some(y)) = (of(a), of(&l)) {
                            a.insert(k.into(), Value::from(x + y));
                        }
                    }
                }
            }
        }
        r.lines = kept;
    }
    Ok(())
}

async fn paged(
    c: &mut SqliteConnection,
    actor: &Actor,
    q: &GridQuery,
    types: &str,
    from: &Option<String>,
    to: &Option<String>,
) -> Result<Option<GridPage>, AppError> {
    if !vab_app::listing::pageable(q) {
        return Ok(None);
    }
    let list: Vec<&str> = types.split(',').filter(|t| !t.is_empty()).collect();
    let list = serde_json::to_string(&list).map_err(AppError::internal)?;
    let sums = sqlx::query(SUM_SQL)
        .bind(&list)
        .bind(from)
        .bind(to)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut groups = Vec::with_capacity(sums.len());
    for g in &sums {
        if col::<i64>(g, "plain")? == 0 {
            return Ok(None);
        }
        groups.push(GridGroup {
            status: col(g, "st")?,
            voucher_type: col(g, "vtype")?,
            reversed: col::<i64>(g, "reversed")? != 0,
            vouchers: col(g, "n")?,
            lines: col(g, "lines")?,
            total: col(g, "total")?,
        });
    }
    let order = page_order(&q.sort);
    let limit = i64::try_from(q.limit.clamp(1, 5000)).map_err(AppError::internal)?;
    let offset = i64::try_from(q.offset).unwrap_or(i64::MAX);
    let mut read = Vec::with_capacity(2);
    for (select, tail) in [(HEAD_SQL, ""), (LINE_SQL, LINE_ORDER)] {
        let mut parts = vec![select, PAGE_SQL];
        parts.extend(order.iter().copied());
        parts.push(tail);
        read.push(
            sqlx::query(crate::sqlsafe::sql(&parts))
                .bind(types)
                .bind(from)
                .bind(to)
                .bind(vab_app::listing::tab(q))
                .bind(limit)
                .bind(offset)
                .bind(&list)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?,
        );
    }
    let mut recs = records(&read[0], &read[1])?;
    hide_pay(c, actor, &mut recs).await?;
    let recs: Vec<GridRec> = recs.into_iter().map(|x| x.1).collect();
    Ok(Some(vab_app::listing::page(&recs, &groups, q)))
}

impl Db {
    pub(crate) async fn voucher_grid(
        &self,
        actor: &Actor,
        q: &GridQuery,
    ) -> Result<GridPage, AppError> {
        vab_app::listing::validate(q)?;
        let mut r = self.read().await?;
        let types = allowed(&mut r, actor, &q.types).await?;
        let (from, to) = (date_param(&q.from)?, date_param(&q.to)?);
        if types.is_empty() {
            return run(Vec::new(), q);
        }
        if let Some(p) = paged(&mut r, actor, q, &types, &from, &to).await? {
            return Ok(p);
        }
        let heads = sqlx::query(HEAD_SQL)
            .bind(&types)
            .bind(&from)
            .bind(&to)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let lines = sqlx::query(crate::sqlsafe::sql(&[LINE_SQL, LINE_ORDER]))
            .bind(&types)
            .bind(&from)
            .bind(&to)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut recs = records(&heads, &lines)?;
        hide_pay(&mut r, actor, &mut recs).await?;
        let mut recs: Vec<GridRec> = recs.into_iter().map(|x| x.1).collect();
        if let Some(p) = q.purpose.as_deref() {
            recs.retain(|r| vab_app::listing::purpose_match(r, p));
        }
        run(recs, q)
    }
}

impl Db {
    pub(crate) async fn trade_grid(
        &self,
        actor: &Actor,
        kind: &str,
        q: &GridQuery,
    ) -> Result<GridPage, AppError> {
        vab_app::listing::validate(q)?;
        if kind != "purchase" && kind != "sale" {
            return Err(AppError::bad_request(
                "invalid_input",
                "Loại chứng từ mua bán là purchase hoặc sale.",
            ));
        }
        let from = date_param(&q.from)?.unwrap_or_else(|| "1900-01-01".to_owned());
        let to = date_param(&q.to)?.unwrap_or_else(|| "9999-12-31".to_owned());
        let mut docs = Vec::new();
        loop {
            let page = self
                .list_trades_page(
                    actor,
                    Some(kind),
                    s2d(&from)?,
                    s2d(&to)?,
                    1000,
                    docs.len() as i64,
                    None,
                    None,
                )
                .await?;
            let n = page.len();
            docs.extend(page);
            if n < 1000 {
                break;
            }
        }
        let mut r = self.read().await?;
        let names: HashMap<String, String> =
            sqlx::query_as::<_, (String, String)>("SELECT code, name FROM accounting_object")
                .fetch_all(&mut *r)
                .await
                .map_err(db)?
                .into_iter()
                .collect();
        let mut recs: Vec<GridRec> = Vec::with_capacity(docs.len());
        let mut index: HashMap<String, usize> = HashMap::new();
        for d in docs {
            let mut m = Map::new();
            m.insert("id".into(), Value::from(d.voucher_id.clone()));
            m.insert("voucher_no".into(), Value::from(d.voucher_no.clone()));
            m.insert("voucher_type".into(), Value::from("PKT"));
            m.insert("posting_date".into(), Value::from(d.date.clone()));
            m.insert("voucher_date".into(), Value::from(d.date.clone()));
            m.insert("status".into(), Value::from(d.status.clone()));
            m.insert("unposted".into(), Value::from(d.status == "draft"));
            m.insert("object_code".into(), Value::from(d.partner.clone()));
            m.insert(
                "object_name".into(),
                Value::from(names.get(&d.partner).cloned().unwrap_or_default()),
            );
            m.insert("trade_invoice".into(), Value::from(d.invoice_no.clone()));
            m.insert("invoice_late".into(), Value::from(d.invoice_late));
            m.insert("goods_amount".into(), Value::from(d.net_amount));
            m.insert("tax_amount".into(), Value::from(d.vat_amount));
            m.insert("total".into(), Value::from(d.gross_amount));
            m.insert("settlement".into(), Value::from(d.settlement.clone()));
            m.insert(
                "payment_method".into(),
                Value::from(d.payment_method.clone()),
            );
            m.insert("doc_type".into(), Value::from(d.doc_type.clone()));
            m.insert("buyer".into(), Value::from(d.buyer.clone()));
            m.insert("buyer_name".into(), Value::from(d.buyer_name.clone()));
            m.insert("currency".into(), Value::from(d.currency.clone()));
            m.insert("unseen_cells".into(), Value::from(d.unseen_cells));
            index.insert(d.voucher_id.clone(), recs.len());
            recs.push(GridRec {
                head: m,
                lines: Vec::new(),
            });
        }
        let lines = sqlx::query(crate::sqlsafe::sql(&[LINE_SQL, LINE_ORDER]))
            .bind(",PKT,")
            .bind(Some(from))
            .bind(Some(to))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        for l in &lines {
            let vid = get_voucher_id(l, "voucher_id")?.to_string();
            let Some(&i) = index.get(&vid) else { continue };
            recs[i].lines.push(line_map(l));
        }
        run(recs, q)
    }
}

fn line_map(l: &SqliteRow) -> Map<String, Value> {
    let mut m = Map::new();
    for k in ["line_no", "amount", "fc_original", "vat_amount"] {
        m.insert(k.into(), num(l, k));
    }
    for k in [
        "line_memo",
        "fc_currency",
        "fc_rate",
        "debit_account",
        "credit_account",
        "debit_object",
        "credit_object",
        "department",
        "expense_item",
        "project",
        "contract",
        "cost_object",
        "statistic",
        "invoice_form",
        "invoice_series",
        "invoice_no",
        "invoice_date",
        "vat_code",
    ] {
        m.insert(k.into(), text(l, k));
    }
    m
}

const MAX_CONTENT: usize = 20_000;
const KEEP_VERSIONS: i64 = 10;

fn check_input(i: &ViewTemplateInput) -> Result<(), AppError> {
    let bad = |m: &str| Err(AppError::bad_request("invalid_input", m.to_owned()));
    if i.screen.trim().is_empty() || i.screen.len() > 60 {
        return bad("Màn hình của mẫu không hợp lệ.");
    }
    if i.name.trim().is_empty() || i.name.chars().count() > 100 {
        return bad("Tên mẫu từ 1 đến 100 ký tự.");
    }
    if i.scope != "shared" && i.scope != "personal" {
        return bad("Phạm vi mẫu là dùng chung (shared) hoặc cá nhân (personal).");
    }
    if i.book_form && i.scope != "shared" {
        return bad("Chỉ mẫu dùng chung mới đánh dấu được là mẫu sổ của đơn vị.");
    }
    if i.content.len() > MAX_CONTENT
        || serde_json::from_str::<Value>(&i.content)
            .map(|v| !v.is_object())
            .unwrap_or(true)
    {
        return bad("Nội dung mẫu phải là một đối tượng JSON, tối đa 20.000 ký tự.");
    }
    Ok(())
}

fn view_of(r: &SqliteRow, me: &[u8]) -> Result<ViewTemplateView, AppError> {
    let owner: Option<Vec<u8>> = col(r, "owner_id")?;
    Ok(ViewTemplateView {
        id: col(r, "id")?,
        screen: col(r, "screen")?,
        name: col(r, "name")?,
        scope: col(r, "scope")?,
        mine: owner.as_deref() == Some(me),
        owner_name: col(r, "owner_name")?,
        content: col(r, "content")?,
        version: col(r, "version")?,
        book_form: col::<i64>(r, "book_form")? != 0,
        updated_by: col(r, "updated_by")?,
        updated_at: col(r, "updated_at")?,
    })
}

async fn load(c: &mut SqliteConnection, id: i64) -> Result<SqliteRow, AppError> {
    sqlx::query("SELECT * FROM view_template WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("mẫu hiển thị"))
}

fn own_or_shared(r: &SqliteRow, actor: &Actor) -> Result<(), AppError> {
    let scope: String = col(r, "scope")?;
    let owner: Option<Vec<u8>> = col(r, "owner_id")?;
    if scope == "personal" && owner.as_deref() != Some(actor.user_id.blob().as_slice()) {
        return Err(AppError::not_found("mẫu hiển thị"));
    }
    Ok(())
}

async fn snapshot(c: &mut SqliteConnection, id: i64, who: &str) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO view_template_history (template_id, version, name, content, book_form, changed_by, changed_at) \
         SELECT id, version, name, content, book_form, ?2, ?3 FROM view_template WHERE id = ?1",
    )
    .bind(id)
    .bind(who)
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    sqlx::query(
        "DELETE FROM view_template_history WHERE template_id = ?1 AND version <= \
         (SELECT MAX(version) FROM view_template_history WHERE template_id = ?1) - ?2",
    )
    .bind(id)
    .bind(KEEP_VERSIONS)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

fn conflict_name() -> AppError {
    AppError::conflict(
        "template_name_taken",
        "Đã có mẫu cùng tên ở phạm vi này. Đặt tên khác.",
    )
}

impl Db {
    pub(crate) async fn list_view_templates(
        &self,
        actor: &Actor,
        screen: &str,
    ) -> Result<Vec<ViewTemplateView>, AppError> {
        let me = actor.user_id.blob();
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT * FROM view_template WHERE screen = ?1 AND deleted = 0 AND (scope = 'shared' OR owner_id = ?2) \
             ORDER BY scope DESC, name",
        )
        .bind(screen)
        .bind(&me)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter().map(|x| view_of(x, &me)).collect()
    }

    pub(crate) async fn view_default(
        &self,
        actor: &Actor,
        screen: &str,
    ) -> Result<ViewDefaultInput, AppError> {
        let mut r = self.read().await?;
        let key: Option<String> = sqlx::query_scalar(
            "SELECT template_key FROM view_template_default WHERE user_id = ?1 AND screen = ?2",
        )
        .bind(actor.user_id.blob())
        .bind(screen)
        .fetch_optional(&mut *r)
        .await
        .map_err(db)?;
        Ok(ViewDefaultInput {
            screen: screen.to_owned(),
            key: key.unwrap_or_default(),
        })
    }

    pub(crate) async fn set_view_default(
        &self,
        actor: &Actor,
        input: &ViewDefaultInput,
    ) -> Result<ViewDefaultInput, AppError> {
        if input.screen.trim().is_empty() || input.screen.len() > 60 || input.key.len() > 80 {
            return Err(AppError::bad_request(
                "invalid_input",
                "Màn hình hoặc mẫu không hợp lệ.",
            ));
        }
        let me = actor.user_id.blob();
        in_tx!(self, |tx| {
            let c = tx.c();
            if input.key.is_empty() {
                sqlx::query("DELETE FROM view_template_default WHERE user_id = ?1 AND screen = ?2")
                    .bind(&me)
                    .bind(&input.screen)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            } else {
                sqlx::query(
                    "INSERT INTO view_template_default (user_id, screen, template_key) VALUES (?1, ?2, ?3) \
                     ON CONFLICT (user_id, screen) DO UPDATE SET template_key = excluded.template_key",
                )
                .bind(&me)
                .bind(&input.screen)
                .bind(&input.key)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            Ok(input.clone())
        })
    }

    pub(crate) async fn create_view_template(
        &self,
        actor: &Actor,
        input: &ViewTemplateInput,
    ) -> Result<ViewTemplateView, AppError> {
        check_input(input)?;
        let me = actor.user_id.blob();
        in_tx!(self, |tx| {
            let c = tx.c();
            let owner: Option<Vec<u8>> = (input.scope == "personal").then(|| me.clone());
            let res = sqlx::query(
                "INSERT INTO view_template (screen, name, scope, owner_id, owner_name, content, version, book_form, updated_by, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8, ?9)",
            )
            .bind(input.screen.trim())
            .bind(input.name.trim())
            .bind(&input.scope)
            .bind(owner)
            .bind(&actor.username)
            .bind(&input.content)
            .bind(i64::from(input.book_form))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await;
            let id = match res {
                Ok(x) => x.last_insert_rowid(),
                Err(e) if e.to_string().contains("UNIQUE") => return Err(conflict_name()),
                Err(e) => return Err(db(e)),
            };
            if input.scope == "shared" {
                audit::append(
                    c,
                    &actor.username,
                    "view_template_created",
                    &id.to_string(),
                    input.name.trim(),
                )
                .await?;
            }
            view_of(&load(c, id).await?, &me)
        })
    }

    pub(crate) async fn update_view_template(
        &self,
        actor: &Actor,
        id: i64,
        input: &ViewTemplateInput,
    ) -> Result<ViewTemplateView, AppError> {
        check_input(input)?;
        let me = actor.user_id.blob();
        in_tx!(self, |tx| {
            let c = tx.c();
            let row = load(c, id).await?;
            own_or_shared(&row, actor)?;
            let (scope, version): (String, i64) = (col(&row, "scope")?, col(&row, "version")?);
            if scope != input.scope {
                return Err(AppError::bad_request(
                    "invalid_input",
                    "Không đổi phạm vi của mẫu; lưu thành mẫu mới.",
                ));
            }
            if input.version.is_some_and(|v| v != version) {
                return Err(AppError::conflict(
                    "template_changed",
                    "Mẫu vừa được người khác sửa. Lưu thành mẫu mới để giữ thay đổi của bạn.",
                ));
            }
            snapshot(c, id, &actor.username).await?;
            let res = sqlx::query(
                "UPDATE view_template SET name = ?2, content = ?3, book_form = ?4, version = version + 1, \
                 updated_by = ?5, updated_at = ?6 WHERE id = ?1",
            )
            .bind(id)
            .bind(input.name.trim())
            .bind(&input.content)
            .bind(i64::from(input.book_form))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await;
            match res {
                Ok(_) => {}
                Err(e) if e.to_string().contains("UNIQUE") => return Err(conflict_name()),
                Err(e) => return Err(db(e)),
            }
            if scope == "shared" {
                audit::append(
                    c,
                    &actor.username,
                    "view_template_updated",
                    &id.to_string(),
                    input.name.trim(),
                )
                .await?;
            }
            view_of(&load(c, id).await?, &me)
        })
    }

    pub(crate) async fn delete_view_template(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<ViewTemplateView, AppError> {
        let me = actor.user_id.blob();
        in_tx!(self, |tx| {
            let c = tx.c();
            let row = load(c, id).await?;
            own_or_shared(&row, actor)?;
            let v = view_of(&row, &me)?;
            snapshot(c, id, &actor.username).await?;
            sqlx::query("UPDATE view_template SET deleted = 1, updated_by = ?2, updated_at = ?3 WHERE id = ?1")
                .bind(id)
                .bind(&actor.username)
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if v.scope == "shared" {
                audit::append(
                    c,
                    &actor.username,
                    "view_template_deleted",
                    &id.to_string(),
                    &v.name,
                )
                .await?;
            }
            Ok(v)
        })
    }

    pub(crate) async fn view_template_history(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<Vec<ViewTemplateVersion>, AppError> {
        let mut r = self.read().await?;
        let row = load(&mut r, id).await?;
        own_or_shared(&row, actor)?;
        let rows: Vec<(i64, String, String, i64, String, String)> = sqlx::query_as(
            "SELECT version, name, content, book_form, changed_by, changed_at FROM view_template_history \
             WHERE template_id = ?1 ORDER BY version DESC LIMIT 10",
        )
        .bind(id)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(
                |(version, name, content, book_form, changed_by, changed_at)| ViewTemplateVersion {
                    version,
                    name,
                    content,
                    book_form: book_form != 0,
                    changed_by,
                    changed_at,
                },
            )
            .collect())
    }

    pub(crate) async fn restore_view_template(
        &self,
        actor: &Actor,
        id: i64,
        version: i64,
    ) -> Result<ViewTemplateView, AppError> {
        let old: Option<(String, String, i64)> = {
            let mut r = self.read().await?;
            sqlx::query_as("SELECT name, content, book_form FROM view_template_history WHERE template_id = ?1 AND version = ?2")
                .bind(id)
                .bind(version)
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?
        };
        let (name, content, book_form) =
            old.ok_or_else(|| AppError::not_found("bản cũ của mẫu"))?;
        let row_scope: String = {
            let mut r = self.read().await?;
            col(&load(&mut r, id).await?, "scope")?
        };
        let input = ViewTemplateInput {
            screen: String::from("x"),
            name,
            scope: row_scope,
            content,
            book_form: book_form != 0,
            version: None,
        };
        self.update_view_template(actor, id, &input).await
    }

    pub(crate) async fn create_view_template_extra(
        &self,
        _actor: &Actor,
        input: &ViewTemplateInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(extra_for(&input.scope, input.book_form))
    }

    pub(crate) async fn update_view_template_extra(
        &self,
        _actor: &Actor,
        id: i64,
        input: &ViewTemplateInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let was: i64 = col(&load(&mut r, id).await?, "book_form")?;
        Ok(extra_for(&input.scope, input.book_form || was != 0))
    }

    pub(crate) async fn delete_view_template_extra(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let row = load(&mut r, id).await?;
        Ok(extra_for(
            &col::<String>(&row, "scope")?,
            col::<i64>(&row, "book_form")? != 0,
        ))
    }

    pub(crate) async fn restore_view_template_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _version: i64,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let row = load(&mut r, id).await?;
        Ok(extra_for(
            &col::<String>(&row, "scope")?,
            col::<i64>(&row, "book_form")? != 0,
        ))
    }
}

fn extra_for(scope: &str, book_form: bool) -> Vec<(Function, Action)> {
    let mut v = Vec::new();
    if scope == "shared" {
        v.push((Function::ViewTemplates, Action::EDIT));
        if book_form {
            v.push((Function::ViewTemplates, Action::APPROVE));
        }
    }
    v
}

vab_app::listing_ops!(impl_port);

impl Db {
    pub fn listing(&self) -> vab_app::service::ListingService<'_, Db> {
        vab_app::service::ListingService::new(self)
    }
}
