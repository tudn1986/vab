use crate::common::Api;
use serde_json::{Value, json};
use vab_store_sqlite::request_log::confirm_pending_scope;
use vab_testkit::*;

async fn api(tag: &str) -> Api {
    let api = Api::setup(tag).await;
    api.ok(
        "POST",
        "/api/v1/stock/warehouses",
        Some(json!({ "code": "K1", "name": "Kho" })),
    )
    .await;
    let item = json!({ "code": "H1", "name": "Hàng", "unit": "cái", "method": "moving_average", "inventory_account": "156", "cogs_account": "632" });
    api.ok("POST", "/api/v1/stock/items", Some(item)).await;
    for (code, kind) in [
        ("NCC1", "supplier"),
        ("KH1", "customer"),
        ("NV1", "employee"),
    ] {
        api.ok(
            "POST",
            "/api/v1/objects",
            Some(json!({ "code": code, "name": code, "kind": kind, "tax_code": "0100109106" })),
        )
        .await;
    }
    api
}

async fn mode(api: &Api, kind: &str, mode: &str) {
    let rules = api.ok("GET", "/api/v1/account-pairs/rules", None).await;
    let r = rules
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == kind)
        .unwrap()
        .clone();
    let b = json!({ "kind": kind, "doc_type": "", "debit": "", "credit": "", "mode": mode, "message": r["message"] });
    api.ok(
        "PUT",
        &format!("/api/v1/account-pairs/rules/{}", r["id"]),
        Some(b),
    )
    .await;
}

fn service(number: &str, account: Option<&str>) -> Value {
    json!({ "date": "2026-03-05", "partner": "NCC1", "settlement": "credit", "doc_type": "service", "invoice_mode": "with",
        "invoice": { "form_no": "1", "series": "C26TAA", "number": number, "date": "2026-03-05" },
        "lines": [{ "description": "Có tài khoản", "amount": 100_000, "vat_code": "10", "account": "6422" },
                  { "description": "Phí quản lý", "amount": 1_000_000, "vat_code": "10", "account": account }] })
}
fn pkt(kind: &str, debit: Option<&str>, credit: Option<&str>) -> Value {
    json!({ "voucher_type": kind, "voucher_no": null, "voucher_date": "2026-03-08", "posting_date": "2026-03-08", "memo": "Thử", "object_id": null,
        "lines": [{ "debit_code": debit, "credit_code": credit, "amount": 500_000, "memo": "Thử" }] })
}
fn sides(p: &Value) -> Vec<String> {
    p["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{}/{} {}",
                l["debit"].as_str().unwrap(),
                l["credit"].as_str().unwrap(),
                l["amount"]
            )
        })
        .collect()
}
fn notes(p: &Value) -> Vec<(String, String, i64, String)> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let fs = if p.is_array() { p } else { &p["findings"] };
    fs.as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                s(&f["kind"]),
                s(&f["mode"]),
                f["line"].as_i64().unwrap(),
                s(&f["field"]),
            )
        })
        .collect()
}
fn note(kind: &str, mode: &str, line: i64, field: &str) -> (String, String, i64, String) {
    (kind.into(), mode.into(), line, field.into())
}
const DOCS: &str = "/api/v1/trade/documents?from=2026-01-01&to=2026-12-31";
const BUY: &str = "/api/v1/trade/purchases";

#[tokio::test]
async fn a_blank_expense_account_waits_on_1381_only_when_confirmed() {
    let api = api("cb_mua").await;
    let (s, p) = api.preview("POST", BUY, service("1", None)).await;
    assert_eq!(s, 200, "{p}");
    assert!(sides(&p).contains(&"1381/331 1000000".to_owned()), "{p}");
    assert_eq!(notes(&p), [note("account_missing", "warn", 2, "debit")]);
    let (s, e) = api.call("POST", BUY, Some(service("1", None))).await;
    assert_eq!((s.as_u16(), &e["code"]), (422, &json!("account_missing")));
    let (s, v) = api.confirmed("POST", BUY, service("1", None)).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(
        (&v["net_amount"], &v["vat_amount"], &v["status"]),
        (&json!(1_100_000), &json!(110_000), &json!("posted"))
    );

    let scan = "/api/v1/account-pairs/scan?from=2026-01-01&to=2026-12-31";
    let waiting = |r: &Value| {
        r.as_array()
            .unwrap()
            .iter()
            .filter(|x| x["kind"] == "account_missing")
            .count()
    };
    assert_eq!(waiting(&api.ok("GET", scan, None).await), 1);
    let id = v["voucher_id"].as_str().unwrap();
    api.ok(
        "PUT",
        &format!("/api/v1/trade/documents/{id}"),
        Some(service("1", Some("6421"))),
    )
    .await;
    assert_eq!(waiting(&api.ok("GET", scan, None).await), 0);

    mode(&api, "account_missing", "block").await;
    let (s, p) = api.preview("POST", BUY, service("3", None)).await;
    assert_eq!(
        (s.as_u16(), notes(&p)),
        (200, vec![note("account_missing", "block", 2, "debit")])
    );
    let before = api.ok("GET", DOCS, None).await.as_array().unwrap().len();
    let (s, e) = api.confirmed("POST", BUY, service("3", None)).await;
    assert_eq!(s, 422, "{e}");
    assert!(
        e["message_vi"]
            .as_str()
            .unwrap()
            .contains("Dòng 2 chưa chọn TK chi phí"),
        "{e}"
    );
    assert_eq!(
        api.ok("GET", DOCS, None).await.as_array().unwrap().len(),
        before
    );

    mode(&api, "account_missing", "ask").await;
    let set = |v: &str| json!({ "value": v });
    api.ok(
        "PUT",
        "/api/v1/settings/app/default_accounts",
        Some(set(r#"{"pending_debit":"242"}"#)),
    )
    .await;
    let (_, p) = api.preview("POST", BUY, service("4", None)).await;
    assert!(sides(&p).contains(&"242/331 1000000".to_owned()), "{p}");
}

#[tokio::test]
async fn a_voucher_with_a_blank_side_stays_balanced() {
    let env = env().await;
    let save = |i: Value| {
        let env = &env;
        async move {
            let i = serde_json::from_value(i).unwrap();
            confirm_pending_scope(env.db.save_and_post(&env.admin, &i, None)).await
        }
    };
    save(pkt("PKT", Some("6422"), None))
        .await
        .expect("trống Có");
    save(pkt("PKT", None, Some("111"))).await.expect("trống Nợ");
    save(pkt("PKT", None, None)).await.expect("trống cả hai");
    save(pkt("PKT", Some("3381"), None)).await.expect("Nợ 3381");
    let n = env.nets().await;
    assert_eq!((n["6422"], n["111"]), (500_000, -500_000));
    assert_eq!((n["1381"], n["3381"]), (500_000, -500_000));
    let (d, c) = env.totals().await;
    assert_eq!(d, c);
    env.verify_clean().await;
    env.account_rules("block").await;
    assert!(save(pkt("PKT", Some("6422"), None)).await.is_err());
    assert_eq!(env.totals().await, (d, c));
    let class = env.db.pairs().pair_rules(&env.admin).await.unwrap();
    let r = class.iter().find(|r| r.kind == "account_class").unwrap();
    let i =
        serde_json::from_value(json!({ "kind": r.kind, "mode": "allow", "message": r.message }))
            .unwrap();
    env.db
        .pairs()
        .pair_rule_update(&env.admin, r.id, &i)
        .await
        .unwrap();
    for (a, b) in [("99999", "111"), ("111", "111"), ("131", "111")] {
        assert!(save(pkt("PKT", Some(a), Some(b))).await.is_err(), "{a}/{b}");
    }
}

#[tokio::test]
async fn a_receipt_on_another_account_only_warns() {
    let env = env().await;
    let post = |i: Value| {
        let env = &env;
        async move {
            env.db
                .save_and_post(&env.admin, &serde_json::from_value(i).unwrap(), None)
                .await
        }
    };
    post(pkt("PT", Some("112"), Some("511")))
        .await
        .expect("phiếu thu ghi 112: chỉ cảnh báo");
    env.account_rules("block").await;
    assert!(post(pkt("PT", Some("112"), Some("511"))).await.is_err());
    env.verify_clean().await;
}

#[tokio::test]
async fn the_check_points_at_the_line_and_the_cell() {
    let api = api("cb_o").await;
    let ask = json!({ "doc_type": "voucher", "voucher_type": "PC", "lines": [
        { "debit": "6422", "credit": "111", "amount": 1 }, { "debit": "", "credit": "111", "amount": 1 }, { "debit": "6422", "credit": "112", "amount": 1 }] });
    let r = api
        .ok("POST", "/api/v1/account-pairs/check", Some(ask))
        .await;
    assert_eq!(
        notes(&r),
        [
            note("account_missing", "warn", 2, "debit"),
            note("account_class", "warn", 3, "credit")
        ]
    );
    let b = json!({ "kind": "account_missing", "doc_type": "purchase", "debit": "", "credit": "", "mode": "block", "message": "x" });
    let (s, _) = api
        .call("POST", "/api/v1/account-pairs/rules", Some(b))
        .await;
    assert_eq!(s, 400);
    let mut d = service("8", Some("331"));
    d["lines"][1]["account"] = json!("111");
    let (s, p) = api.preview("POST", BUY, d).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(notes(&p), [note("account_class", "warn", 2, "debit")]);
}

#[tokio::test]
async fn several_sub_accounts_must_be_chosen_on_the_settlement_cell() {
    let api = api("cb_con").await;
    let list = api.ok("GET", "/api/v1/accounts", None).await;
    let id = |c: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|a| a["code"] == c)
            .unwrap()["id"]
            .clone()
    };
    for c in ["3311", "3312"] {
        api.ok(
            "POST",
            "/api/v1/accounts",
            Some(json!({ "code": c, "name": c, "parent": id("331"), "policy_note": "" })),
        )
        .await;
    }
    let goods = json!({ "date": "2026-03-05", "partner": "NCC1", "settlement": "credit",
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "description": "" }] });
    let (s, p) = api.preview("POST", BUY, goods.clone()).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(sides(&p), ["156/3311 1000000"]);
    assert_eq!(notes(&p), [note("account_missing", "block", 0, "settle")]);
    let (_, e) = api.confirmed("POST", BUY, goods.clone()).await;
    assert_eq!(e["code"], "account_ambiguous", "{e}");
    let mut chosen = goods;
    chosen["settlement_account"] = json!("3311");
    let v = api.ok("POST", BUY, Some(chosen)).await;
    assert_eq!(v["settlement_account"], "3311");
}

#[tokio::test]
async fn input_vat_on_an_expense_account_is_posted_but_never_deducted() {
    let api = api("cb_thue").await;
    let buy = |number: &str, vat_account: Option<&str>| {
        let mut b = service(number, Some("6427"));
        b["lines"] = json!([{ "description": "Thanh lý", "amount": 90_000_000, "vat_code": "8", "vat_amount": 7_200_000, "account": "6427", "vat_account": vat_account }]);
        b
    };
    let (s, p) = api.preview("POST", BUY, buy("1", Some("6427"))).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(sides(&p), ["6427/331 90000000", "6427/331 7200000"]);
    assert_eq!(notes(&p), [note("account_class", "warn", 1, "vat")]);
    let v = api.ok("POST", BUY, Some(buy("1", Some("6427")))).await;
    assert_eq!(
        (&v["net_amount"], &v["vat_amount"], &v["gross_amount"]),
        (&json!(97_200_000), &json!(0), &json!(97_200_000))
    );
    let doc = format!(
        "/api/v1/trade/documents/{}",
        v["voucher_id"].as_str().unwrap()
    );
    let i = api.ok("GET", &format!("{doc}/input"), None).await;
    assert_eq!(i["lines"][0]["vat_account"], "6427");
    const LIST: &str = "/api/v1/reports/vat/invoices?from=2026-03-01&to=2026-03-31&direction=input";
    const FORM: &str = "/api/v1/reports/vat/return-01gtgt?from=2026-03-01&to=2026-03-31";
    let c25 = |f: &Value| {
        f["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["tax"]["code"] == "25")
            .unwrap()["tax"]["amount"]
            .clone()
    };
    let list = api.ok("GET", LIST, None).await.to_string();
    assert!(!list.contains("C26TAA"), "{list}");
    assert_eq!(c25(&api.ok("GET", FORM, None).await), 0);
    api.ok("PUT", &doc, Some(buy("1", None))).await;
    assert!(
        api.ok("GET", LIST, None)
            .await
            .to_string()
            .contains("C26TAA")
    );
    assert_eq!(c25(&api.ok("GET", FORM, None).await), 7_200_000);

    let mut g = buy("2", Some("811"));
    g["doc_type"] = json!("domestic_stock");
    g["lines"] = json!([{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "vat_code": "10", "description": "", "vat_account": "811" }]);
    let (s, p) = api.preview("POST", BUY, g.clone()).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(sides(&p), ["156/331 1000000", "811/331 100000"]);
    api.ok("POST", BUY, Some(g.clone())).await;
    g["invoice"]["number"] = json!("3");
    g["lines"][0]["vat_account"] = json!("156");
    let (s, e) = api.call("POST", BUY, Some(g)).await;
    assert_eq!(s, 400, "{e}");
    assert!(
        e["message_vi"].as_str().unwrap().contains("Không khấu trừ"),
        "{e}"
    );

    let back = json!({ "kind": "purchase_return", "date": "2026-03-20", "partner": "NCC1", "settlement": "credit",
        "original_invoice": { "form_no": "1", "series": "C26TAA", "number": "1", "date": "2026-03-05" },
        "lines": [{ "description": "Trả", "amount": 1_000_000, "vat_code": "10", "account": "6427", "vat_account": "811" }] });
    let (s, p) = api.preview("POST", "/api/v1/trade/adjustments", back).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(sides(&p), ["331/6427 1000000", "331/811 100000"]);

    mode(&api, "account_class", "block").await;
    let (s, e) = api.call("POST", BUY, Some(buy("4", Some("6427")))).await;
    assert_eq!(s, 400, "{e}");
    assert!(
        e["message_vi"]
            .as_str()
            .unwrap()
            .contains("thường thuộc 133"),
        "{e}"
    );
}

#[tokio::test]
async fn import_vat_can_go_to_an_expense_account() {
    let api = api("cb_thue_nk").await;
    let b = |acct: Option<&str>| {
        json!({ "date": "2026-03-05", "partner": "NCC1", "settlement": "credit",
        "customs": { "form_no": "TKNK", "series": "TKNK", "number": "10620", "date": "2026-03-05" },
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "description": "", "import_vat_code": "10", "vat_account": acct }] })
    };
    let (s, p) = api.preview("POST", BUY, b(None)).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(sides(&p), ["156/331 1000000", "1331/33312 100000"]);
    let (s, p) = api.preview("POST", BUY, b(Some("6427"))).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(sides(&p), ["156/331 1000000", "6427/33312 100000"]);
    assert_eq!(notes(&p), [note("account_class", "warn", 1, "vat")]);
    api.ok("POST", BUY, Some(b(Some("6427")))).await;
}
