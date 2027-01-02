use crate::common::Api;
use serde_json::{Value, json};
use time::macros::date;
use vab_app::appsettings::AppSettingInput;
use vab_app::catalog_ext::ExtInput;
use vab_app::input::NewAccountInput;
use vab_app::pairs::*;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_domain::VoucherId;
use vab_domain::permission::{Action, Function};
use vab_testkit::*;

fn inv(number: &str) -> Option<TradeInvoice> {
    Some(TradeInvoice {
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: number.into(),
        date: date!(2026 - 03 - 05),
        kind: String::new(),
    })
}

fn goods(item: &str, qty: &str, amount: i64) -> TradeLine {
    TradeLine {
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: Some("10".into()),
        ..Default::default()
    }
}

fn service(account: Option<&str>, amount: i64) -> TradeLine {
    TradeLine {
        description: "Dịch vụ".into(),
        amount,
        vat_code: Some("10".into()),
        account: account.map(str::to_owned),
        ..Default::default()
    }
}

fn doc(partner: &str, number: &str, lines: Vec<TradeLine>) -> TradeInput {
    let v =
        json!({ "date": "2026-03-05", "partner": partner, "lines": [], "settlement": "credit" });
    let mut t: TradeInput = serde_json::from_value(v).unwrap();
    t.invoice = inv(number);
    t.lines = lines;
    t
}

async fn setup(env: &TestEnv) {
    let a = &env.admin;
    let w = NewWarehouseInput {
        code: "K1".into(),
        name: "Kho chính".into(),
    };
    env.db.stock().add_warehouse(a, &w).await.unwrap();
    for (code, inventory) in [("H1", "156"), ("VL", "152")] {
        let i = NewStockItemInput {
            code: code.into(),
            name: format!("Hàng {code}"),
            unit: "cái".into(),
            method: "moving_average".into(),
            inventory_account: inventory.into(),
            cogs_account: "632".into(),
        };
        env.db.stock().add_stock_item(a, &i).await.unwrap();
    }
    env.object("NCC1", "supplier").await;
    env.object("KH1", "customer").await;
    env.object("NV1", "employee").await;
}

async fn child(env: &TestEnv, parent: &str, code: &str) {
    let input = NewAccountInput {
        code: code.into(),
        name: format!("TK {code}"),
        parent: env.account(parent).await,
        policy_note: String::new(),
        move_balance: None,
    };
    env.db
        .catalog_ops()
        .add_account(&env.admin, &input)
        .await
        .expect(code);
}

async fn pairs_of(env: &TestEnv, id: &str) -> Vec<String> {
    let id = VoucherId::from_uuid(id.parse().unwrap());
    let codes: std::collections::HashMap<_, _> = env
        .db
        .catalog_ops()
        .list_accounts(&env.admin)
        .await
        .unwrap()
        .into_iter()
        .map(|a| (a.id, a.code))
        .collect();
    let d = env.db.get_voucher(&env.admin, id).await.unwrap();
    d.voucher
        .lines
        .iter()
        .map(|l| {
            format!(
                "{}/{} {}",
                codes[&l.debit_account],
                codes[&l.credit_account],
                l.amount.amount.get()
            )
        })
        .collect()
}

#[tokio::test]
async fn a_sub_account_of_331_and_131_still_books_the_partner() {
    let env = env().await;
    env.account_rules("block").await;
    setup(&env).await;
    child(&env, "331", "3311").await;
    child(&env, "131", "1311").await;
    let t = env.db.trade();
    let p = t
        .post_purchase(
            &env.admin,
            &doc("NCC1", "1", vec![goods("H1", "10", 1_000_000)]),
            None,
        )
        .await
        .expect("mua");
    assert_eq!(p.settlement_account, "3311");
    assert_eq!(
        pairs_of(&env, &p.voucher_id).await,
        ["156/3311 1000000", "1331/3311 100000"]
    );
    let s = t
        .post_sale(
            &env.admin,
            &doc("KH1", "2", vec![service(Some("511"), 500_000)]),
            None,
        )
        .await
        .expect("bán");
    assert_eq!(s.settlement_account, "1311");
    let rows = env
        .db
        .partner_balances(
            &env.admin,
            "331",
            date!(2026 - 01 - 01),
            date!(2026 - 03 - 31),
        )
        .await
        .unwrap();
    assert!(
        rows.rows.iter().any(|r| r.object_code == "NCC1"),
        "công nợ gắn nhà cung cấp"
    );

    child(&env, "331", "3312").await;
    let e = t
        .post_purchase(
            &env.admin,
            &doc("NCC1", "3", vec![goods("H1", "1", 100_000)]),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "account_ambiguous", "{}", e.message_vi);
    let mut d = doc("NCC1", "3", vec![goods("H1", "1", 100_000)]);
    d.settlement_account = Some("3312".into());
    let p = t
        .post_purchase(&env.admin, &d, None)
        .await
        .expect("chọn 3312");
    assert_eq!(p.settlement_account, "3312");
    env.db
        .appsettings()
        .set_app_setting(
            &env.admin,
            "default_accounts",
            &AppSettingInput {
                value: r#"{"payable":"3311"}"#.into(),
            },
        )
        .await
        .unwrap();
    let p = t
        .post_purchase(
            &env.admin,
            &doc("NCC1", "4", vec![goods("H1", "1", 100_000)]),
            None,
        )
        .await
        .expect("ngầm định");
    assert_eq!(p.settlement_account, "3311");
    env.verify_clean().await;
}

#[tokio::test]
async fn every_side_of_a_trade_document_can_be_chosen() {
    let env = env().await;
    env.account_rules("block").await;
    setup(&env).await;
    child(&env, "632", "6321").await;
    let t = env.db.trade();
    let mut l = goods("H1", "10", 1_000_000);
    l.stock_account = Some("153".into());
    l.vat_account = Some("1332".into());
    let mut d = doc("NCC1", "1", vec![l]);
    d.settlement_account = Some("141".into());
    d.settlement_object = Some("NV1".into());
    let p = t.post_purchase(&env.admin, &d, None).await.expect("mua");
    assert_eq!(
        pairs_of(&env, &p.voucher_id).await,
        ["153/141 1000000", "1332/141 100000"]
    );
    let mut b = doc("NCC1", "2", vec![goods("H1", "10", 1_000_000)]);
    b.date = date!(2026 - 03 - 06);
    t.post_purchase(&env.admin, &b, None)
        .await
        .expect("nhập 156");
    let mut l = goods("H1", "2", 400_000);
    l.account = Some("511".into());
    l.cogs_account = Some("6321".into());
    l.stock_account = Some("156".into());
    let mut d = doc("KH1", "3", vec![l]);
    d.date = date!(2026 - 03 - 07);
    t.post_sale(&env.admin, &d, None).await.expect("bán");
    let run = env
        .db
        .stock()
        .stock_costing_post(&env.admin, date!(2026 - 03 - 31))
        .await
        .expect("tính giá");
    assert_eq!(run.issues_costed, 1);
    let n = env.nets().await;
    assert_eq!(n.get("6321").copied(), Some(200_000));

    for (field, value) in [
        ("vat_account", "1111"),
        ("vat_account", "331"),
        ("cogs_account", "632"),
    ] {
        let mut l = goods("H1", "1", 100_000);
        match field {
            "vat_account" => l.vat_account = Some(value.into()),
            _ => l.cogs_account = Some(value.into()),
        }
        let e = t
            .post_purchase(&env.admin, &doc("NCC1", "9", vec![l]), None)
            .await;
        assert!(e.is_err(), "{field} {value}");
    }
    let mut d = doc("NCC1", "9", vec![goods("H1", "1", 100_000)]);
    for bad in ["511", "1331", "3331", "131", "112"] {
        d.settlement_account = Some(bad.into());
        assert!(
            t.post_purchase(&env.admin, &d, None).await.is_err(),
            "thanh toán {bad}"
        );
    }
    env.verify_clean().await;
}

#[tokio::test]
async fn a_sale_return_can_come_back_into_another_stock_account() {
    let env = env().await;
    setup(&env).await;
    let i: AdjustInput = serde_json::from_value(json!({
        "kind": "sale_return", "date": "2026-03-10", "partner": "KH1", "settlement": "credit",
        "original_invoice": { "form_no": "1", "series": "C26TAA", "number": "7", "date": "2026-03-05" },
        "invoice": { "form_no": "1", "series": "C26TKH", "number": "8", "date": "2026-03-10" },
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "1", "amount": 200_000, "vat_code": "10",
                    "cost": 100_000, "description": "", "stock_account": "155", "cogs_account": "632" }]
    }))
    .unwrap();
    let v = env
        .db
        .trade_adjust()
        .post_trade_adjust(&env.admin, &i, None)
        .await
        .expect("trả lại");
    assert_eq!(v.settlement_account, "131");
    let got = pairs_of(&env, &v.voucher_id).await;
    assert!(got.contains(&"155/632 100000".to_owned()), "{got:?}");
    env.verify_clean().await;
}

#[tokio::test]
async fn rules_warn_block_and_are_scanned() {
    let env = env().await;
    setup(&env).await;
    let t = env.db.trade();
    let p = env.db.pairs();
    let rules = p.pair_rules(&env.admin).await.unwrap();
    assert_eq!(
        rules
            .iter()
            .filter(|r| r.builtin && r.mode == "warn")
            .count(),
        5
    );
    assert!(
        rules
            .iter()
            .any(|r| r.kind == "account_missing" && r.mode == "ask")
    );
    let mut l = goods("VL", "10", 1_000_000);
    l.stock_account = Some("156".into());
    env.db
        .catalog_ext()
        .put_stock_ext(
            &env.admin,
            "item",
            "VL",
            &ExtInput {
                data: [("nature".to_owned(), "material".to_owned())].into(),
            },
        )
        .await
        .expect("tính chất");
    let d = doc("NCC1", "1", vec![l.clone()]);
    t.post_purchase(&env.admin, &d, None)
        .await
        .expect("cảnh báo không chặn");
    let scan = p
        .pair_scan(&env.admin, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .unwrap();
    let hit = scan
        .iter()
        .find(|f| !f.voucher_id.is_empty())
        .expect("dò thấy");
    assert_eq!(
        (hit.kind.as_str(), hit.item.as_str(), hit.debit.as_str()),
        ("stock_nature", "VL", "156")
    );

    let r = rules.iter().find(|r| r.kind == "stock_nature").unwrap();
    let block = |mode: &str| PairRuleInput {
        kind: r.kind.clone(),
        doc_type: String::new(),
        debit: String::new(),
        credit: String::new(),
        mode: mode.into(),
        message: r.message.clone(),
    };
    p.pair_rule_update(&env.admin, r.id, &block("block"))
        .await
        .unwrap();
    let e = t
        .post_purchase(&env.admin, &doc("NCC1", "2", vec![l.clone()]), None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "pair_blocked");
    let before = env.totals().await;
    let mut own = block("allow");
    own.doc_type = "purchase".into();
    let own = p.pair_rule_add(&env.admin, &own).await.unwrap();
    t.post_purchase(&env.admin, &doc("NCC1", "2", vec![l]), None)
        .await
        .expect("cho phép riêng");
    assert_ne!(before, env.totals().await);
    p.pair_rule_delete(&env.admin, own.id).await.unwrap();
    assert!(
        p.pair_rule_delete(&env.admin, r.id).await.is_err(),
        "quy tắc có sẵn không xóa"
    );

    let pair = PairRuleInput {
        kind: "pair".into(),
        doc_type: "voucher".into(),
        debit: "6422".into(),
        credit: "511".into(),
        mode: "block".into(),
        message: "Không ghi chi phí đối ứng doanh thu.".into(),
    };
    p.pair_rule_add(&env.admin, &pair).await.unwrap();
    assert_eq!(
        p.pair_rule_add(&env.admin, &pair).await.unwrap_err().code,
        "rule_exists"
    );
    let c = PairCheckInput {
        voucher_type: String::new(),
        doc_type: "voucher".into(),
        lines: vec![PairCheckLine {
            debit: "6422".into(),
            credit: "511".into(),
            amount: 1,
        }],
    };
    assert_eq!(p.pair_check(&env.admin, &c).await.unwrap().len(), 1);
    let v = voucher(
        "PKT",
        date!(2026 - 03 - 08),
        vec![line("6422", "511", 1_000)],
    );
    assert_eq!(
        env.db
            .save_and_post(&env.admin, &v, None)
            .await
            .unwrap_err()
            .code,
        "pair_blocked"
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn changing_a_default_account_needs_the_permission_and_is_logged() {
    let env = env().await;
    setup(&env).await;
    let t = env.db.trade();
    let all = Action::USE
        | Action::CREATE
        | Action::EDIT
        | Action::DELETE
        | Action::POST
        | Action::UNPOST;
    env.db
        .users()
        .set_role_grants(
            &env.admin,
            "KTTT",
            &[
                (Function::Trade, all),
                (Function::Stock, all),
                (Function::GeneralJournal, all),
                (Function::Reports, Action::USE),
            ],
        )
        .await
        .unwrap();
    let u = env.user("nhaplieu", &["KTTT"], true).await;
    let mut l = goods("H1", "10", 1_000_000);
    t.post_purchase(&u, &doc("NCC1", "1", vec![l.clone()]), None)
        .await
        .expect("tài khoản mặc định");
    l.stock_account = Some("153".into());
    let e = t
        .post_purchase(&u, &doc("NCC1", "2", vec![l.clone()]), None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "account_override", "{}", e.message_vi);
    assert!(
        e.message_vi.contains("153") && e.message_vi.contains("156"),
        "{}",
        e.message_vi
    );
    assert!(env.db.pairs().pair_rules(&u).await.is_ok() || !u.has(Function::Accounts, Action::USE));

    let v = t
        .post_purchase(
            &env.admin,
            &doc("NCC1", "2", vec![goods("H1", "10", 1_000_000)]),
            None,
        )
        .await
        .unwrap();
    let id = VoucherId::from_uuid(v.voucher_id.parse().unwrap());
    t.update_trade(&env.admin, id, &doc("NCC1", "2", vec![l]))
        .await
        .expect("sửa");
    let log = env
        .db
        .catalog_ops()
        .list_audit(&env.admin, 50)
        .await
        .unwrap();
    let row = log
        .iter()
        .find(|r| r.kind == "trade_edited")
        .expect("nhật ký");
    assert!(
        row.detail.contains("Trước: Nợ 156/Có 331") && row.detail.contains("Sau: Nợ 153/Có 331"),
        "{}",
        row.detail
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn the_preview_shows_what_would_be_posted_and_saves_nothing() {
    let api = Api::setup("no_co_preview").await;
    api.ok(
        "POST",
        "/api/v1/stock/warehouses",
        Some(json!({ "code": "K1", "name": "Kho" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/stock/items",
        Some(json!({ "code": "H1", "name": "Hàng", "unit": "cái", "method": "moving_average", "inventory_account": "156", "cogs_account": "632" })),
    )
    .await;
    for (code, kind) in [("NCC1", "supplier"), ("KH1", "customer")] {
        api.ok(
            "POST",
            "/api/v1/objects",
            Some(json!({ "code": code, "name": code, "kind": kind, "tax_code": "0100109106" })),
        )
        .await;
    }
    let buy = json!({ "date": "2026-03-05", "partner": "NCC1", "settlement": "credit",
        "invoice": { "form_no": "1", "series": "C26TAA", "number": "1", "date": "2026-03-05" },
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "vat_code": "10", "description": "" }] });
    let (s, p) = api
        .preview("POST", "/api/v1/trade/purchases", buy.clone())
        .await;
    assert_eq!(s, 200, "{p}");
    let side = |l: &Value| {
        format!(
            "{}/{} {}",
            l["debit"].as_str().unwrap(),
            l["credit"].as_str().unwrap(),
            l["amount"]
        )
    };
    let lines: Vec<String> = p["lines"].as_array().unwrap().iter().map(side).collect();
    assert_eq!(lines, ["156/331 1000000", "1331/331 100000"]);
    assert_eq!(p["lines"][0]["credit_object"], "NCC1 NCC1");
    let docs = api
        .ok(
            "GET",
            "/api/v1/trade/documents?from=2026-01-01&to=2026-12-31",
            None,
        )
        .await;
    assert!(docs.as_array().is_none_or(Vec::is_empty), "{docs}");
    let v = api.ok("POST", "/api/v1/trade/purchases", Some(buy)).await;
    assert_eq!(v["net_amount"], 1_000_000);

    let sale = json!({ "date": "2026-03-06", "partner": "KH1", "settlement": "credit",
        "invoice": { "form_no": "1", "series": "C26TBB", "number": "5", "date": "2026-03-06" },
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "2", "amount": 300_000, "vat_code": "10", "description": "", "account": "511" }] });
    let (s, p) = api.preview("POST", "/api/v1/trade/sales", sale).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(
        (&p["later"][0]["debit"], &p["later"][0]["credit"]),
        (&json!("632"), &json!("156"))
    );

    let (s, e) = api.preview("POST", "/api/v1/trade/purchases", json!({ "date": "2026-03-05", "partner": "KHONGCO", "settlement": "credit", "lines": [] })).await;
    assert_ne!(s, 200, "{e}");
    let (s, e) = api
        .preview(
            "POST",
            "/api/v1/stock/warehouses",
            json!({ "code": "K9", "name": "Kho 9" }),
        )
        .await;
    assert_eq!(
        (s.as_u16(), e["code"].as_str()),
        (400, Some("preview_unsupported"))
    );
    let w = api.ok("GET", "/api/v1/stock/warehouses", None).await;
    assert_eq!(w.as_array().unwrap().len(), 1);
    let r = api.ok("GET", "/api/v1/account-pairs/rules", None).await;
    assert_eq!(r.as_array().unwrap().len(), 6);
    api.ok(
        "GET",
        "/api/v1/account-pairs/scan?from=2026-01-01&to=2026-12-31",
        None,
    )
    .await;
}

#[tokio::test]
async fn costing_books_the_sub_accounts_of_154_and_155() {
    let env = env().await;
    env.account_rules("block").await;
    let a = &env.admin;
    let v = voucher(
        "PKT",
        date!(2026 - 01 - 10),
        vec![line("621", "111", 900_000)],
    );
    env.db.save_and_post(a, &v, None).await.unwrap();
    child(&env, "154", "1541").await;
    child(&env, "155", "1551").await;
    child(&env, "155", "1552").await;
    let mut i: vab_app::prodcost::ProdCostInput =
        serde_json::from_value(json!({ "month": "2026-01", "wip_close": 100_000, "outputs": [{ "code": "A", "qty": "8" }] })).unwrap();
    let e = env.db.prodcost().prodcost_preview(a, &i).await.unwrap_err();
    assert_eq!(e.code, "account_ambiguous");
    i.acct_finished = Some("1552".into());
    let r = env.db.prodcost().prodcost_post(a, &i).await.unwrap();
    assert_eq!(
        (r.acct_wip.as_str(), r.acct_finished.as_str(), r.finished),
        ("1541", "1552", 800_000)
    );
    let nets = env.nets().await;
    assert_eq!((nets["1541"], nets["1552"]), (100_000, 800_000));
}
