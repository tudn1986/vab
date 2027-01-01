use super::*;
use time::macros::date;

#[tokio::test]
async fn stock_019_an_item_keeps_an_inventory_account() {
    let s = setup().await;
    let body = |code: &str, inv: &str| json!({ "code": code, "name": "x", "unit": "cái", "method": "fifo", "inventory_account": inv, "cogs_account": "632" });
    for inv in ["111", "331", "154"] {
        let msg = s
            .refused(
                "POST",
                "/stock/items",
                body("X1", inv),
                400,
                "invalid_input",
            )
            .await;
        assert!(msg.contains(inv) && msg.contains("156"), "{msg}");
    }
    for (code, inv) in [
        ("X2", "152"),
        ("X3", "153"),
        ("X4", "155"),
        ("X5", "156"),
        ("X6", "157"),
    ] {
        s.ok("POST", "/stock/items", body(code, inv)).await;
    }
    s.receive("X5", "K1", "2026-01-05", "1", 1_000).await;
    let (st, v) = s
        .call(
            "PUT",
            "/stock/items/X5",
            json!({ "code": "X5", "name": "x", "unit": "thùng", "method": "fifo", "inventory_account": "156", "cogs_account": "632" }),
        )
        .await;
    assert!(!st.is_success(), "{v}");
}

#[tokio::test]
async fn stock_020_an_item_or_warehouse_with_stock_is_not_stopped_silently() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    let off = json!({ "active": false });
    let msg = s
        .refused(
            "PUT",
            "/stock/items/H1/active",
            off.clone(),
            409,
            "has_dependents",
        )
        .await;
    assert!(msg.contains("K1") && msg.contains("10"), "{msg}");
    let msg = s
        .refused(
            "PUT",
            "/stock/warehouses/K1/active",
            off.clone(),
            409,
            "has_dependents",
        )
        .await;
    assert!(msg.contains("H1") && msg.contains("10"), "{msg}");
    s.ok("PUT", "/stock/warehouses/K2/active", off.clone())
        .await;
    s.issue("H1", "K1", "2026-01-10", "10").await;
    s.ok("PUT", "/stock/items/H1/active", off.clone()).await;
    s.ok("PUT", "/stock/warehouses/K1/active", off).await;
    let card = s
        .ok("GET", "/stock/card?item=H1&warehouse=K1", Value::Null)
        .await;
    assert_eq!(card.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn stock_020_a_stopped_item_with_stock_is_still_counted() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    s.run_sql("UPDATE stock_item SET active = 0").await;
    let sheet = s
        .ok(
            "GET",
            "/stock/counts/sheet?date=2026-01-31&warehouse=K1",
            Value::Null,
        )
        .await;
    assert_eq!(sheet[0]["item"], "H1", "{sheet}");
    let id = s
        .ok(
            "POST",
            "/stock/counts",
            json!({ "date": "2026-01-31", "warehouse": "K1", "purpose": "", "conclusion": "", "members": [],
                    "lines": [{ "item": "H1", "counted_qty": "9", "poor_qty": "0", "lost_qty": "0", "note": "" }] }),
        )
        .await["id"]
        .clone();
    s.ok("POST", &format!("/stock/counts/{id}/process"), json!({}))
        .await;
    assert_eq!(s.on_hand("H1", "K1").await, 9.0);
    let body = S::doc(
        "issue",
        "XK_KHAC",
        "2026-02-01",
        "632",
        json!([{ "item": "H1", "qty": "1" }]),
    );
    let msg = s
        .refused("POST", "/stock/docs", body, 400, "invalid_input")
        .await;
    assert!(msg.contains("H1") && msg.contains("theo dõi lại"), "{msg}");
}

async fn balances(s: &S) -> std::collections::BTreeMap<(String, String), i64> {
    let mut c = s.env.db.write_conn().await.expect("conn");
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT a.code, o.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) FROM ledger_line l \
         JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id JOIN accounting_object o ON o.id = l.object_id \
         WHERE e.voided = 0 GROUP BY 1, 2",
    )
    .fetch_all(&mut *c)
    .await
    .expect("balances");
    rows.into_iter()
        .filter(|r| r.2 != 0)
        .map(|(a, o, v)| ((a, o), v))
        .collect()
}

fn merge(into: &str, day: &str) -> Value {
    json!({ "into": into, "date": day, "reason": "trùng" })
}

#[tokio::test]
async fn rep_003_every_balance_leaves_the_merged_object() {
    let s = setup().await;
    let a = s.env.object("A", "supplier").await;
    s.env.object("B", "supplier").await;
    let credit = [("3411", 100), ("3388", 30), ("344", 20)];
    let debit = [("1283", 50), ("1388", 40), ("244", 10)];
    let mut lines = Vec::new();
    for (acc, v) in credit {
        let mut l = line("111", acc, v * 1_000);
        l.credit_object = Some(a);
        lines.push(l);
    }
    for (acc, v) in debit {
        let mut l = line(acc, "111", v * 1_000);
        l.debit_object = Some(a);
        lines.push(l);
    }
    s.env
        .db
        .save_and_post(
            &s.env.admin,
            &voucher("PKT", date!(2026 - 01 - 10), lines),
            None,
        )
        .await
        .expect("số dư");
    let before = s.env.nets().await;
    let mut look = merge("B", "2026-01-31");
    look["preview"] = json!(true);
    let p = s.ok("POST", "/objects/A/merge", look).await;
    let accounts: Vec<(&str, i64)> = p["balances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["account"].as_str().unwrap(),
                b["amount"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        accounts,
        [
            ("1283", 50_000),
            ("1388", 40_000),
            ("244", 10_000),
            ("3388", -30_000),
            ("3411", -100_000),
            ("344", -20_000)
        ]
    );
    assert!(
        balances(&s).await.keys().all(|k| k.1 == "A"),
        "xem trước không ghi gì"
    );
    s.ok("POST", "/objects/A/merge", merge("B", "2026-01-31"))
        .await;
    let after = balances(&s).await;
    assert!(after.keys().all(|k| k.1 == "B"), "{after:?}");
    assert_eq!(after.len(), 6);
    let mut nets = s.env.nets().await;
    nets.retain(|_, v| *v != 0);
    assert_eq!(nets, before, "tổng từng TK không đổi");
    s.env.verify_clean().await;
}

#[tokio::test]
async fn rep_003_a_loan_follows_its_lender() {
    let s = setup().await;
    s.env.object("A", "supplier").await;
    s.env.object("B", "supplier").await;
    let id = s
        .ok(
            "POST",
            "/loan-contracts",
            json!({ "code": "KU1", "name": "Vay", "lender_code": "A", "account": "3411", "amount": 100_000_000, "rate": "10",
                    "start_date": "2026-01-01", "maturity_date": "2026-12-31" }),
        )
        .await["id"]
        .clone();
    let path = format!("/loan-contracts/{id}/vouchers");
    s.ok(
        "POST",
        &path,
        json!({ "kind": "draw", "date": "2026-01-02", "cash_account": "112", "principal": 100_000_000 }),
    )
    .await;
    let r = s
        .ok("POST", "/objects/A/merge", merge("B", "2026-01-31"))
        .await;
    assert!(r["refs"].to_string().contains("Khế ước"), "{r}");
    s.ok(
        "POST",
        &path,
        json!({ "kind": "settle", "date": "2026-02-10", "cash_account": "112", "principal": 10_000_000 }),
    )
    .await;
    let b = balances(&s).await;
    assert_eq!(b.len(), 1, "{b:?}");
    assert_eq!(b[&("3411".to_owned(), "B".to_owned())], -90_000_000);
}

#[tokio::test]
async fn rep_003_live_references_follow_the_kept_object() {
    let s = setup().await;
    let a = s.env.object("A", "customer").await.to_string();
    let b = s.env.object("B", "customer").await.to_string();
    s.ok(
        "POST",
        "/recurring",
        json!({ "code": "DK1", "name": "Thu tiền thuê", "voucher_type": "PKT", "day_of_month": 5, "start_month": "2026-02",
                "memo": "Thuê", "object_id": a,
                "lines": [{ "debit_code": "131", "credit_code": "511", "amount": 1_000_000, "debit_object": a }] }),
    )
    .await;
    s.ok(
        "POST",
        "/bank/rules",
        json!({ "direction": "in", "keyword": "CTY A", "contra_account": "131", "object": a, "memo": "", "active": true }),
    )
    .await;
    s.ok(
        "POST",
        "/sale-contracts",
        json!({ "side": "sale", "code": "HD1", "name": "Bán", "partner_code": "A", "signed_date": "2026-01-05", "value": 1_000 }),
    )
    .await;
    s.ok(
        "POST",
        "/deferred-revenues",
        json!({ "code": "DT1", "name": "Thuê trước", "object_code": "A", "revenue_account": "511", "amount": 1_200, "months": 12,
                "start_month": "2026-02" }),
    )
    .await;
    s.ok(
        "POST",
        "/custody/docs",
        json!({ "kind": "in", "purpose": "keep", "date": "2026-01-10", "partner": "A",
                "lines": [{ "item": "", "name": "Máy", "unit": "cái", "qty": "1" }] }),
    )
    .await;
    s.ok("POST", "/objects/A/merge", merge("B", "2026-01-31"))
        .await;
    let left = s
        .count(
            "SELECT (SELECT COUNT(*) FROM bank_rule WHERE object_id = (SELECT id FROM accounting_object WHERE code = 'A')) \
             + (SELECT COUNT(*) FROM contract_info WHERE partner_code = 'A') + (SELECT COUNT(*) FROM deferred_revenue WHERE object_code = 'A') \
             + (SELECT COUNT(*) FROM custody_doc WHERE partner_id = (SELECT id FROM accounting_object WHERE code = 'A'))",
        )
        .await;
    assert_eq!(left, 0);
    let t = s.ok("GET", "/recurring", Value::Null).await;
    assert!(
        t.to_string().contains(&b) && !t.to_string().contains(&a),
        "{t}"
    );
    let r = s
        .ok(
            "POST",
            "/recurring/run",
            json!({ "month": "2026-02", "post": true }),
        )
        .await;
    assert!(!r.to_string().contains("ngừng"), "{r}");
    assert_eq!(balances(&s).await.len(), 1, "{r}");
    s.env.verify_clean().await;
}

async fn employee(s: &S, code: &str) {
    s.ok(
        "POST",
        "/payroll/employees",
        json!({ "code": code, "name": "Nguyễn An", "group": "admin", "base_salary": 30_000_000, "insurance_salary": 5_310_000,
                "insured": true, "unemployment": true, "start_date": "2026-01-01", "tax_code": "8000000001" }),
    )
    .await;
}

#[tokio::test]
async fn rep_003_an_employee_record_moves_or_stops_the_merge() {
    let s = setup().await;
    for c in ["NV1", "NV2"] {
        employee(&s, c).await;
    }
    s.env.object("NV3", "employee").await;
    s.ok(
        "POST",
        "/payroll/runs",
        json!({ "month": "2026-01", "note": "" }),
    )
    .await;
    let msg = s
        .refused(
            "POST",
            "/objects/NV1/merge",
            merge("NV2", "2026-01-31"),
            409,
            "merge_still_referenced",
        )
        .await;
    assert!(msg.contains("nhân viên") && msg.contains("NV2"), "{msg}");
    s.ok("POST", "/objects/NV1/merge", merge("NV3", "2026-01-31"))
        .await;
    let list = s
        .ok("GET", "/payroll/employees", Value::Null)
        .await
        .to_string();
    assert!(list.contains("NV3") && !list.contains("\"NV1\""), "{list}");
}

#[tokio::test]
async fn rep_003_a_draft_voucher_stops_the_merge() {
    let s = setup().await;
    let a = s.env.object("A", "customer").await.to_string();
    s.env.object("B", "customer").await;
    s.ok(
        "POST",
        "/vouchers",
        json!({ "voucher_type": "PKT", "voucher_date": "2026-01-10", "posting_date": "2026-01-10", "memo": "nháp",
                "lines": [{ "debit_code": "131", "credit_code": "511", "amount": 1_000, "debit_object": a }] }),
    )
    .await;
    let msg = s
        .refused(
            "POST",
            "/objects/A/merge",
            merge("B", "2026-01-31"),
            409,
            "merge_still_referenced",
        )
        .await;
    assert!(msg.contains("nháp") && msg.contains("PKT"), "{msg}");
}

#[tokio::test]
async fn rep_003_the_debt_reports_agree_with_the_ledger_after_a_merge() {
    let s = setup().await;
    let mut lines = Vec::new();
    for (c, v) in [("A", 70), ("B", 100)] {
        let o = s.env.object(c, "customer").await;
        lines.push(json!({ "account": s.env.account("131").await.to_string(), "side": "debit", "amount": v, "object_id": o.to_string() }));
    }
    lines.push(json!({ "account": s.env.account("4118").await.to_string(), "side": "credit", "amount": 170 }));
    s.ok(
        "POST",
        "/opening",
        json!({ "lines": lines, "replace": "all", "reason": "x" }),
    )
    .await;
    s.run_sql(
        "INSERT INTO opening_invoice (account, object_code, invoice_no, invoice_date, due_date, amount, note) VALUES \
         ('131', 'A', '1', '2025-12-01', '2026-01-01', 70, ''), ('131', 'B', '2', '2025-12-02', '2026-01-02', 100, '')",
    )
    .await;
    s.ok("POST", "/objects/A/merge", merge("B", "2026-01-31"))
        .await;
    let d = s
        .ok(
            "GET",
            "/partners/open-docs?account=131&object=B&as_of=2026-01-31",
            Value::Null,
        )
        .await;
    let sum = |k: &str| -> i64 {
        d[k].as_array()
            .unwrap()
            .iter()
            .map(|x| x["amount"].as_i64().unwrap())
            .sum()
    };
    assert_eq!(sum("raises") - sum("settles"), 170, "{d}");
}

#[tokio::test]
async fn rep_012_lots_follow_the_kept_item() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.item("H2", "moving_average", "156").await;
    for (lot, qty) in [("L1", "10"), ("L2", "4"), ("", "3")] {
        let mut l = json!({ "item": "H1", "qty": qty, "amount": 100_000 });
        if !lot.is_empty() {
            l["lot_no"] = json!(lot);
            l["expiry"] = json!("2027-01-01");
        }
        s.ok(
            "POST",
            "/stock/docs",
            S::doc("receipt", "NK_KHAC", "2026-01-05", "111", json!([l])),
        )
        .await;
    }
    let out = |item: &str, lot: &str, qty: &str, day: &str| {
        S::doc(
            "issue",
            "XK_KHAC",
            day,
            "632",
            json!([{ "item": item, "qty": qty, "lot_no": lot }]),
        )
    };
    s.ok("POST", "/stock/docs", out("H1", "L2", "4", "2026-01-10"))
        .await;
    let r = s
        .ok("POST", "/stock/items/H1/merge", merge("H2", "2026-01-31"))
        .await;
    let mut c = s.env.db.write_conn().await.unwrap();
    let got: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT m.lot_no, m.qty, m.expiry FROM stock_move m WHERE m.kind = 'transfer_in' ORDER BY m.lot_no",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    drop(c);
    assert_eq!(
        got,
        [
            (String::new(), "3".to_owned(), None),
            (
                "L1".to_owned(),
                "10".to_owned(),
                Some("2027-01-01".to_owned())
            )
        ],
        "{r}"
    );
    s.ok("POST", "/stock/docs", out("H2", "L1", "10", "2026-02-01"))
        .await;
    let e = s
        .refused(
            "POST",
            "/stock/docs",
            out("H2", "L2", "1", "2026-02-01"),
            409,
            "insufficient_lot",
        )
        .await;
    assert!(e.contains("L2"), "{e}");
}

#[tokio::test]
async fn rep_012_stock_without_a_lot_does_not_go_into_a_lot_tracked_item() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.item("H2", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "3", 300_000).await;
    s.run_sql(
        "INSERT INTO catalog_ext (kind, key, data, updated_at, updated_by) VALUES ('item', 'H2', '{\"lot_tracked\":\"1\"}', '', '')",
    )
    .await;
    let msg = s
        .refused(
            "POST",
            "/stock/items/H1/merge",
            merge("H2", "2026-01-31"),
            400,
            "lot_required",
        )
        .await;
    assert!(msg.contains("H2") && msg.contains("K1"), "{msg}");
}

fn order(kind: &str, partner: &str, item: &str, qty: &str) -> Value {
    json!({ "kind": kind, "date": "2026-01-05", "partner": partner, "memo": "", "terms": "",
            "lines": [{ "description": "", "item": item, "qty": qty, "unit_price": 100_000 }] })
}

#[tokio::test]
async fn rep_012_open_orders_norms_and_mappings_follow_the_kept_item() {
    let s = setup().await;
    s.env.object("NCC1", "supplier").await;
    for i in ["H1", "H2"] {
        s.item(i, "moving_average", "156").await;
    }
    s.item("TP", "moving_average", "155").await;
    let o = s
        .ok(
            "POST",
            "/orders",
            order("purchase_order", "NCC1", "H1", "10"),
        )
        .await["id"]
        .clone();
    s.ok(
        "PUT",
        "/stock/norms/TP",
        json!({ "lines": [{ "component": "H1", "qty": "2" }, { "component": "H2", "qty": "0.5" }] }),
    )
    .await;
    s.ok(
        "POST",
        "/production-orders",
        json!({ "code": "LSX1", "name": "Lệnh 1", "date": "2026-01-05",
                "lines": [{ "item": "H1", "qty": "5", "coef": "1", "warehouse": "K1" }] }),
    )
    .await;
    s.run_sql(
        "INSERT INTO einv_item_map (seller_tax_code, seller_item_key, seller_item_name, unit, item_code, account, uses, updated_at) \
         VALUES ('0101234567', 'x', 'X', '', 'H1', '', 1, '')",
    )
    .await;
    let r = s
        .ok("POST", "/stock/items/H1/merge", merge("H2", "2026-01-31"))
        .await;
    let v = s.ok("GET", &format!("/orders/{o}"), Value::Null).await;
    assert_eq!(v["lines"][0]["item"], "H2", "{v}");
    let n = s.ok("GET", "/stock/norms", Value::Null).await;
    let l = &n[0]["lines"];
    assert_eq!(l.as_array().unwrap().len(), 1, "{n}");
    assert_eq!(
        (&l[0]["component"], &l[0]["qty"]),
        (&json!("H2"), &json!("2.5")),
        "{n}"
    );
    assert_eq!(
        s.count(
            "SELECT (SELECT COUNT(*) FROM einv_item_map WHERE item_code = 'H1') + (SELECT COUNT(*) FROM production_order_line WHERE item_code = 'H1')"
        )
        .await,
        0
    );
    assert!(r["refs"].to_string().contains("Định mức"), "{r}");
}

#[tokio::test]
async fn rep_012_drafts_with_the_old_item_stop_the_merge() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.item("H2", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "3", 300_000).await;
    let mut d = S::doc(
        "issue",
        "XK_KHAC",
        "2026-01-10",
        "632",
        json!([{ "item": "H1", "qty": "1" }]),
    );
    d["post"] = json!(false);
    let v = s.ok("POST", "/stock/docs", d).await;
    let no = v["doc_no"].as_str().unwrap().to_owned();
    let msg = s
        .refused(
            "POST",
            "/stock/items/H1/merge",
            merge("H2", "2026-01-31"),
            409,
            "merge_still_referenced",
        )
        .await;
    assert!(msg.contains(&no), "{msg}");
    s.ok(
        "POST",
        &format!("/stock/docs/{}/cancel", v["id"]),
        json!({ "reason": "bỏ nháp" }),
    )
    .await;
    s.ok("POST", "/stock/items/H1/merge", merge("H2", "2026-01-31"))
        .await;
}
