use super::*;
use vab_domain::costing::{CostMethod, Flow, Movement, cost_issues};

fn mv(seq: u64, flow: Flow) -> Movement {
    Movement { seq, flow }
}

fn receipt(seq: u64, qty: i64, amount: i64) -> Movement {
    let qty = qty.into();
    mv(seq, Flow::Receipt { qty, amount })
}

fn issue(seq: u64, qty: i64) -> Movement {
    let qty = qty.into();
    mv(seq, Flow::Issue { qty })
}

#[test]
fn stock_017_period_average_rounds_the_running_total() {
    let mut moves = vec![receipt(1, 6, 3)];
    moves.extend((2..=6).map(|s| issue(s, 1)));
    let r = cost_issues(CostMethod::PeriodAverage, 0.into(), 0, &moves).unwrap();
    let costs: Vec<i64> = r.issues.iter().map(|i| i.amount).collect();
    assert_eq!(costs, [1, 0, 1, 0, 1]);
    assert_eq!((r.closing_qty, r.closing_amount), (1.into(), 0));
}

#[test]
fn stock_017_a_thousand_small_issues_leave_the_right_value() {
    let mut moves = vec![receipt(1, 1000, 100_500)];
    moves.extend((2..=1000).map(|s| issue(s, 1)));
    let r = cost_issues(CostMethod::PeriodAverage, 0.into(), 0, &moves).unwrap();
    assert_eq!(r.closing_amount, 100);
    assert!(r.issues.iter().all(|i| (100..=101).contains(&i.amount)));
    moves.push(issue(1001, 1));
    let r = cost_issues(CostMethod::PeriodAverage, 0.into(), 0, &moves).unwrap();
    assert_eq!((r.closing_qty, r.closing_amount), (0.into(), 0));
    assert_eq!(r.issues.last().unwrap().amount, 100);
}

#[tokio::test]
async fn stock_017_the_next_month_can_be_costed() {
    let s = setup().await;
    s.item("H1", "period_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "6", 3).await;
    for d in 10..15 {
        s.issue("H1", "K1", &format!("2026-01-{d}"), "1").await;
    }
    let (st, v) = s.cost("2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("156").await, 0);
    s.receive("H1", "K1", "2026-02-05", "5", 5_000).await;
    s.issue("H1", "K1", "2026-02-10", "1").await;
    let (st, v) = s.cost("2026-02-28").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("156").await, 4_167);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn stock_017_costs_booked_with_the_old_rounding_are_kept() {
    let s = setup().await;
    s.item("H1", "period_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "1000", 100_500).await;
    for d in 10..13 {
        s.issue("H1", "K1", &format!("2026-01-{d}"), "1").await;
    }
    let (st, v) = s.cost("2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    s.run_sql("UPDATE stock_move SET amount = 101 WHERE kind = 'issue'")
        .await;
    s.issue("H1", "K1", "2026-02-10", "997").await;
    let (st, v) = s.cost("2026-02-28").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["total_cost"], 100_197);
}

#[tokio::test]
async fn stock_017_one_more_issue_in_a_costed_month_is_not_a_change() {
    let s = setup().await;
    s.item("H1", "period_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "1000", 100_500).await;
    for d in 10..15 {
        s.issue("H1", "K1", &format!("2026-01-{d}"), "1").await;
    }
    s.cost("2026-01-31").await;
    s.issue("H1", "K1", "2026-01-09", "1").await;
    let (st, v) = s.cost("2026-01-31").await;
    assert_eq!(
        (st, &v["issues_costed"]),
        (StatusCode::OK, &json!(1)),
        "{v}"
    );
    assert_eq!(s.net("632").await, 603);
}

#[tokio::test]
async fn stock_008_costing_the_kept_item_alone_pulls_its_source_in() {
    let s = setup().await;
    for i in ["H1", "H2", "H9"] {
        s.item(i, "moving_average", "156").await;
        s.receive(i, "K1", "2026-01-05", "10", 1_000_000).await;
    }
    s.issue("H2", "K1", "2026-01-06", "5").await;
    s.receive("H2", "K1", "2026-01-07", "5", 1_000_000).await;
    s.issue("H9", "K1", "2026-01-08", "1").await;
    s.ok(
        "POST",
        "/stock/items/H1/merge",
        json!({ "into": "H2", "date": "2026-01-20", "reason": "trùng" }),
    )
    .await;
    s.issue("H2", "K1", "2026-01-25", "2").await;
    let r = s
        .ok(
            "POST",
            "/stock/costing/items",
            json!({ "to": "2026-01-31", "items": ["H2"] }),
        )
        .await;
    assert_eq!(s.net("632").await, 750_000, "{r}");
    let done: Vec<&str> = r["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["item"].as_str().unwrap())
        .collect();
    assert_eq!(done, ["H1", "H2"], "không kéo thêm H9");
    assert_eq!(r["pulled_in"], json!(["H1"]));
    s.cost("2026-01-31").await;
    assert_eq!(s.net("632").await, 850_000);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn stock_008_two_merges_in_a_row() {
    let s = setup().await;
    for i in ["H1", "H2", "H3"] {
        s.item(i, "moving_average", "156").await;
    }
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    for (from, into, day) in [("H1", "H2", 20), ("H2", "H3", 21)] {
        s.ok(
            "POST",
            &format!("/stock/items/{from}/merge"),
            json!({ "into": into, "date": format!("2026-01-{day}"), "reason": "trùng" }),
        )
        .await;
    }
    s.issue("H3", "K1", "2026-01-25", "4").await;
    let r = s
        .ok(
            "POST",
            "/stock/costing/items",
            json!({ "to": "2026-01-31", "items": ["H3"] }),
        )
        .await;
    assert_eq!(s.net("632").await, 400_000, "{r}");
    assert_eq!(r["pulled_in"], json!(["H1", "H2"]));
    s.item("H4", "moving_average", "156").await;
    s.receive("H4", "K1", "2026-01-05", "1", 1_000).await;
    s.issue("H4", "K1", "2026-01-06", "1").await;
    let r = s
        .ok(
            "POST",
            "/stock/costing/items",
            json!({ "to": "2026-01-31", "items": ["H4"] }),
        )
        .await;
    assert_eq!(r["pulled_in"], json!([]));
}

#[tokio::test]
async fn stock_008_a_real_ring_next_to_a_merged_item_is_still_solved() {
    let s = setup().await;
    s.item("H1", "period_average", "156").await;
    s.item("H2", "period_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    s.transfer("H1", "K1", "K2", "2026-01-06", "6").await;
    s.transfer("H1", "K2", "K1", "2026-01-08", "3").await;
    s.ok(
        "POST",
        "/stock/items/H1/merge",
        json!({ "into": "H2", "date": "2026-01-20", "reason": "trùng" }),
    )
    .await;
    s.issue("H2", "K1", "2026-01-25", "7").await;
    s.issue("H2", "K2", "2026-01-25", "3").await;
    let (st, v) = s.cost("2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!((s.net("632").await, s.net("156").await), (1_000_000, 0));
}

#[tokio::test]
async fn stock_013_a_late_receipt_is_noticed_when_no_issue_is_waiting() {
    for (method, late) in [
        ("period_average", "2026-01-25"),
        ("moving_average", "2026-01-15"),
    ] {
        let s = setup().await;
        s.item("H1", method, "156").await;
        s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
        s.issue("H1", "K1", "2026-01-20", "5").await;
        s.cost("2026-01-31").await;
        assert_eq!(s.net("632").await, 500_000);
        let (st, v) = s.cost("2026-01-31").await;
        assert_eq!((st, &v["issues_costed"]), (StatusCode::OK, &json!(0)));
        s.receive("H1", "K1", late, "10", 2_000_000).await;
        let msg = s
            .refused(
                "POST",
                "/stock/costing",
                json!({ "to": "2026-01-31" }),
                409,
                "costing_changed",
            )
            .await;
        assert!(
            msg.contains("H1") && msg.contains("500000") && msg.contains("750000"),
            "{msg}"
        );
        let v = json!({ "from": "2026-01-01", "to": "2026-01-31", "reason": "nhập bổ sung", "preview": false });
        s.ok("POST", "/stock/costing/redo", v).await;
        assert_eq!(s.net("632").await, 750_000);
        s.env.verify_clean().await;
    }
}

#[tokio::test]
async fn stock_013_old_differences_in_a_locked_period_do_not_stop_the_others() {
    let s = setup().await;
    for i in ["H1", "H2"] {
        s.item(i, "moving_average", "156").await;
        s.receive(i, "K1", "2026-01-05", "10", 1_000_000).await;
    }
    s.issue("H1", "K1", "2026-01-20", "5").await;
    s.cost("2026-01-31").await;
    s.receive("H1", "K1", "2026-01-10", "10", 2_000_000).await;
    s.lock(1).await;
    s.issue("H2", "K1", "2026-02-10", "1").await;
    let (st, v) = s.cost("2026-02-28").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("632").await, 600_000);
}

#[tokio::test]
async fn stock_015_a_provision_dated_before_the_last_one_is_refused() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    let body = |d: &str, nrv: i64| json!({ "as_of": d, "memo": "", "lines": [{ "item": "H1", "nrv_unit": nrv, "note": "" }] });
    let last = s
        .ok("POST", "/stock/provisions", body("2026-12-31", 90_000))
        .await;
    let msg = s
        .refused(
            "POST",
            "/stock/provisions",
            body("2026-06-30", 92_000),
            409,
            "not_latest_provision",
        )
        .await;
    assert!(msg.contains("31/12/2026"), "{msg}");
    assert_eq!(s.net("2294").await, -100_000);
    let cancel = format!("/stock/provisions/{}/cancel", last["id"]);
    s.ok("POST", &cancel, json!({ "reason": "lập lại theo thứ tự" }))
        .await;
    s.ok("POST", "/stock/provisions", body("2026-06-30", 92_000))
        .await;
    s.ok("POST", "/stock/provisions", body("2026-12-31", 90_000))
        .await;
    assert_eq!(s.net("2294").await, -100_000);
}

#[tokio::test]
async fn stock_016_uncosted_transfers_keep_their_value() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.item("H2", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    s.transfer("H1", "K1", "K2", "2026-01-06", "8").await;
    let sheet = s
        .ok(
            "GET",
            "/stock/provisions/sheet?as_of=2026-12-31",
            Value::Null,
        )
        .await;
    assert_eq!(sheet["lines"][0]["cost"], 1_000_000, "{sheet}");
    let p = s
        .ok(
            "POST",
            "/stock/provisions",
            json!({ "as_of": "2026-12-31", "memo": "", "lines": [{ "item": "H1", "nrv_unit": 90_000, "note": "" }] }),
        )
        .await;
    assert_eq!(p["required"], 100_000);
    let k2 = s
        .ok(
            "GET",
            "/stock/counts/sheet?date=2026-01-31&warehouse=K2",
            Value::Null,
        )
        .await;
    assert_eq!(k2[0]["book_amount"], 800_000, "{k2}");
    let aging = s
        .ok("GET", "/stock/aging?as_of=2026-01-31", Value::Null)
        .await;
    let total: i64 = aging
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["amount"].as_i64().unwrap())
        .sum();
    assert_eq!(total, 1_000_000);
    let sum = s
        .ok(
            "GET",
            "/stock/summary?from=2026-01-01&to=2026-01-31",
            Value::Null,
        )
        .await;
    assert_eq!(sum[1]["closing_amount"], 800_000, "{sum}");
    assert_eq!(sum[1]["provisional"], true);
    s.ok(
        "POST",
        "/stock/items/H1/merge",
        json!({ "into": "H2", "date": "2026-02-01", "reason": "trùng" }),
    )
    .await;
    let sheet = s
        .ok(
            "GET",
            "/stock/provisions/sheet?as_of=2026-12-31",
            Value::Null,
        )
        .await;
    assert_eq!(sheet["lines"].as_array().unwrap().len(), 1, "{sheet}");
    assert_eq!(sheet["lines"][0]["item"], "H2");
    assert_eq!(sheet["lines"][0]["cost"], 1_000_000);
}

#[tokio::test]
async fn stock_016_transfers_back_and_forth_keep_the_total() {
    let s = setup().await;
    s.item("H1", "period_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    s.transfer("H1", "K1", "K2", "2026-01-06", "8").await;
    s.transfer("H1", "K2", "K1", "2026-01-07", "3").await;
    let sheet = s
        .ok(
            "GET",
            "/stock/provisions/sheet?as_of=2026-01-31",
            Value::Null,
        )
        .await;
    assert_eq!(sheet["lines"][0]["cost"], 1_000_000, "{sheet}");
}

#[test]
fn stock_001_a_negative_value_is_an_error_not_a_panic() {
    let moves = |last: Movement| {
        vec![
            receipt(1, 2, 100),
            mv(
                2,
                Flow::Adjust {
                    amount: -150,
                    lot: Some(1),
                },
            ),
            last,
        ]
    };
    for m in [
        CostMethod::MovingAverage,
        CostMethod::PeriodAverage,
        CostMethod::Fifo,
    ] {
        for q in [1, 2] {
            let r = cost_issues(m, 0.into(), 0, &moves(issue(3, q)));
            assert!(r.is_err(), "{m:?} xuất {q}: {r:?}");
        }
    }
}

#[tokio::test]
async fn stock_001_one_broken_item_does_not_hide_the_others() {
    let s = setup().await;
    for i in ["H1", "H2", "H3"] {
        s.item(i, "moving_average", "156").await;
        s.receive(i, "K1", "2026-01-05", "10", 1_000_000).await;
        s.issue(i, "K1", "2026-01-20", "4").await;
    }
    s.run_sql(
        "INSERT INTO stock_move (item_id, warehouse_id, move_date, kind, qty, amount, memo, created_by, created_at, inventory_account, adjust_of) \
         SELECT m.item_id, m.warehouse_id, '2026-01-10', 'receipt', '0', -2000000, '', m.created_by, m.created_at, m.inventory_account, m.id \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.kind = 'receipt' AND i.code IN ('H1', 'H3')",
    )
    .await;
    let run = s
        .ok("GET", "/stock/costing?to=2026-01-31", Value::Null)
        .await;
    assert_eq!(run["total_cost"], 400_000, "{run}");
    let bad: Vec<&str> = run["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["item"].as_str().unwrap())
        .collect();
    assert_eq!(bad, ["H1", "H3"]);
    let lines = s
        .ok("GET", "/stock/costing/lines?to=2026-01-31", Value::Null)
        .await;
    assert_eq!(lines.as_array().unwrap().len(), 3, "{lines}");
    let msg = s
        .refused(
            "POST",
            "/stock/costing",
            json!({ "to": "2026-01-31" }),
            409,
            "stock_value_negative",
        )
        .await;
    assert!(msg.contains("H1") && msg.contains("H3"), "{msg}");
    assert_eq!(s.net("632").await, 0);
    s.ok(
        "POST",
        "/stock/costing/items",
        json!({ "to": "2026-01-31", "items": ["H2"] }),
    )
    .await;
    assert_eq!(s.net("632").await, 400_000);
}

#[tokio::test]
async fn stock_002_a_broken_item_is_one_line_of_the_reports() {
    let s = setup().await;
    s.item("D1", "specific", "156").await;
    s.item("H1", "moving_average", "156").await;
    let lot = s.receive("D1", "K1", "2026-01-05", "10", 1_000_000).await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    let mut body = S::issue_body("D1", "K1", "2026-01-15", "3");
    body["lots"] = json!([{ "receipt_move_id": lot, "qty": "3" }]);
    s.ok("POST", "/stock/issues", body).await;
    s.run_sql("DELETE FROM stock_issue_lot").await;
    for (path, rows) in [
        ("/stock/summary?from=2026-01-01&to=2026-01-31", ""),
        ("/stock/aging?as_of=2026-01-31", ""),
        ("/stock/provisions/sheet?as_of=2026-01-31", "lines"),
        ("/stock/counts/sheet?date=2026-01-31&warehouse=K1", ""),
    ] {
        let v = s.ok("GET", path, Value::Null).await;
        let list = if rows.is_empty() { &v } else { &v[rows] };
        let list = list.as_array().unwrap();
        assert_eq!(list.len(), 2, "{path}: {v}");
        let err = |i: usize| list[i]["error"].as_str().unwrap_or_default().to_owned();
        assert!(err(0).contains("D1"), "{path}: {v}");
        assert_eq!(err(1), "", "{path}");
    }
    let msg = s
        .refused(
            "POST",
            "/stock/provisions",
            json!({ "as_of": "2026-01-31", "memo": "", "lines": [] }),
            409,
            "specific_lot_required",
        )
        .await;
    assert!(msg.contains("D1"), "{msg}");
}

#[tokio::test]
async fn trade_008_assembly_uses_the_same_stock_check_as_an_issue() {
    let s = setup().await;
    s.item("LK1", "moving_average", "156").await;
    s.item("TP", "moving_average", "155").await;
    s.receive("LK1", "K1", "2026-03-20", "10", 1_000_000).await;
    let asm = |date: &str, qty: &[&str]| {
        let inputs: Vec<Value> = qty
            .iter()
            .map(|q| json!({ "item": "LK1", "warehouse": "K1", "qty": q }))
            .collect();
        json!({ "kind": "assemble", "date": date, "memo": "", "inputs": inputs,
                "outputs": [{ "item": "TP", "warehouse": "K1", "qty": "1" }] })
    };
    let msg = s
        .refused(
            "POST",
            "/assemblies",
            asm("2026-03-10", &["5"]),
            409,
            "insufficient_stock_at_date",
        )
        .await;
    assert!(msg.contains("LK1"), "{msg}");
    s.refused(
        "POST",
        "/assemblies",
        asm("2026-03-21", &["6", "6"]),
        409,
        "insufficient_stock",
    )
    .await;
    assert_eq!(s.count("SELECT COUNT(*) FROM assembly").await, 0);
    s.ok("POST", "/assemblies", asm("2026-03-21", &["6", "4"]))
        .await;
}
