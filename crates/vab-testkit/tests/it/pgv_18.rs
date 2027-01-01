use crate::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::collections::HashMap;
use vab_app::trade::AdjustInput;
use vab_domain::permission::{Action, Actor, Function};
use vab_testkit::*;

struct S {
    env: TestEnv,
    api: Api,
}

async fn setup(foreign: bool) -> S {
    let env = env_with(foreign).await;
    env.object("NCC1", "supplier").await;
    env.object("KH1", "customer").await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let api = Api {
        app: vab_api::router(state),
        token: format!("test~{}", env.admin_token),
    };
    let s = S { env, api };
    s.ok(
        "POST",
        "/stock/warehouses",
        json!({ "code": "K1", "name": "Kho K1" }),
    )
    .await;
    s
}

impl S {
    async fn call(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let body = (!body.is_null()).then_some(body);
        self.api.json(method, &format!("/api/v1{path}"), body).await
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert!(s.is_success(), "{method} {path}: {s} {v}");
        v
    }

    async fn refused(&self, body: Value, status: u16, code: &str) -> String {
        let (s, v) = self.call("POST", "/trade/adjustments", body).await;
        assert_eq!(
            (s.as_u16(), v["code"].as_str().unwrap_or_default()),
            (status, code),
            "{v}"
        );
        v["message_vi"].as_str().unwrap_or_default().to_owned()
    }

    async fn adjust(&self, body: Value) -> Value {
        self.ok("POST", "/trade/adjustments", body).await
    }

    async fn item(&self, code: &str, method: &str) {
        self.ok(
            "POST",
            "/stock/items",
            json!({ "code": code, "name": format!("Hàng {code}"), "unit": "cái", "method": method,
                    "inventory_account": "156", "cogs_account": "632" }),
        )
        .await;
    }

    async fn receive(&self, item: &str, date: &str, qty: &str, amount: i64) -> i64 {
        let v = self
            .ok(
                "POST",
                "/stock/receipts",
                json!({ "item": item, "warehouse": "K1", "date": date, "qty": qty, "amount": amount,
                        "counter_account": "111", "memo": "" }),
            )
            .await;
        v["id"].as_i64().unwrap()
    }

    async fn net(&self, account: &str) -> i64 {
        self.env.nets().await.get(account).copied().unwrap_or(0)
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.expect(sql)
    }

    async fn usd(&self, account: &str) -> i64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.fc_original ELSE -l.fc_original END), 0) \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE a.code = ?1 AND l.fc_currency = 'USD' AND e.voided = 0",
        )
        .bind(account)
        .fetch_one(&mut *c)
        .await
        .expect("usd balance")
    }

    async fn rate(&self, date: &str, rate: &str) {
        self.ok(
            "PUT",
            "/exchange-rates",
            json!({ "currency": "USD", "date": date, "rate": rate }),
        )
        .await;
    }
}

fn invoice(number: &str, date: &str) -> Value {
    json!({ "form_no": "1", "series": "C26TBB", "number": number, "date": date })
}

fn doc(kind: &str, date: &str, lines: Value) -> Value {
    let partner = if kind.starts_with("sale") {
        "KH1"
    } else {
        "NCC1"
    };
    json!({ "date": date, "kind": kind, "partner": partner, "settlement": "credit", "memo": "", "lines": lines })
}

fn with(mut body: Value, more: Value) -> Value {
    for (k, v) in more.as_object().unwrap() {
        body[k] = v.clone();
    }
    body
}

fn goods(item: &str, qty: &str, amount: i64) -> Value {
    json!({ "item": item, "warehouse": "K1", "qty": qty, "amount": amount })
}

#[tokio::test]
async fn trade_008_lines_of_one_return_add_up_against_the_stock() {
    let s = setup(false).await;
    s.item("H1", "moving_average").await;
    s.receive("H1", "2026-01-05", "5", 500_000).await;
    for qty in ["5", "3"] {
        let lines = json!([goods("H1", qty, 100_000), goods("H1", qty, 100_000)]);
        s.refused(
            doc("purchase_return", "2026-01-10", lines),
            409,
            "insufficient_stock",
        )
        .await;
    }
    assert_eq!(s.count("SELECT COUNT(*) FROM trade_adjust_doc").await, 0);
    assert_eq!(
        s.count("SELECT COUNT(*) FROM stock_move WHERE kind = 'issue'")
            .await,
        0
    );
}

#[tokio::test]
async fn trade_008_a_return_dated_before_the_receipt_is_refused() {
    let s = setup(false).await;
    s.item("H1", "moving_average").await;
    s.receive("H1", "2026-01-05", "5", 500_000).await;
    let lines = json!([goods("H1", "5", 500_000)]);
    s.refused(
        doc("purchase_return", "2026-01-03", lines),
        409,
        "insufficient_stock_at_date",
    )
    .await;
    assert_eq!(s.count("SELECT COUNT(*) FROM trade_adjust_doc").await, 0);
}

#[tokio::test]
async fn stock_001_a_return_never_leaves_value_without_goods() {
    let s = setup(false).await;
    s.item("H1", "moving_average").await;
    s.receive("H1", "2026-01-05", "10", 100_000).await;
    s.receive("H1", "2026-01-10", "10", 500_000).await;
    s.ok(
        "POST",
        "/stock/issues",
        json!({ "item": "H1", "warehouse": "K1", "date": "2026-01-12", "qty": "15", "memo": "" }),
    )
    .await;
    let back = |qty: &str, amount| {
        doc(
            "purchase_return",
            "2026-01-15",
            json!([goods("H1", qty, amount)]),
        )
    };
    s.refused(back("4", 200_000), 409, "stock_value_negative")
        .await;
    s.adjust(back("4", 120_000)).await;
    s.refused(back("1", 20_000), 409, "stock_value_negative")
        .await;
    s.adjust(back("1", 30_000)).await;
    s.ok("POST", "/stock/costing", json!({ "to": "2026-01-31" }))
        .await;
    assert_eq!(s.net("156").await, 0);
}

#[tokio::test]
async fn stock_002_a_specific_item_is_returned_from_a_named_lot() {
    let s = setup(false).await;
    s.item("D1", "specific").await;
    let lot = s.receive("D1", "2026-01-05", "10", 1_000_000).await;
    let back = |amount, lots: Value| {
        let mut line = goods("D1", "3", amount);
        line["lots"] = lots;
        doc("purchase_return", "2026-01-15", json!([line]))
    };
    s.refused(back(300_000, json!([])), 409, "specific_lot_required")
        .await;
    let from = json!([{ "receipt_move_id": lot, "qty": "3" }]);
    s.refused(back(250_000, from.clone()), 409, "stock_value_negative")
        .await;
    s.adjust(back(300_000, from)).await;
    let lots = s
        .ok("GET", "/stock/lots?item=D1&warehouse=K1", Value::Null)
        .await;
    assert_eq!(lots[0]["remaining_qty"], "7", "{lots}");
    s.ok(
        "GET",
        "/stock/summary?from=2026-01-01&to=2026-01-31",
        Value::Null,
    )
    .await;
}

async fn sell_ten(s: &S) -> Value {
    s.item("H1", "moving_average").await;
    s.item("H2", "moving_average").await;
    s.receive("H1", "2026-03-01", "20", 2_000_000).await;
    s.ok(
        "POST",
        "/trade/sales",
        json!({ "date": "2026-03-10", "partner": "KH1", "invoice": invoice("0000201", "2026-03-10"),
                "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 2_000_000, "vat_code": "10" }] }),
    )
    .await
}

fn give_back(item: &str, qty: &str, amount: i64) -> Value {
    let mut line = goods(item, qty, amount);
    line["vat_code"] = json!("10");
    line["cost"] = json!(1000);
    with(
        doc("sale_return", "2026-03-12", json!([line])),
        json!({ "original_invoice": invoice("201", "2026-03-10") }),
    )
}

#[tokio::test]
async fn trade_010_returns_never_exceed_the_original_invoice() {
    let s = setup(false).await;
    let sale = sell_ten(&s).await;
    let first = s.adjust(give_back("H1", "6", 1_200_000)).await;
    assert_eq!(first["source_voucher_id"], sale["voucher_id"], "{first}");
    s.refused(
        give_back("H1", "1", 1_200_000),
        409,
        "offset_exceeds_balance",
    )
    .await;
    s.refused(give_back("H1", "6", 100_000), 409, "offset_exceeds_balance")
        .await;
    s.refused(give_back("H2", "1", 100_000), 409, "offset_exceeds_balance")
        .await;
    let discount = with(
        doc(
            "sale_discount",
            "2026-03-12",
            json!([{ "amount": 900_000, "vat_code": "10" }]),
        ),
        json!({ "original_invoice": invoice("201", "2026-03-10") }),
    );
    s.refused(discount, 409, "offset_exceeds_balance").await;
    s.adjust(give_back("H1", "4", 800_000)).await;
    let id = first["voucher_id"].as_str().unwrap();
    s.ok(
        "POST",
        &format!("/trade/adjustments/{id}/cancel"),
        json!({ "reason": "nhập nhầm" }),
    )
    .await;
    s.adjust(give_back("H1", "6", 1_200_000)).await;
}

#[tokio::test]
async fn trade_010_a_return_without_the_original_invoice_is_warned() {
    let s = setup(false).await;
    let v = s
        .adjust(doc(
            "sale_discount",
            "2026-03-12",
            json!([{ "amount": 100_000 }]),
        ))
        .await;
    assert!(
        v["warnings"]
            .to_string()
            .contains("adjust_source_unchecked"),
        "{v}"
    );
    assert_eq!(v["source_voucher_id"], "", "{v}");
}

#[tokio::test]
async fn trade_012_a_foreign_purchase_is_returned_in_its_currency() {
    let s = setup(true).await;
    s.item("H1", "moving_average").await;
    s.rate("2026-01-02", "25000").await;
    s.rate("2026-03-20", "26000").await;
    let buy = s
        .ok(
            "POST",
            "/trade/purchases",
            json!({ "date": "2026-03-05", "partner": "NCC1", "currency": "USD", "exchange_rate": "25000",
                    "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 25_000_000, "original": 100_000 }] }),
        )
        .await;
    let source = json!({ "source_voucher_id": buy["voucher_id"] });
    let dong = with(
        doc(
            "purchase_return",
            "2026-03-20",
            json!([goods("H1", "10", 25_000_000)]),
        ),
        source.clone(),
    );
    s.refused(dong, 400, "invalid_input").await;
    let mut line = goods("H1", "10", 25_000_000);
    line["original"] = json!(100_000);
    let usd = with(
        with(doc("purchase_return", "2026-03-20", json!([line])), source),
        json!({ "currency": "USD" }),
    );
    s.refused(
        with(usd.clone(), json!({ "exchange_rate": "26000" })),
        400,
        "invalid_input",
    )
    .await;
    let v = s.adjust(usd).await;
    assert_eq!(v["currency"], "USD", "{v}");
    assert_eq!(v["original_amount"], 100_000, "{v}");
    assert_eq!(s.usd("331").await, 0);
    assert_eq!(s.net("331").await, 0);
    assert_eq!(s.net("635").await, 0);
    assert_eq!(s.net("515").await, 0);
}

#[tokio::test]
async fn trade_012_foreign_receivable_and_payable_are_offset_in_their_currency() {
    let s = setup(true).await;
    s.rate("2026-01-02", "25000").await;
    for (path, partner) in [("/trade/sales", "KH1"), ("/trade/purchases", "NCC1")] {
        let mut line =
            json!({ "description": "Dịch vụ", "amount": 25_000_000, "original": 100_000 });
        if partner == "NCC1" {
            line["account"] = json!("6428");
            line["mode"] = json!("direct");
        }
        s.ok(
            "POST",
            path,
            json!({ "date": "2026-03-05", "partner": partner, "currency": "USD", "exchange_rate": "25000",
                    "lines": [line] }),
        )
        .await;
    }
    let off = |original: i64| {
        json!({ "date": "2026-03-31", "customer": "KH1", "supplier": "NCC1", "amount": 0,
                "currency": "USD", "original": original })
    };
    let (status, v) = s.call("POST", "/trade/offset", off(200_000)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
    s.ok("POST", "/trade/offset", off(40_000)).await;
    assert_eq!((s.usd("131").await, s.usd("331").await), (60_000, -60_000));
}

#[tokio::test]
async fn trade_018_the_tax_of_the_adjustment_invoice_is_entered() {
    let s = setup(false).await;
    s.ok(
        "POST",
        "/trade/sales",
        json!({ "date": "2026-03-10", "partner": "KH1", "invoice": invoice("0000201", "2026-03-10"),
                "lines": [{ "description": "DV", "amount": 1_000_004, "vat_code": "10", "vat_amount": 100_005 }] }),
    )
    .await;
    let back = with(
        doc(
            "sale_return",
            "2026-03-12",
            json!([{ "amount": 1_000_004, "vat_code": "10", "vat_amount": 100_005 }]),
        ),
        json!({ "original_invoice": invoice("201", "2026-03-10") }),
    );
    let v = s.adjust(back).await;
    assert_eq!(v["vat_amount"], 100_005, "{v}");
    assert_eq!((s.net("131").await, s.net("33311").await), (0, 0));
    let far = doc(
        "sale_discount",
        "2026-03-12",
        json!([{ "amount": 1_000_000, "vat_code": "10", "vat_amount": 90_000 }]),
    );
    let msg = s.refused(far.clone(), 400, "invalid_input").await;
    assert!(msg.contains("lý do"), "{msg}");
    s.adjust(with(
        far,
        json!({ "vat_reason": "theo hóa đơn điều chỉnh" }),
    ))
    .await;
}

#[tokio::test]
async fn trade_026_an_expired_rate_on_a_return_is_a_warning() {
    let s = setup(false).await;
    let back = |code: &str| {
        doc(
            "sale_return",
            "2027-01-05",
            json!([{ "amount": 1_000_000, "vat_code": code }]),
        )
    };
    let v = s.adjust(back("8")).await;
    let w = v["warnings"].to_string();
    assert!(
        w.contains("vat_rate_expired") && w.contains("31/12/2026") && w.contains("05/01/2027"),
        "{w}"
    );
    let id = v["voucher_id"].as_str().unwrap();
    let again = s
        .ok("GET", &format!("/trade/adjustments/{id}"), Value::Null)
        .await;
    assert!(
        again["warnings"].to_string().contains("vat_rate_expired"),
        "{again}"
    );
    assert_eq!(again["created_by"], "Quản trị", "{again}");
    let dated = with(
        back("8"),
        json!({ "original_invoice": invoice("7", "2026-12-15") }),
    );
    let v = s.adjust(dated).await;
    assert!(
        !v["warnings"].to_string().contains("vat_rate_expired"),
        "{v}"
    );
    s.refused(back("7"), 400, "invalid_input").await;
}

fn input(v: Value) -> AdjustInput {
    serde_json::from_value(v).expect("adjust input")
}

#[tokio::test]
async fn trade_002_a_resent_return_stops_at_once() {
    let s = setup(false).await;
    s.item("H1", "moving_average").await;
    s.receive("H1", "2026-01-05", "5", 500_000).await;
    let body = input(doc(
        "purchase_return",
        "2026-01-10",
        json!([goods("H1", "5", 500_000)]),
    ));
    let port = s.env.db.trade_adjust();
    let first = port
        .post_trade_adjust(&s.env.admin, &body, Some("lan-1"))
        .await
        .expect("first");
    let again = port
        .post_trade_adjust(&s.env.admin, &body, Some("lan-1"))
        .await
        .expect("resent");
    assert_eq!(first.voucher_id, again.voucher_id);
    assert_eq!(s.count("SELECT COUNT(*) FROM trade_adjust_doc").await, 1);
    assert_eq!(
        s.count("SELECT COUNT(*) FROM stock_move WHERE kind = 'issue'")
            .await,
        1
    );
}

fn sales_only(s: &S) -> Actor {
    let mut grants: HashMap<Function, Action> =
        Function::ALL.iter().map(|f| (*f, Action::all())).collect();
    grants.insert(Function::Purchase, Action::empty());
    Actor::new(s.env.admin.user_id, "chiban", false, true, grants)
}

#[tokio::test]
async fn trade_003_purchase_documents_need_the_purchase_right() {
    let s = setup(false).await;
    let seller = sales_only(&s);
    let port = s.env.db.trade_adjust();
    let buy_back = doc(
        "purchase_return",
        "2026-01-10",
        json!([{ "amount": 100_000, "account": "6428" }]),
    );
    let e = port
        .post_trade_adjust(&seller, &input(buy_back.clone()), None)
        .await
        .expect_err("no purchase right");
    assert_eq!(e.code, "forbidden");
    let made = port
        .post_trade_adjust(&s.env.admin, &input(buy_back), None)
        .await
        .expect("admin");
    let id = vab_domain::VoucherId::from_uuid(made.voucher_id.parse().unwrap());
    let e = port
        .get_trade_adjust(&seller, id)
        .await
        .expect_err("read purchase");
    assert_eq!(e.code, "forbidden");
    let cancel = vab_app::stock::StockCancelInput {
        reason: "thử".into(),
        date: None,
    };
    let e = port
        .cancel_trade_adjust(&seller, id, &cancel)
        .await
        .expect_err("cancel purchase");
    assert_eq!(e.code, "forbidden");
    let jan = (
        time::macros::date!(2026 - 01 - 01),
        time::macros::date!(2026 - 01 - 31),
    );
    let e = port
        .list_trade_adjusts(&seller, Some("purchase_return"), jan.0, jan.1)
        .await
        .expect_err("list purchase");
    assert_eq!(e.code, "forbidden");
    let all = port
        .list_trade_adjusts(&seller, None, jan.0, jan.1)
        .await
        .expect("own side only");
    assert!(all.is_empty());
}
