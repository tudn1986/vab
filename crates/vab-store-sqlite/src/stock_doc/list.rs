use super::*;

#[derive(Default)]
pub(super) struct LineFilter {
    from: Option<String>,
    to: Option<String>,
    doc: Option<i64>,
    voucher: Option<Vec<u8>>,
    only: Option<i64>,
}

impl LineFilter {
    pub(super) fn day(d: Date) -> Self {
        Self::range(d, d)
    }
    pub(super) fn range(from: Date, to: Date) -> Self {
        LineFilter {
            from: Some(d2s(from)),
            to: Some(d2s(to)),
            ..Default::default()
        }
    }
    fn key(key: &str) -> Result<Self, AppError> {
        let missing = || AppError::not_found("phiếu kho");
        let (kind, rest) = key.split_at_checked(1).ok_or_else(missing)?;
        Ok(match kind {
            "d" => LineFilter {
                doc: Some(rest.parse().map_err(|_| missing())?),
                ..Default::default()
            },
            "v" => LineFilter {
                voucher: Some(
                    Uuid::parse_str(rest)
                        .map_err(|_| missing())?
                        .as_bytes()
                        .to_vec(),
                ),
                ..Default::default()
            },
            "m" => LineFilter {
                only: Some(rest.parse().map_err(|_| missing())?),
                ..Default::default()
            },
            _ => return Err(missing()),
        })
    }
}

pub(super) struct Line {
    pub(super) id: i64,
    pub(super) pair: Option<i64>,
    pub(super) kind: &'static str,
    date: String,
    doc: Option<i64>,
    voucher: Option<Uuid>,
    owns_voucher: bool,
    source: &'static str,
    item: String,
    item_name: String,
    unit: String,
    warehouse: String,
    to_warehouse: String,
    qty: Decimal,
    amount: Option<i64>,
    debit: String,
    credit: String,
    inventory: String,
    contra: String,
    object_code: String,
    object_name: String,
    memo: String,
    lot_no: String,
    expiry: Option<String>,
    doc_no: String,
    reason_name: String,
    voucher_no: String,
    money_voucher: Option<Uuid>,
    created_by: String,
}

impl Line {
    pub(super) fn key(&self) -> String {
        match (self.doc, self.voucher) {
            (Some(d), _) => format!("d{d}"),
            (None, Some(v)) if self.owns_voucher => format!("v{v}"),
            _ => format!("m{}", self.id),
        }
    }
}

const LINE_SELECT: &str = "SELECT m.id, m.move_date, m.kind, m.qty, m.amount, m.memo, m.voucher_id, m.costed_voucher_id, m.pair_move_id, \
     m.debit_account, m.doc_id, m.lot_no, m.expiry, m.adjust_of, m.transit_of, \
     COALESCE(m.inventory_account_was, m.inventory_account, i.inventory_account) AS inv, i.code AS item, i.name AS item_name, i.unit, i.cogs_account, \
     w.code AS wh, v.voucher_no AS vno, cv.voucher_no AS cno, u.display_name AS maker, \
     COALESCE(p.inventory_account_was, p.inventory_account) AS pair_inv, pw.code AS pair_wh, \
     o.code AS ocode, o.name AS oname, d.doc_no, rs.name AS reason_name, \
     (SELECT kind FROM trade_doc t WHERE t.voucher_id = m.voucher_id) AS trade, \
     (SELECT kind FROM trade_adjust_doc t WHERE t.voucher_id = m.voucher_id) AS adjust, \
     EXISTS (SELECT 1 FROM stocktake s WHERE s.move_id = m.id) AS counted, \
     EXISTS (SELECT 1 FROM assembly_line a WHERE a.move_id = m.id) AS assembled, \
     (EXISTS (SELECT 1 FROM prodcost_output r WHERE r.receipt_move_id = m.id) OR EXISTS (SELECT 1 FROM jobcost_output j WHERE j.receipt_move_id = m.id) \
        OR EXISTS (SELECT 1 FROM stage_run_step g WHERE g.receipt_move_id = m.id)) AS produced, \
     (SELECT GROUP_CONCAT(code, ', ') FROM (SELECT DISTINCT a.code AS code FROM voucher_line l JOIN account a ON a.id = l.credit_account \
        WHERE l.voucher_id = m.voucher_id AND m.kind = 'receipt' AND a.code <> COALESCE(m.inventory_account_was, m.inventory_account, i.inventory_account) ORDER BY a.code)) AS credits \
     FROM stock_move m JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id \
     JOIN app_user u ON u.id = m.created_by \
     LEFT JOIN voucher v ON v.id = m.voucher_id LEFT JOIN voucher cv ON cv.id = m.costed_voucher_id \
     LEFT JOIN stock_move p ON p.id = m.pair_move_id LEFT JOIN warehouse pw ON pw.id = p.warehouse_id \
     LEFT JOIN stock_doc d ON d.id = m.doc_id LEFT JOIN stock_reason rs ON rs.code = d.reason \
     LEFT JOIN accounting_object o ON o.id = COALESCE(d.object_id, v.object_id) \
     WHERE m.kind NOT IN ('opening', 'transfer_in') AND (?1 IS NULL OR m.move_date >= ?1) AND (?2 IS NULL OR m.move_date <= ?2) \
     AND (?3 IS NULL OR m.doc_id = ?3) AND (?4 IS NULL OR m.voucher_id = ?4) AND (?5 IS NULL OR m.id = ?5) \
     ORDER BY m.move_date, COALESCE(m.ord, m.id), m.id";

fn read_line(r: &sqlx::sqlite::SqliteRow) -> Result<Line, AppError> {
    let kind: String = col(r, "kind")?;
    let kind = match kind.as_str() {
        "receipt" => "receipt",
        "issue" => "issue",
        _ => "transfer",
    };
    let doc: Option<i64> = col(r, "doc_id")?;
    let trade: Option<String> = col(r, "trade")?;
    let adjust: Option<String> = col(r, "adjust")?;
    let flag = |k: &str| -> Result<bool, AppError> { Ok(col::<i64>(r, k)? != 0) };
    let valued: Option<i64> = col(r, "adjust_of")?;
    let transit: Option<i64> = col(r, "transit_of")?;
    let source = if doc.is_some() {
        "slip"
    } else if adjust.is_some() {
        "return"
    } else if let Some(t) = &trade {
        if t == "sale" { "sale" } else { "purchase" }
    } else if flag("counted")? {
        "stocktake"
    } else if flag("assembled")? {
        "assembly"
    } else if flag("produced")? {
        "production"
    } else if valued.is_some() || transit.is_some() {
        "purchase"
    } else {
        "old"
    };
    let id16 = |k: &str| -> Result<Option<Uuid>, AppError> {
        col::<Option<Vec<u8>>>(r, k)?
            .map(|b| uuid_of(&b))
            .transpose()
    };
    let voucher = id16("voucher_id")?;
    let costed = id16("costed_voucher_id")?;
    let inventory: String = col(r, "inv")?;
    let debit_own: Option<String> = col(r, "debit_account")?;
    let pair_inv: Option<String> = col(r, "pair_inv")?;
    let contra = match kind {
        "receipt" => col::<Option<String>>(r, "credits")?.unwrap_or_default(),
        "issue" => debit_own.map_or_else(|| col(r, "cogs_account"), Ok)?,
        _ => pair_inv.filter(|a| *a != inventory).unwrap_or_default(),
    };
    let (debit, credit) = if kind == "receipt" {
        (inventory.clone(), contra.clone())
    } else {
        (contra.clone(), inventory.clone())
    };
    let money = if kind == "receipt" { voucher } else { costed };
    let money_no: Option<String> = col(r, if kind == "receipt" { "vno" } else { "cno" })?;
    let own_no: Option<String> = col(r, "vno")?;
    let text = |k: &str| -> Result<String, AppError> {
        Ok(col::<Option<String>>(r, k)?.unwrap_or_default())
    };
    let reason_name = match source {
        "slip" => text("reason_name")?,
        "purchase" if transit.is_some() => "Nhập kho hàng mua đi đường".to_owned(),
        "purchase" if valued.is_some() => "Điều chỉnh giá trị hàng mua".to_owned(),
        "purchase" => "Mua hàng".to_owned(),
        "sale" => "Bán hàng".to_owned(),
        "return" => match adjust.as_deref() {
            Some("sale_return") => "Hàng bán bị trả lại",
            Some("purchase_return") => "Trả lại hàng mua",
            _ => "Giảm giá, điều chỉnh",
        }
        .to_owned(),
        "stocktake" => if kind == "receipt" {
            "Kiểm kê thừa"
        } else {
            "Kiểm kê thiếu"
        }
        .to_owned(),
        "assembly" => "Lắp ráp, tháo dỡ".to_owned(),
        "production" => "Nhập kho thành phẩm từ giá thành".to_owned(),
        _ => String::new(),
    };
    Ok(Line {
        id: col(r, "id")?,
        pair: col(r, "pair_move_id")?,
        kind,
        date: col(r, "move_date")?,
        doc,
        voucher,
        owns_voucher: voucher.is_some(),
        source,
        item: col(r, "item")?,
        item_name: col(r, "item_name")?,
        unit: col(r, "unit")?,
        warehouse: col(r, "wh")?,
        to_warehouse: text("pair_wh")?,
        qty: dec(&col::<String>(r, "qty")?)?,
        amount: col(r, "amount")?,
        debit,
        credit,
        inventory,
        contra,
        object_code: text("ocode")?,
        object_name: text("oname")?,
        memo: col(r, "memo")?,
        lot_no: col(r, "lot_no")?,
        expiry: col(r, "expiry")?,
        doc_no: match col::<Option<String>>(r, "doc_no")? {
            Some(n) => n,
            None => own_no.unwrap_or_default(),
        },
        reason_name,
        voucher_no: money_no.unwrap_or_default(),
        money_voucher: money,
        created_by: col(r, "maker")?,
    })
}

pub(super) async fn load_lines(
    c: &mut SqliteConnection,
    f: &LineFilter,
) -> Result<Vec<Line>, AppError> {
    let rows = sqlx::query(LINE_SELECT)
        .bind(&f.from)
        .bind(&f.to)
        .bind(f.doc)
        .bind(&f.voucher)
        .bind(f.only)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    rows.iter().map(read_line).collect()
}

fn line_view(l: &Line) -> StockDocLineView {
    StockDocLineView {
        key: l.key(),
        doc_no: l.doc_no.clone(),
        date: l.date.clone(),
        kind: l.kind.to_owned(),
        source: l.source.to_owned(),
        reason_name: l.reason_name.clone(),
        move_id: l.id,
        item: l.item.clone(),
        item_name: l.item_name.clone(),
        unit: l.unit.clone(),
        warehouse: l.warehouse.clone(),
        to_warehouse: l.to_warehouse.clone(),
        qty: l.qty.normalize().to_string(),
        amount: l.amount,
        debit_account: l.debit.clone(),
        credit_account: l.credit.clone(),
        object_code: l.object_code.clone(),
        object_name: l.object_name.clone(),
        memo: l.memo.clone(),
        lot_no: l.lot_no.clone(),
        expiry: l.expiry.clone(),
        voucher_id: l.money_voucher.map(|v| v.to_string()),
        voucher_no: l.voucher_no.clone(),
    }
}

fn joined(it: impl Iterator<Item = String>) -> String {
    let set: std::collections::BTreeSet<String> = it
        .flat_map(|s| s.split(", ").map(str::to_owned).collect::<Vec<_>>())
        .filter(|s| !s.is_empty())
        .collect();
    set.into_iter().collect::<Vec<_>>().join(", ")
}

fn group(lines: &[&Line]) -> StockDocRow {
    let f = lines[0];
    let uncosted = lines.iter().filter(|l| l.amount.is_none()).count();
    StockDocRow {
        key: f.key(),
        id: f.doc,
        kind: f.kind.to_owned(),
        doc_no: f.doc_no.clone(),
        date: f.date.clone(),
        status: "posted".into(),
        source: f.source.to_owned(),
        reason: String::new(),
        reason_name: f.reason_name.clone(),
        warehouse: joined(lines.iter().map(|l| l.warehouse.clone())),
        to_warehouse: joined(lines.iter().map(|l| l.to_warehouse.clone())),
        final_warehouse: String::new(),
        source_doc: None,
        person: String::new(),
        object_code: f.object_code.clone(),
        object_name: f.object_name.clone(),
        memo: f.memo.clone(),
        lines: lines.len(),
        qty: lines
            .iter()
            .map(|l| l.qty)
            .sum::<Decimal>()
            .normalize()
            .to_string(),
        amount: (uncosted == 0).then(|| lines.iter().filter_map(|l| l.amount).sum()),
        uncosted,
        inventory_accounts: joined(lines.iter().map(|l| l.inventory.clone())),
        contra_accounts: joined(lines.iter().map(|l| l.contra.clone())),
        voucher_id: f.money_voucher.map(|v| v.to_string()),
        voucher_no: f.voucher_no.clone(),
        created_by: f.created_by.clone(),
    }
}

async fn doc_heads(
    c: &mut SqliteConnection,
    f: &LineFilter,
) -> Result<Vec<(StockDocRow, i64, String, StockDocInput)>, AppError> {
    let rows = sqlx::query(
        "SELECT d.id, d.kind, d.doc_no, d.doc_date, d.status, d.reason, rs.name AS reason_name, w.code AS wh, tw.code AS twh, \
         (SELECT code FROM warehouse WHERE id = d.final_warehouse_id) AS fwh, d.source_id, \
         d.person, d.memo, d.input, d.version, d.cancel_reason, o.code AS ocode, o.name AS oname, u.display_name AS maker \
         FROM stock_doc d JOIN stock_reason rs ON rs.code = d.reason JOIN warehouse w ON w.id = d.warehouse_id \
         LEFT JOIN warehouse tw ON tw.id = d.to_warehouse_id LEFT JOIN accounting_object o ON o.id = d.object_id \
         JOIN app_user u ON u.id = d.created_by \
         WHERE (?1 IS NULL OR d.doc_date >= ?1) AND (?2 IS NULL OR d.doc_date <= ?2) AND (?3 IS NULL OR d.id = ?3) \
         ORDER BY d.doc_date, d.id",
    )
    .bind(&f.from)
    .bind(&f.to)
    .bind(f.doc)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let input: StockDocInput =
            serde_json::from_str(&col::<String>(r, "input")?).map_err(AppError::internal)?;
        let id: i64 = col(r, "id")?;
        let mut qty = Decimal::ZERO;
        for l in &input.lines {
            qty += parse_qty(&l.qty).unwrap_or_default();
        }
        let text = |k: &str| -> Result<String, AppError> {
            Ok(col::<Option<String>>(r, k)?.unwrap_or_default())
        };
        let total: i64 = input.lines.iter().filter_map(|l| l.amount).sum();
        let row = StockDocRow {
            key: format!("d{id}"),
            id: Some(id),
            kind: col(r, "kind")?,
            doc_no: col(r, "doc_no")?,
            date: col(r, "doc_date")?,
            status: col(r, "status")?,
            source: "slip".into(),
            reason: col(r, "reason")?,
            reason_name: col(r, "reason_name")?,
            warehouse: col(r, "wh")?,
            to_warehouse: text("twh")?,
            final_warehouse: text("fwh")?,
            source_doc: col(r, "source_id")?,
            person: col(r, "person")?,
            object_code: text("ocode")?,
            object_name: text("oname")?,
            memo: col(r, "memo")?,
            lines: input.lines.len(),
            qty: qty.normalize().to_string(),
            amount: (input.kind == "receipt").then_some(total),
            uncosted: 0,
            inventory_accounts: String::new(),
            contra_accounts: joined(
                input
                    .lines
                    .iter()
                    .map(|l| l.account.clone().unwrap_or_default())
                    .chain(input.account.clone()),
            ),
            voucher_id: None,
            voucher_no: String::new(),
            created_by: col(r, "maker")?,
        };
        out.push((row, col(r, "version")?, col(r, "cancel_reason")?, input));
    }
    Ok(out)
}

fn with_moves(mut head: StockDocRow, lines: &[&Line]) -> StockDocRow {
    if lines.is_empty() {
        return head;
    }
    let g = group(lines);
    head.qty = g.qty;
    head.lines = g.lines;
    head.amount = g.amount;
    head.uncosted = g.uncosted;
    head.inventory_accounts = g.inventory_accounts;
    head.contra_accounts = g.contra_accounts;
    head.voucher_id = g.voucher_id;
    head.voucher_no = g.voucher_no;
    head
}

pub(super) async fn doc_view(
    c: &mut SqliteConnection,
    key: &str,
) -> Result<StockDocView, AppError> {
    let f = LineFilter::key(key)?;
    let lines = load_lines(c, &f).await?;
    let refs: Vec<&Line> = lines.iter().collect();
    if let Some(doc) = f.doc {
        let (head, version, cancel_reason, mut input) = doc_heads(c, &f)
            .await?
            .pop()
            .ok_or_else(|| AppError::not_found("phiếu kho"))?;
        super::links::attach(c, doc, &mut input).await?;
        let (sources, issued) = super::links::of_key(c, key).await?;
        return Ok(StockDocView {
            head: with_moves(head, &refs),
            input: Some(input),
            detail: lines.iter().map(line_view).collect(),
            version,
            cancel_reason,
            sources,
            issued,
            link_notes: Vec::new(),
        });
    }
    if refs.is_empty() {
        return Err(AppError::not_found("phiếu kho"));
    }
    let (sources, issued) = super::links::of_key(c, key).await?;
    Ok(StockDocView {
        head: group(&refs),
        input: None,
        detail: lines.iter().map(line_view).collect(),
        version: 0,
        cancel_reason: String::new(),
        sources,
        issued,
        link_notes: Vec::new(),
    })
}

fn wanted(kind: Option<&str>, k: &str) -> bool {
    kind.map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none_or(|x| x == k)
}

impl Db {
    pub(crate) async fn stock_docs(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
        kind: Option<&str>,
    ) -> Result<Vec<StockDocRow>, AppError> {
        if from > to {
            return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
        }
        let mut c = self.read().await?;
        let f = LineFilter::range(from, to);
        let lines = load_lines(&mut c, &f).await?;
        let mut order: Vec<String> = Vec::new();
        let mut by_key: BTreeMap<String, Vec<&Line>> = BTreeMap::new();
        for l in &lines {
            let k = l.key();
            let e = by_key.entry(k.clone()).or_default();
            if e.is_empty() {
                order.push(k);
            }
            e.push(l);
        }
        let mut heads: BTreeMap<String, StockDocRow> = BTreeMap::new();
        let mut idle: Vec<StockDocRow> = Vec::new();
        for (h, ..) in doc_heads(&mut c, &f).await? {
            match by_key.get(&h.key) {
                Some(ls) => {
                    heads.insert(h.key.clone(), with_moves(h, ls));
                }
                None => idle.push(h),
            }
        }
        let mut out: Vec<StockDocRow> = order
            .iter()
            .map(|k| heads.remove(k).unwrap_or_else(|| group(&by_key[k])))
            .collect();
        out.extend(idle);
        out.retain(|r| wanted(kind, &r.kind));
        out.sort_by(|a, b| a.date.cmp(&b.date));
        Ok(out)
    }

    pub(crate) async fn stock_doc_get(
        &self,
        _actor: &Actor,
        key: &str,
    ) -> Result<StockDocView, AppError> {
        let mut c = self.read().await?;
        doc_view(&mut c, key).await
    }

    pub(crate) async fn stock_doc_lines(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
        kind: Option<&str>,
    ) -> Result<Vec<StockDocLineView>, AppError> {
        if from > to {
            return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
        }
        let mut c = self.read().await?;
        Ok(load_lines(&mut c, &LineFilter::range(from, to))
            .await?
            .iter()
            .filter(|l| wanted(kind, l.kind))
            .map(line_view)
            .collect())
    }
}
