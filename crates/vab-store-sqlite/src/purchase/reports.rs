use super::*;
use std::collections::BTreeMap;

fn dec(s: &str) -> Decimal {
    s.trim().parse::<Decimal>().unwrap_or(Decimal::ZERO)
}

type PurchaseRow = (
    Vec<u8>,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
);

impl Db {
    #[allow(clippy::too_many_lines, clippy::collapsible_if)]
    pub(crate) async fn report_purchase_detail(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
        partner: Option<&str>,
        item: Option<&str>,
        buyer: Option<&str>,
    ) -> Result<Vec<PurchaseDetailRow>, AppError> {
        let mut r = self.read().await?;
        let f = |s: Option<&str>| {
            s.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let (partner, item, buyer) = (f(partner), f(item), f(buyer));
        let rules = crate::load::tax_rules(&mut r).await?;
        let sql = crate::sqlsafe::sql(&[
            "SELECT t.voucher_id, t.doc_date, v.voucher_no, t.invoice_no, o.code, o.name, COALESCE(b.code, ''), \
             l.item_code, l.line_no, l.description, l.unit, l.qty, l.unit_price, COALESCE(i.name, ''), l.amount, l.discount \
             FROM trade_line l JOIN trade_doc t ON t.voucher_id = l.voucher_id JOIN voucher v ON v.id = t.voucher_id \
             JOIN accounting_object o ON o.id = t.partner_id LEFT JOIN accounting_object b ON b.id = t.buyer_id \
             LEFT JOIN stock_item i ON i.code = l.item_code \
             WHERE t.kind = 'purchase' AND t.doc_date BETWEEN ?1 AND ?2 AND ",
            LIVE,
            " AND (?3 IS NULL OR o.code = ?3) AND (?4 IS NULL OR l.item_code = ?4) AND (?5 IS NULL OR b.code = ?5) \
             ORDER BY t.doc_date, v.voucher_no, l.line_no",
        ]);
        let rows: Vec<PurchaseRow> = sqlx::query_as(sql)
            .bind(d2s(from))
            .bind(d2s(to))
            .bind(partner.as_deref())
            .bind(item.as_deref())
            .bind(buyer.as_deref())
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        let mut inputs: BTreeMap<Vec<u8>, Option<TradeInput>> = BTreeMap::new();
        for (
            vid_b,
            date,
            vno,
            inv_no,
            pcode,
            pname,
            bcode,
            icode,
            ln,
            desc,
            unit,
            qty,
            price,
            iname,
            amount,
            disc,
        ) in rows
        {
            if !inputs.contains_key(&vid_b) {
                let vid = VoucherId::from_uuid(uuid_of(&vid_b)?);
                inputs.insert(vid_b.clone(), load_trade_input(&mut r, vid).await?);
            }
            let input = inputs.get(&vid_b).and_then(Option::as_ref);
            let line =
                input.and_then(|x| x.lines.get(usize::try_from(ln - 1).unwrap_or(usize::MAX)));
            let base = amount - disc;
            let (mut invoice_no, mut invoice_date, mut vat) = (inv_no.clone(), String::new(), 0i64);
            if let (Some(inp), Some(l)) = (input, line) {
                if let Some(inv) = inp.invoice.as_ref() {
                    invoice_date = d2s(inv.date);
                    if let Some(code) = l
                        .vat_code
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        vat = match l.vat_amount {
                            Some(v) => v,
                            None => match rules.rate_or_expired(code, inv.date) {
                                Some(d) => vab_domain::tax::compute_vat(base, d.rate.percent)?,
                                None => 0,
                            },
                        };
                    }
                }
            }
            if inv_no.is_empty() {
                let sql = crate::sqlsafe::sql(&[
                    "SELECT r.form_no || ' ' || r.series || ' ' || r.number, r.invoice_date, l.vat_amount \
                     FROM invoice_receipt_line l JOIN invoice_receipt r ON r.voucher_id = l.voucher_id \
                     JOIN voucher v ON v.id = r.voucher_id WHERE l.source_voucher_id = ?1 AND l.source_line_no = ?2 AND ",
                    LIVE,
                    " LIMIT 1",
                ]);
                let late: Option<(String, String, i64)> = sqlx::query_as(sql)
                    .bind(&vid_b)
                    .bind(ln)
                    .fetch_optional(&mut *r)
                    .await
                    .map_err(db)?;
                if let Some((n, d, v)) = late {
                    invoice_no = n;
                    invoice_date = d;
                    vat = v;
                }
            }
            out.push(PurchaseDetailRow {
                kind: "purchase".into(),
                date,
                voucher_no: vno,
                invoice_date,
                invoice_no,
                partner: pcode,
                partner_name: pname,
                buyer: bcode,
                item: icode,
                item_name: if iname.is_empty() { desc } else { iname },
                unit,
                qty,
                unit_price: price,
                amount,
                discount: disc,
                return_qty: String::new(),
                return_amount: 0,
                reduction: 0,
                vat_amount: vat,
            });
        }
        if buyer.is_none() {
            let sql = crate::sqlsafe::sql(&[
                "SELECT d.voucher_id, d.kind, d.doc_date, v.voucher_no, d.invoice_no, o.code, o.name, d.net_amount, d.vat_amount \
                 FROM trade_adjust_doc d JOIN voucher v ON v.id = d.voucher_id JOIN accounting_object o ON o.id = d.partner_id \
                 WHERE d.kind IN ('purchase_return','purchase_discount') AND d.doc_date BETWEEN ?1 AND ?2 AND ",
                LIVE,
                " AND (?3 IS NULL OR o.code = ?3) ORDER BY d.doc_date, v.voucher_no",
            ]);
            type AdjRow = (
                Vec<u8>,
                String,
                String,
                String,
                String,
                String,
                String,
                i64,
                i64,
            );
            let adj: Vec<AdjRow> = sqlx::query_as(sql)
                .bind(d2s(from))
                .bind(d2s(to))
                .bind(partner.as_deref())
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
            for (vid_b, kind, date, vno, inv_no, pcode, pname, net, vat) in adj {
                let moves: Vec<(String, String, String, String, Option<i64>)> = sqlx::query_as(
                    "SELECT i.code, i.name, i.unit, m.qty, m.amount FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
                     WHERE m.voucher_id = ?1 ORDER BY m.id",
                )
                .bind(&vid_b)
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
                let ret = kind == "purchase_return";
                let mut first = true;
                let mut rest = net;
                let mut push = |icode: String,
                                iname: String,
                                unit: String,
                                qty: String,
                                value: i64,
                                out: &mut Vec<PurchaseDetailRow>| {
                    out.push(PurchaseDetailRow {
                        kind: kind.clone(),
                        date: date.clone(),
                        voucher_no: vno.clone(),
                        invoice_date: if inv_no.is_empty() {
                            String::new()
                        } else {
                            date.clone()
                        },
                        invoice_no: inv_no.clone(),
                        partner: pcode.clone(),
                        partner_name: pname.clone(),
                        buyer: String::new(),
                        item: icode,
                        item_name: iname,
                        unit,
                        qty: String::new(),
                        unit_price: String::new(),
                        amount: 0,
                        discount: 0,
                        return_qty: if ret { qty } else { String::new() },
                        return_amount: if ret { value } else { 0 },
                        reduction: if ret { 0 } else { value },
                        vat_amount: if first { vat } else { 0 },
                    });
                    first = false;
                };
                for (icode, iname, unit, qty, amt) in moves {
                    if item.as_deref().is_some_and(|x| x != icode) {
                        continue;
                    }
                    let value = amt.unwrap_or(0).abs();
                    rest -= value;
                    push(
                        icode,
                        iname,
                        unit,
                        if dec(&qty).is_zero() {
                            String::new()
                        } else {
                            qty
                        },
                        value,
                        &mut out,
                    );
                }
                if rest > 0 && item.is_none() {
                    push(
                        String::new(),
                        "Không theo mặt hàng".into(),
                        String::new(),
                        String::new(),
                        rest,
                        &mut out,
                    );
                }
            }
            out.sort_by(|a, b| (&a.date, &a.voucher_no).cmp(&(&b.date, &b.voucher_no)));
        }
        Ok(out)
    }

    #[allow(clippy::type_complexity)]
    pub(crate) async fn report_purchase_by_buyer(
        &self,
        actor: &Actor,
        from: Date,
        to: Date,
        buyer: Option<&str>,
    ) -> Result<Vec<PurchaseByBuyerRow>, AppError> {
        let rows = self
            .report_purchase_detail(actor, from, to, None, None, buyer)
            .await?;
        let mut r = self.read().await?;
        #[allow(clippy::type_complexity)]
        let mut agg: BTreeMap<
            (String, Option<String>),
            (String, String, Decimal, i64, i64, i64, i64),
        > = BTreeMap::new();
        for x in rows {
            for key in [
                (x.buyer.clone(), None),
                (x.buyer.clone(), Some(x.item.clone())),
            ] {
                let (name, unit) = match key.1.as_deref() {
                    None => (String::new(), String::new()),
                    Some("") => ("Không theo mặt hàng".to_owned(), String::new()),
                    Some(_) => (x.item_name.clone(), x.unit.clone()),
                };
                let item_row = key.1.as_deref().is_some_and(|i| !i.is_empty());
                let e = agg
                    .entry(key)
                    .or_insert((name, unit, Decimal::ZERO, 0, 0, 0, 0));
                if item_row {
                    e.2 += dec(&x.qty);
                }
                e.3 += x.amount;
                e.4 += x.discount;
                e.5 += x.return_amount;
                e.6 += x.reduction;
            }
        }
        let mut out = Vec::new();
        for ((b, it), (iname, unit, q, amount, disc, ret, red)) in agg {
            let bname: String = if b.is_empty() {
                "Không có nhân viên mua hàng".into()
            } else {
                sqlx::query_scalar("SELECT name FROM accounting_object WHERE code = ?1")
                    .bind(&b)
                    .fetch_optional(&mut *r)
                    .await
                    .map_err(db)?
                    .unwrap_or_default()
            };
            out.push(PurchaseByBuyerRow {
                buyer: b,
                buyer_name: bname,
                item: it.clone().unwrap_or_default(),
                item_name: iname,
                unit,
                qty: if it.as_deref().is_none_or(str::is_empty) {
                    String::new()
                } else {
                    q.normalize().to_string()
                },
                amount,
                discount: disc,
                return_amount: ret,
                reduction: red,
                net: amount - disc - ret - red,
            });
        }
        Ok(out)
    }

    pub(crate) async fn report_payable_invoices(
        &self,
        _actor: &Actor,
        as_of: Date,
        partner: Option<&str>,
    ) -> Result<Vec<PayableInvoiceRow>, AppError> {
        let r = self.debt_invoices("331", as_of, partner).await?;
        Ok(r.rows
            .into_iter()
            .map(|d| PayableInvoiceRow {
                partner: d.partner,
                partner_name: d.partner_name,
                date: d.date,
                voucher_no: d.voucher_no,
                voucher_id: d.voucher_id,
                voucher_type: d.voucher_type,
                invoice_no: d.invoice_no,
                due_date: d.due_date,
                amount: d.amount,
                paid: d.paid,
                open: d.open,
                overdue_days: d.overdue_days,
            })
            .collect())
    }

    pub(crate) async fn report_order_progress(
        &self,
        actor: &Actor,
        from: Date,
        to: Date,
        partner: Option<&str>,
    ) -> Result<Vec<OrderProgressRow>, AppError> {
        let orders = self
            .list_orders(actor, Some("purchase_order"), None, Some(from), Some(to))
            .await?;
        let want = partner.map(str::trim).filter(|s| !s.is_empty());
        let mut out = Vec::new();
        for o in orders {
            if want.is_some_and(|w| w != o.partner) || o.status == "draft" {
                continue;
            }
            for l in &o.lines {
                let q = dec(&l.qty);
                let (received_qty, received_amount) = match &l.fulfilled_qty {
                    Some(f) => {
                        let fq = dec(f);
                        let v = if q.is_zero() {
                            0
                        } else {
                            use rust_decimal::prelude::ToPrimitive;
                            (Decimal::from(l.amount) * fq.min(q) / q)
                                .round()
                                .to_i64()
                                .unwrap_or(0)
                        };
                        (fq.normalize().to_string(), v)
                    }
                    None => {
                        let v = if o.net_amount > 0 {
                            i64::try_from(
                                i128::from(l.amount)
                                    * i128::from(o.fulfilled_net.min(o.net_amount))
                                    / i128::from(o.net_amount),
                            )
                            .unwrap_or(0)
                        } else {
                            0
                        };
                        (String::new(), v)
                    }
                };
                out.push(OrderProgressRow {
                    order_no: o.order_no.clone(),
                    date: o.date.clone(),
                    due_date: o.due_date.clone().unwrap_or_default(),
                    partner: o.partner.clone(),
                    partner_name: o.partner_name.clone(),
                    status: o.status.clone(),
                    line_no: l.line_no,
                    item: l.item.clone().unwrap_or_default(),
                    description: l.description.clone(),
                    unit: l.unit.clone(),
                    qty: l.qty.clone(),
                    amount: l.amount,
                    received_qty,
                    received_amount,
                    remaining_qty: l.remaining_qty.clone().unwrap_or_default(),
                    remaining_amount: (l.amount - received_amount).max(0),
                    overdue: o.overdue,
                });
            }
        }
        Ok(out)
    }

    pub(crate) async fn report_transit(
        &self,
        _actor: &Actor,
        as_of: Date,
        partner: Option<&str>,
    ) -> Result<Vec<TransitOpenRow>, AppError> {
        let mut r = self.read().await?;
        super::transit::open_rows(&mut r, as_of, partner).await
    }

    pub(crate) async fn report_purchase_cost_recon(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<PurchaseCostReconRow>, AppError> {
        let mut r = self.read().await?;
        let mut out = Vec::new();
        let sql = crate::sqlsafe::sql(&[
            "SELECT p.voucher_id, v.voucher_no, p.doc_date, o.code, p.amount + CASE p.non_deductible WHEN 1 THEN p.vat_amount ELSE 0 END, \
             (SELECT COALESCE(SUM(a.amount), 0) FROM purchase_cost_alloc a WHERE a.voucher_id = p.voucher_id) \
             FROM purchase_cost p JOIN voucher v ON v.id = p.voucher_id JOIN accounting_object o ON o.id = p.partner_id \
             WHERE p.doc_date BETWEEN ?1 AND ?2 AND ",
            LIVE,
            " ORDER BY p.doc_date, v.voucher_no",
        ]);
        let costs: Vec<(Vec<u8>, String, String, String, i64, i64)> = sqlx::query_as(sql)
            .bind(d2s(from))
            .bind(d2s(to))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        for (id, no, d, p, amount, alloc) in costs {
            out.push(PurchaseCostReconRow {
                kind: "cost".into(),
                voucher_id: VoucherId::from_uuid(uuid_of(&id)?).to_string(),
                voucher_no: no,
                date: d,
                partner: p,
                amount,
                allocated: alloc,
                difference: amount - alloc,
            });
        }
        let sql = crate::sqlsafe::sql(&[
            "SELECT t.voucher_id, v.voucher_no, t.doc_date, o.code FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id \
             JOIN accounting_object o ON o.id = t.partner_id WHERE t.kind = 'purchase' AND t.doc_date BETWEEN ?1 AND ?2 AND ",
            LIVE,
            " ORDER BY t.doc_date, v.voucher_no",
        ]);
        let docs: Vec<(Vec<u8>, String, String, String)> = sqlx::query_as(sql)
            .bind(d2s(from))
            .bind(d2s(to))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        for (id, no, d, p) in docs {
            let vid = VoucherId::from_uuid(uuid_of(&id)?);
            let own: i64 = load_trade_input(&mut r, vid)
                .await?
                .map_or(0, |i| i.costs.iter().map(|c| c.amount).sum());
            let other: i64 = allocated_costs_of(&mut r, vid)
                .await?
                .iter()
                .map(|a| a.amount)
                .sum();
            if own == 0 && other == 0 {
                continue;
            }
            out.push(PurchaseCostReconRow {
                kind: "purchase".into(),
                voucher_id: vid.to_string(),
                voucher_no: no,
                date: d,
                partner: p,
                amount: own,
                allocated: other,
                difference: own + other,
            });
        }
        Ok(out)
    }

    pub(crate) async fn list_trades_by_buyer(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        from: Date,
        to: Date,
        buyer: &str,
    ) -> Result<Vec<vab_app::trade::TradeView>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT t.voucher_id FROM trade_doc t JOIN accounting_object b ON b.id = t.buyer_id \
             WHERE t.doc_date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR t.kind = ?3) AND b.code = ?4 \
             ORDER BY t.doc_date DESC, t.voucher_id DESC LIMIT 1000",
        )
        .bind(d2s(from))
        .bind(d2s(to))
        .bind(kind.map(str::trim).filter(|s| !s.is_empty()))
        .bind(buyer.trim())
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for b in ids {
            out.push(crate::trade::view_of(&mut r, VoucherId::from_uuid(uuid_of(&b)?)).await?);
        }
        Ok(out)
    }
}
