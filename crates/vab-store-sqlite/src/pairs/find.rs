use super::rules::{active, pair_rule_for, rule_for};
use super::*;
use crate::sqlsafe::sql;

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    Voucher(&'a [u8]),
    Period(&'a str, &'a str),
}

fn tail(s: Scope<'_>) -> &'static str {
    match s {
        Scope::Voucher(_) => " AND v.id = ?1 AND ?2 = ''",
        Scope::Period(..) => " AND v.posting_date BETWEEN ?1 AND ?2 AND v.reversed_by IS NULL",
    }
}

type Row = (Vec<u8>, String, String, String, String, String, i64, String);

async fn read(
    c: &mut SqliteConnection,
    base: &'static str,
    s: Scope<'_>,
) -> Result<Vec<Row>, AppError> {
    let q = sqlx::query_as::<_, Row>(sql(&[
        base,
        " AND v.status = 'posted' AND v.voucher_type NOT IN ('KC','DG')",
        tail(s),
        " ORDER BY v.posting_date, v.voucher_no",
    ]));
    match s {
        Scope::Voucher(id) => q.bind(id).bind(""),
        Scope::Period(a, b) => q.bind(a).bind(b),
    }
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

async fn group_of(
    c: &mut SqliteConnection,
    seen: &mut Groups,
    id: &[u8],
) -> Result<String, AppError> {
    if let Some(g) = seen.get(id) {
        return Ok(g.clone());
    }
    let owner = crate::cancel::voucher_owner(c, VoucherId::from_uuid(uuid_of(id)?)).await?;
    let g = match owner.as_ref().map(|o| o.module.as_str()) {
        None => "voucher",
        Some("trade") => {
            let k: String = sqlx::query_scalar("SELECT kind FROM trade_doc WHERE voucher_id = ?1")
                .bind(id)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if k == "sale" { "sale" } else { "purchase" }
        }
        Some("trade_adjust") => "adjust",
        Some("invoice_receipt" | "transit" | "purchase_cost") => "purchase",
        Some("stock" | "stock_costing" | "stock_count" | "stock_provision" | "assembly") => "stock",
        Some(
            "asset_run" | "asset_increase" | "asset_disposal" | "asset_upgrade" | "asset_revalue",
        ) => "asset",
        Some("payroll_run" | "payroll_payment") => "payroll",
        Some("jobcost" | "prodcost" | "overhead" | "stagecost") => "cost",
        Some(_) => "other",
    }
    .to_owned();
    seen.insert(id.to_vec(), g.clone());
    Ok(g)
}

fn finding(rule: &PairRule, group: &str, item: &str, r: &Row) -> PairFinding {
    PairFinding {
        rule_id: rule.id,
        kind: rule.kind.clone(),
        mode: rule.mode.clone(),
        message: rule.message.clone(),
        voucher_id: uuid_of(&r.0).map(|u| u.to_string()).unwrap_or_default(),
        voucher_no: r.1.clone(),
        date: r.2.clone(),
        doc_type: group.to_owned(),
        item: item.to_owned(),
        debit: r.3.clone(),
        credit: r.4.clone(),
        amount: r.6,
        memo: r.7.clone(),
        line: 0,
        field: String::new(),
    }
}

const PAIR_SQL: &str = "SELECT v.id, v.voucher_no, v.posting_date, d.code, k.code, '', l.amount, l.memo FROM voucher v \
    JOIN voucher_line l ON l.voucher_id = v.id JOIN account d ON d.id = l.debit_account JOIN account k ON k.id = l.credit_account WHERE 1 = 1";
const NATURE_SQL: &str = "SELECT v.id, v.voucher_no, v.posting_date, COALESCE(m.inventory_account, i.inventory_account), '', \
    i.code || char(9) || COALESCE(json_extract(x.data, '$.nature'), ''), COALESCE(m.amount, 0), m.memo FROM voucher v \
    JOIN stock_move m ON m.voucher_id = v.id AND m.kind = 'receipt' AND m.adjust_of IS NULL JOIN stock_item i ON i.id = m.item_id \
    LEFT JOIN catalog_ext x ON x.kind = 'item' AND x.key = i.code WHERE 1 = 1";
const MATERIAL_SQL: &str = "SELECT v.id, v.voucher_no, v.posting_date, COALESCE(m.debit_account, i.cogs_account), \
    COALESCE(m.inventory_account, i.inventory_account), i.code, COALESCE(m.amount, 0), sd.doc_no || ' ' || m.memo FROM voucher v \
    JOIN stock_move m ON m.costed_voucher_id = v.id AND m.kind = 'issue' JOIN stock_item i ON i.id = m.item_id \
    JOIN stock_doc sd ON sd.id = m.doc_id AND sd.reason NOT IN ('XK_BAN','XK_KM','XK_HUY','XK_PL') \
    JOIN catalog_ext x ON x.kind = 'item' AND x.key = i.code AND json_extract(x.data, '$.nature') IN ('material','tool') \
    WHERE COALESCE(m.debit_account, i.cogs_account) LIKE '632%'";
const SERVICE_SQL: &str = "SELECT v.id, v.voucher_no, v.posting_date, d.code, k.code, t.item_code, l.amount, l.memo FROM voucher v \
    JOIN trade_doc td ON td.voucher_id = v.id AND td.kind = 'sale' JOIN trade_line t ON t.voucher_id = v.id \
    JOIN voucher_line l ON l.voucher_id = v.id AND l.line_no = t.line_no JOIN account d ON d.id = l.debit_account \
    JOIN account k ON k.id = l.credit_account LEFT JOIN catalog_ext x ON x.kind = 'item' AND x.key = t.item_code \
    WHERE k.code LIKE '5111%' AND (t.item_code = '' OR json_extract(x.data, '$.nature') = 'service')";
const ASSET_VAT_SQL: &str = "SELECT v.id, v.voucher_no, v.posting_date, d.code, k.code, '', l.amount, l.memo FROM voucher v \
    JOIN voucher_line l ON l.voucher_id = v.id JOIN account d ON d.id = l.debit_account JOIN account k ON k.id = l.credit_account \
    WHERE d.code LIKE '1331%' AND EXISTS (SELECT 1 FROM voucher_line g JOIN account a ON a.id = g.debit_account WHERE g.voucher_id = v.id \
    AND (a.code LIKE '211%' OR a.code LIKE '213%' OR a.code LIKE '217%' OR a.code LIKE '241%')) \
    AND NOT EXISTS (SELECT 1 FROM voucher_line g JOIN account a ON a.id = g.debit_account WHERE g.voucher_id = v.id \
    AND NOT (a.code LIKE '211%' OR a.code LIKE '213%' OR a.code LIKE '217%' OR a.code LIKE '241%' OR a.code LIKE '133%'))";

pub(super) async fn findings(
    c: &mut SqliteConnection,
    rules: &[PairRule],
    s: Scope<'_>,
) -> Result<Vec<PairFinding>, AppError> {
    let mut seen = Groups::new();
    let mut out = Vec::new();
    if let (Scope::Period(..), Some(rule)) = (s, rule_for(rules, soft::MISSING, "")) {
        let wait = soft::pending_accounts(c).await?;
        for r in read(c, PAIR_SQL, s).await? {
            if wait.contains(&r.3) || wait.contains(&r.4) {
                let g = group_of(c, &mut seen, &r.0).await?;
                out.push(finding(rule, &g, "", &r));
            }
        }
    }
    if active(rules, "pair") {
        for r in read(c, PAIR_SQL, s).await? {
            if !rules
                .iter()
                .any(|x| x.kind == "pair" && matches(&x.debit, &r.3) && matches(&x.credit, &r.4))
            {
                continue;
            }
            let g = group_of(c, &mut seen, &r.0).await?;
            if let Some(rule) = pair_rule_for(rules, &g, &r.3, &r.4) {
                out.push(finding(rule, &g, "", &r));
            }
        }
    }
    for (kind, base) in [
        ("stock_nature", NATURE_SQL),
        ("material_cogs", MATERIAL_SQL),
        ("service_revenue", SERVICE_SQL),
        ("asset_vat", ASSET_VAT_SQL),
    ] {
        if !active(rules, kind) {
            continue;
        }
        for r in read(c, base, s).await? {
            let mut item = r.5.as_str();
            if kind == "stock_nature" {
                let (code, nature) = r.5.split_once('\t').unwrap_or((r.5.as_str(), ""));
                if stock_prefixes(nature).iter().any(|p| r.3.starts_with(p)) {
                    continue;
                }
                item = code;
            }
            let g = group_of(c, &mut seen, &r.0).await?;
            if let Some(rule) = rule_for(rules, kind, &g) {
                out.push(finding(rule, &g, item, &r));
            }
        }
    }
    Ok(out)
}

pub(super) async fn items(
    c: &mut SqliteConnection,
    rules: &[PairRule],
) -> Result<Vec<PairFinding>, AppError> {
    let Some(rule) = rule_for(rules, "stock_nature", "") else {
        return Ok(Vec::new());
    };
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT i.code, i.name, i.inventory_account, i.cogs_account, COALESCE(json_extract(x.data, '$.nature'), '') \
         FROM stock_item i LEFT JOIN catalog_ext x ON x.kind = 'item' AND x.key = i.code WHERE i.active = 1 ORDER BY i.code",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter(|(_, _, inv, _, nature)| {
            nature != "service" && !stock_prefixes(nature).iter().any(|p| inv.starts_with(p))
        })
        .map(|(code, name, inv, cogs, _)| PairFinding {
            rule_id: rule.id,
            kind: "stock_nature".into(),
            mode: rule.mode.clone(),
            message: "Thẻ mặt hàng khai tài khoản kho không hợp tính chất. Chứng từ lập sau vẫn lấy tài khoản này.".into(),
            voucher_id: String::new(),
            voucher_no: String::new(),
            date: String::new(),
            doc_type: String::new(),
            item: code,
            debit: inv,
            credit: cogs,
            amount: 0,
            memo: name,
            line: 0,
            field: String::new(),
        })
        .collect())
}

pub(super) async fn override_of(
    c: &mut SqliteConnection,
    v: &[u8],
) -> Result<Option<String>, AppError> {
    let stock: Option<(String, String, String)> = sqlx::query_as(
        "SELECT i.code, m.inventory_account, i.inventory_account FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         WHERE m.voucher_id = ?1 AND m.kind = 'receipt' AND m.adjust_of IS NULL AND m.transit_of IS NULL \
         AND m.inventory_account IS NOT NULL AND m.inventory_account <> i.inventory_account \
         AND m.inventory_account NOT LIKE '151%' AND m.inventory_account NOT LIKE '157%' \
         AND (m.doc_id IS NOT NULL OR EXISTS (SELECT 1 FROM trade_doc t WHERE t.voucher_id = m.voucher_id) \
              OR EXISTS (SELECT 1 FROM trade_adjust_doc t WHERE t.voucher_id = m.voucher_id)) LIMIT 1",
    )
    .bind(v)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some((item, used, own)) = stock {
        return Ok(Some(format!(
            "Mặt hàng {item} ghi vào TK kho {used}, thẻ khai {own}."
        )));
    }
    let cogs: Option<(String, String, String)> = sqlx::query_as(
        "SELECT i.code, m.debit_account, i.cogs_account FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         JOIN trade_doc t ON t.voucher_id = m.voucher_id AND t.kind = 'sale' \
         WHERE m.voucher_id = ?1 AND m.debit_account IS NOT NULL AND m.debit_account <> i.cogs_account LIMIT 1",
    )
    .bind(v)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some((item, used, own)) = cogs {
        return Ok(Some(format!(
            "Mặt hàng {item} ghi giá vốn vào TK {used}, thẻ khai {own}."
        )));
    }
    let back: Option<(String, String)> = sqlx::query_as(
        "SELECT k.code, d.code FROM trade_adjust_doc t JOIN voucher_line l ON l.voucher_id = t.voucher_id \
         JOIN account k ON k.id = l.credit_account JOIN account d ON d.id = l.debit_account \
         WHERE t.voucher_id = ?1 AND t.kind = 'sale_return' AND d.code IN (SELECT COALESCE(m.inventory_account, i.inventory_account) \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.voucher_id = ?1) \
         AND k.code NOT IN (SELECT i.cogs_account FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.voucher_id = ?1) LIMIT 1",
    )
    .bind(v)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some((used, _)) = back {
        return Ok(Some(format!(
            "Hàng bán trả lại ghi giảm giá vốn ở TK {used}, khác thẻ mặt hàng."
        )));
    }
    let input: Option<String> =
        sqlx::query_scalar("SELECT input FROM trade_input WHERE voucher_id = ?1")
            .bind(v)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let Some(x) = input.and_then(|j| serde_json::from_str::<vab_app::trade::TradeInput>(&j).ok())
    else {
        return Ok(None);
    };
    fn given(s: &Option<String>) -> Option<&str> {
        s.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }
    let debt = |a: &str| {
        ["111", "112", "131", "331"]
            .iter()
            .any(|p| a.starts_with(p))
    };
    if let Some(a) = given(&x.settlement_account).filter(|a| !debt(a)) {
        return Ok(Some(format!("Chứng từ ghi khoản thanh toán vào TK {a}.")));
    }
    if let Some(a) = x.lines.iter().find_map(|l| given(&l.vat_account)) {
        return Ok(Some(format!("Dòng hàng chọn riêng TK thuế {a}.")));
    }
    if let Some(a) = x
        .costs
        .iter()
        .find_map(|k| given(&k.counter_account).filter(|a| !a.starts_with("331")))
    {
        return Ok(Some(format!("Chi phí mua hàng ghi Có TK {a}.")));
    }
    Ok(None)
}

pub(super) async fn lines_of(
    c: &mut SqliteConnection,
    v: &[u8],
) -> Result<Vec<PreviewLine>, AppError> {
    type Row = (String, String, String, String, String, String, i64, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT d.code, d.name, COALESCE(od.code || ' ' || od.name, ''), k.code, k.name, COALESCE(ok.code || ' ' || ok.name, ''), \
         l.amount, l.memo FROM voucher_line l JOIN account d ON d.id = l.debit_account JOIN account k ON k.id = l.credit_account \
         LEFT JOIN accounting_object od ON od.id = l.debit_object LEFT JOIN accounting_object ok ON ok.id = l.credit_object \
         WHERE l.voucher_id = ?1 ORDER BY l.line_no",
    )
    .bind(v)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| PreviewLine {
            debit: r.0,
            debit_name: r.1,
            debit_object: r.2,
            credit: r.3,
            credit_name: r.4,
            credit_object: r.5,
            amount: r.6,
            memo: r.7,
        })
        .collect())
}

pub(super) async fn later(c: &mut SqliteConnection) -> Result<Vec<PreviewLater>, AppError> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT i.code, i.name, m.qty, COALESCE(m.debit_account, i.cogs_account), COALESCE(m.inventory_account, i.inventory_account) \
         FROM temp.tx_touch t JOIN stock_move m ON m.id = t.move_id JOIN stock_item i ON i.id = m.item_id \
         WHERE t.kind = 'move' AND m.kind = 'issue' AND m.amount IS NULL ORDER BY m.id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for (item, name, qty, debit, credit) in rows {
        let mut names = Vec::new();
        for a in [&debit, &credit] {
            let n: Option<String> = sqlx::query_scalar("SELECT name FROM account WHERE code = ?1")
                .bind(a)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
            names.push(n.unwrap_or_default());
        }
        let credit_name = names.pop().unwrap_or_default();
        let debit_name = names.pop().unwrap_or_default();
        out.push(PreviewLater {
            item,
            name,
            qty,
            debit,
            debit_name,
            credit,
            credit_name,
        });
    }
    Ok(out)
}

pub(crate) async fn summary(c: &mut SqliteConnection, id: VoucherId) -> Result<String, AppError> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT d.code, k.code, SUM(l.amount) FROM voucher_line l JOIN account d ON d.id = l.debit_account \
         JOIN account k ON k.id = l.credit_account WHERE l.voucher_id = ?1 GROUP BY d.code, k.code ORDER BY MIN(l.line_no) LIMIT 13",
    )
    .bind(id.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let more = rows.len() > 12;
    let mut s = rows
        .iter()
        .take(12)
        .map(|(d, k, a)| format!("Nợ {d}/Có {k} {a}"))
        .collect::<Vec<_>>()
        .join("; ");
    if more {
        s.push_str("; …");
    }
    Ok(s)
}
