use super::common::{ADMIN, Api, PASSWORD};
use axum::http::StatusCode;
use serde_json::{Value, json};

const TR: i64 = 1_000_000;

async fn books(tag: &str) -> Api {
    let api = Api::setup(tag).await;
    partners(&api).await;
    api
}

async fn partners(api: &Api) {
    for (code, kind) in [("KH1", "customer"), ("NCC1", "supplier")] {
        api.ok(
            "POST",
            "/api/v1/objects",
            Some(json!({ "code": code, "name": code, "kind": kind, "tax_code": "0309876543" })),
        )
        .await;
    }
}

async fn april_books(tag: &str) -> Api {
    let mut api = Api::bare(tag);
    api.ok(
        "POST",
        "/api/v1/setup/data-files",
        Some(json!({
            "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
            "books_start_date": "2026-04-01", "fy_start_month": 4, "admin_username": ADMIN, "admin_password": PASSWORD
        })),
    )
    .await;
    api.login(ADMIN, PASSWORD).await;
    api
}

async fn trade(
    api: &Api,
    sale: bool,
    date: &str,
    no: &str,
    amount: i64,
    vat: &str,
    vat_account: Option<&str>,
) -> Value {
    api.ok(
        "POST",
        if sale { "/api/v1/trade/sales" } else { "/api/v1/trade/purchases" },
        Some(json!({
            "date": date, "partner": if sale { "KH1" } else { "NCC1" },
            "invoice": { "form_no": "1", "series": if sale { "C26TBB" } else { "C26TAA" }, "number": no, "date": date },
            "lines": [{
                "description": "Dịch vụ", "account": if sale { "511" } else { "6427" }, "amount": amount,
                "vat_code": vat, "vat_account": vat_account
            }]
        })),
    )
    .await
}

async fn sell(api: &Api, date: &str, no: &str, amount: i64) {
    trade(api, true, date, no, amount, "10", None).await;
}

async fn buy(api: &Api, date: &str, no: &str, amount: i64) {
    trade(api, false, date, no, amount, "10", None).await;
}

async fn offset(api: &Api, from: &str, to: &str) -> Value {
    api.ok(
        "POST",
        "/api/v1/vat/offset",
        Some(json!({ "from": from, "to": to })),
    )
    .await
}

fn trio(v: &Value) -> (i64, i64, i64) {
    let n = |k: &str| v[k].as_i64().unwrap();
    (n("amount"), n("payable_after"), n("carry_forward_after"))
}

async fn form_q(api: &Api, from: &str, to: &str, more: &str) -> Value {
    api.ok(
        "GET",
        &format!("/api/v1/reports/vat/return-01gtgt?from={from}&to={to}{more}"),
        None,
    )
    .await
}

async fn form(api: &Api, from: &str, to: &str) -> Value {
    form_q(api, from, to, "").await
}

fn cell<'a>(form: &'a Value, code: &str) -> &'a Value {
    form["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| [&r["value"], &r["tax"]])
        .find(|c| c["code"] == json!(code))
        .unwrap_or_else(|| panic!("không có [{code}]"))
}

fn amount(form: &Value, code: &str) -> i64 {
    cell(form, code)["amount"].as_i64().unwrap()
}

fn warned(form: &Value, part: &str) -> bool {
    form["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains(part))
}

fn message(v: &Value) -> String {
    v.to_string()
}

async fn account_id(api: &Api, code: &str) -> String {
    let v = api.ok("GET", "/api/v1/accounts", None).await;
    v.as_array()
        .unwrap()
        .iter()
        .find(|a| a["code"] == json!(code))
        .unwrap_or_else(|| panic!("không có TK {code}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn child(api: &Api, parent: &str, code: &str) {
    let parent = account_id(api, parent).await;
    api.ok(
        "POST",
        "/api/v1/accounts",
        Some(json!({ "code": code, "name": code, "parent": parent })),
    )
    .await;
}

async fn post(api: &Api, ty: &str, date: &str, lines: Vec<Value>) -> (StatusCode, Value) {
    api.json(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(json!({
            "voucher_type": ty, "voucher_date": date, "posting_date": date, "memo": "Thử", "lines": lines
        })),
    )
    .await
}

fn line(debit: &str, credit: &str, amount: i64) -> Value {
    json!({ "debit_code": debit, "credit_code": credit, "amount": amount, "memo": "" })
}

#[tokio::test]
async fn gl_004_input_vat_never_eats_the_unpaid_tax_of_an_earlier_period() {
    let api = books("pgv17-gl004").await;
    sell(&api, "2026-01-10", "1", 1_000 * TR).await;
    let jan = offset(&api, "2026-01-01", "2026-01-31").await;
    assert_eq!(trio(&jan), (0, 100 * TR, 0));
    buy(&api, "2026-02-10", "101", 500 * TR).await;
    let feb = offset(&api, "2026-02-01", "2026-02-28").await;
    assert_eq!(trio(&feb), (0, 100 * TR, 50 * TR));
    assert_eq!(feb["id"], json!(0));
    let f = form(&api, "2026-02-01", "2026-02-28").await;
    assert_eq!((amount(&f, "40"), amount(&f, "43")), (0, 50 * TR));

    sell(&api, "2026-03-10", "2", 300 * TR).await;
    let mar = offset(&api, "2026-03-01", "2026-03-31").await;
    assert_eq!(trio(&mar), (30 * TR, 100 * TR, 20 * TR));
    let f = form(&api, "2026-03-01", "2026-03-31").await;
    assert_eq!((amount(&f, "22"), amount(&f, "43")), (50 * TR, 20 * TR));
    let apr = form(&api, "2026-04-01", "2026-04-30").await;
    assert_eq!(amount(&apr, "22"), 20 * TR);
    assert!(!warned(&apr, "133"), "sổ cái và tờ khai cùng số: {apr}");
}

#[tokio::test]
async fn gl_004_a_tax_payment_is_not_a_drop_in_output_vat() {
    let api = books("pgv17-gl004b").await;
    let (s, v) = post(
        &api,
        "PKT",
        "2026-01-02",
        vec![line("112", "4118", 5_000 * TR)],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    sell(&api, "2026-01-10", "1", 1_000 * TR).await;
    let (s, v) = post(
        &api,
        "PKT",
        "2026-02-15",
        vec![line("33311", "112", 120 * TR)],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    sell(&api, "2026-02-20", "2", 800 * TR).await;
    buy(&api, "2026-02-21", "101", 500 * TR).await;
    let feb = offset(&api, "2026-02-01", "2026-02-28").await;
    assert_eq!(trio(&feb), (50 * TR, 10 * TR, 0));
}

#[tokio::test]
async fn gl_004_an_earlier_offset_inside_the_range_is_deducted() {
    let api = books("pgv17-gl004c").await;
    buy(&api, "2026-01-05", "101", 1_000 * TR).await;
    sell(&api, "2026-01-20", "1", 800 * TR).await;
    assert_eq!(
        trio(&offset(&api, "2026-01-01", "2026-01-31").await),
        (80 * TR, 0, 20 * TR)
    );
    sell(&api, "2026-03-10", "2", 100 * TR).await;
    buy(&api, "2026-03-11", "102", 400 * TR).await;
    assert_eq!(
        trio(&offset(&api, "2026-01-01", "2026-03-31").await),
        (10 * TR, 0, 50 * TR)
    );
}

#[tokio::test]
async fn rep_006_the_offset_uses_the_child_accounts() {
    let api = books("pgv17-rep006").await;
    for (p, c) in [
        ("1331", "13311"),
        ("1331", "13312"),
        ("33311", "333111"),
        ("33311", "333112"),
    ] {
        child(&api, p, c).await;
    }
    trade(
        &api,
        false,
        "2026-01-05",
        "101",
        600 * TR,
        "10",
        Some("13311"),
    )
    .await;
    trade(
        &api,
        false,
        "2026-01-06",
        "102",
        300 * TR,
        "10",
        Some("13312"),
    )
    .await;
    for (n, base, acct) in [("1", 500 * TR, "333111"), ("2", 700 * TR, "333112")] {
        let d = "2026-01-10";
        let mut vat = vat_line(base / 10);
        vat["credit_code"] = json!(acct);
        let (s, v) = post(&api, "PKT", d, vec![goods(base, "10", invoice(n, d)), vat]).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let o = offset(&api, "2026-01-01", "2026-01-31").await;
    assert_eq!(trio(&o), (90 * TR, 30 * TR, 0));
    let tb = api
        .ok(
            "GET",
            "/api/v1/reports/trial-balance?from=2026-01-01&to=2026-01-31",
            None,
        )
        .await;
    let text = tb.to_string();
    assert!(text.contains("333112"), "{text}");
    let s = api
        .ok(
            "GET",
            "/api/v1/reports/vat/summary?from=2026-01-01&to=2026-01-31",
            None,
        )
        .await;
    assert_eq!(
        (
            &s["ledger_payable"],
            &s["ledger_deductible"],
            &s["offset_in_period"]
        ),
        (&json!(30 * TR), &json!(0), &json!(90 * TR))
    );
}

#[tokio::test]
async fn rep_006_nothing_to_offset_gives_the_reason() {
    let api = books("pgv17-rep006b").await;
    let reason = |v: &Value| v["reason"].as_str().unwrap_or_default().to_owned();
    buy(&api, "2026-01-05", "101", 100 * TR).await;
    let o = offset(&api, "2026-01-01", "2026-01-31").await;
    assert!(reason(&o).contains("thuế GTGT đầu ra"), "{o}");
    let api = books("pgv17-rep006c").await;
    sell(&api, "2026-01-05", "1", 100 * TR).await;
    let o = offset(&api, "2026-01-01", "2026-01-31").await;
    assert!(reason(&o).contains("133"), "{o}");
}

#[tokio::test]
async fn gl_017_the_tax_year_follows_the_fiscal_year() {
    let api = april_books("pgv17-gl017").await;
    let (s, v) = post(
        &api,
        "PKT",
        "2026-05-10",
        vec![line("111", "511", 100 * TR)],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = post(
        &api,
        "PKT",
        "2027-02-10",
        vec![line("6427", "111", 30 * TR)],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let mut got = Vec::new();
    for p in ["Q1", "Q2", "Q3", "Q4", "Y"] {
        let r = api
            .ok(
                "POST",
                "/api/v1/cit/preview",
                Some(json!({ "year": 2026, "period": p })),
            )
            .await;
        got.push((
            r["from"].as_str().unwrap().to_owned(),
            r["to"].as_str().unwrap().to_owned(),
            r["accounting_profit"].as_i64().unwrap(),
        ));
    }
    let want = [
        ("2026-06-30", 100 * TR),
        ("2026-09-30", 100 * TR),
        ("2026-12-31", 100 * TR),
        ("2027-03-31", 70 * TR),
        ("2027-03-31", 70 * TR),
    ]
    .map(|(to, p)| ("2026-04-01".to_owned(), to.to_owned(), p));
    assert_eq!(got, want);

    api.ok(
        "POST",
        "/api/v1/cit/adjustments",
        Some(json!({ "date": "2027-02-15", "direction": "add", "amount": TR, "reason": "Tiền phạt" })),
    )
    .await;
    for (year, n) in [(2026, 1), (2027, 0)] {
        let l = api
            .ok("GET", &format!("/api/v1/cit/adjustments?year={year}"), None)
            .await;
        assert_eq!(l.as_array().unwrap().len(), n, "{year}: {l}");
    }
}

#[tokio::test]
async fn gl_017_the_annual_return_refuses_a_shifted_year() {
    let api = april_books("pgv17-gl017b").await;
    let (s, v) = api
        .json("GET", "/api/v1/cit/return-03tndn?year=2026", None)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(message(&v).contains("tháng 4"), "{v}");
}

#[tokio::test]
async fn rep_004_a_manual_closing_entry_leaves_the_taxable_profit() {
    let api = books("pgv17-rep004").await;
    for (d, c, n) in [
        ("111", "511", 100 * TR),
        ("6427", "111", 40 * TR),
        ("511", "911", 100 * TR),
        ("911", "6427", 40 * TR),
    ] {
        let (s, v) = post(&api, "PKT", "2026-01-31", vec![line(d, c, n)]).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let r = api
        .ok(
            "POST",
            "/api/v1/cit/preview",
            Some(json!({ "year": 2026, "period": "Q1" })),
        )
        .await;
    assert_eq!(r["accounting_profit"], json!(60 * TR), "{r}");
}

#[tokio::test]
async fn rep_007_the_first_period_brings_the_opening_133_forward() {
    let api = books("pgv17-rep007").await;
    let (a, b) = (
        account_id(&api, "1331").await,
        account_id(&api, "4118").await,
    );
    api.ok(
        "POST",
        "/api/v1/opening",
        Some(json!({ "lines": [
            { "account": a, "side": "D", "amount": 5 * TR }, { "account": b, "side": "C", "amount": 5 * TR }
        ], "replace": "all", "reason": "x" })),
    )
    .await;
    sell(&api, "2026-01-10", "1", 80 * TR).await;
    let s = api
        .ok(
            "GET",
            "/api/v1/reports/vat/summary?from=2026-01-01&to=2026-01-31",
            None,
        )
        .await;
    assert_eq!(
        (&s["carried_in"], &s["deductible"], &s["payable"]),
        (&json!(5 * TR), &json!(5 * TR), &json!(3 * TR))
    );
    let f = form(&api, "2026-01-01", "2026-01-31").await;
    assert_eq!((amount(&f, "22"), amount(&f, "40")), (5 * TR, 3 * TR));
}

#[tokio::test]
async fn rep_008_the_xml_only_holds_coded_cells() {
    let api = books("pgv17-rep008").await;
    trade(&api, true, "2026-01-10", "1", 10 * TR, "8", None).await;
    let (s, b, _) = api
        .bytes(
            "GET",
            "/api/v1/reports/tax-xml/gtgt01?from=2026-01-01&to=2026-01-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let x = String::from_utf8(b).unwrap();
    assert!(!x.contains("<ct>"), "{x}");
    assert!(x.contains("<ct32>10000000</ct32>") && x.contains("<ct33>800000</ct33>"));
}

fn goods(n: i64, code: &str, invoice: Value) -> Value {
    json!({ "debit_code": "111", "credit_code": "511", "amount": n, "memo": "",
        "tax": { "group": "1", "role": "goods", "vat_code": code, "invoice": invoice } })
}

fn vat_line(n: i64) -> Value {
    json!({ "debit_code": "111", "credit_code": "33311", "amount": n, "memo": "",
        "tax": { "group": "1", "role": "vat", "manual": true } })
}

fn invoice(no: &str, date: &str) -> Value {
    json!({ "direction": "output", "kind": "gtgt", "form_no": "1", "series": "C26TBB", "number": no, "date": date,
        "party_name": "Khách", "party_tax_code": "0309876543" })
}

#[tokio::test]
async fn rep_015_a_tax_group_is_one_invoice_at_one_rate() {
    let api = books("pgv17-rep015").await;
    let d = "2026-01-10";
    let with = |k: &str, v: &str| {
        let mut i = invoice("1", d);
        i[k] = json!(v);
        i
    };
    for (second, what) in [
        (goods(TR, "8", invoice("1", d)), "thuế suất"),
        (goods(TR, "10", invoice("2", d)), "số hóa đơn"),
        (goods(TR, "10", with("series", "C26TCC")), "ký hiệu"),
        (goods(TR, "10", with("form_no", "2")), "mẫu số"),
        (
            goods(TR, "10", with("party_tax_code", "0101234567")),
            "mã số thuế",
        ),
    ] {
        let (s, v) = post(
            &api,
            "PKT",
            d,
            vec![goods(TR, "10", invoice("1", d)), second, vat_line(200_000)],
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{what}: {v}");
        let m = message(&v);
        assert!(m.contains("dòng 2") && m.contains(what), "{what}: {m}");
    }
    let (s, v) = post(
        &api,
        "PKT",
        d,
        vec![
            goods(TR, "10", invoice("1", d)),
            goods(2 * TR, "10", invoice("1", d)),
            vat_line(300_000),
        ],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let l = api
        .ok(
            "GET",
            "/api/v1/reports/vat/invoices?direction=output&from=2026-01-01&to=2026-01-31",
            None,
        )
        .await;
    assert_eq!(
        (&l["total_base"], &l["total_vat"], &l["difference"]),
        (&json!(3 * TR), &json!(300_000), &json!(0))
    );
}

async fn last_quarter(api: &Api) {
    buy(api, "2026-10-05", "101", TR).await;
    sell(api, "2026-11-05", "1", 1_500_000).await;
    buy(api, "2026-12-05", "102", 800_000).await;
}

#[tokio::test]
async fn rep_016_the_chain_follows_the_filing_period_of_each_year() {
    let api = books("pgv17-rep016").await;
    last_quarter(&api).await;
    assert_eq!(
        amount(&form(&api, "2026-12-01", "2026-12-31").await, "43"),
        80_000
    );
    assert_eq!(
        amount(&form(&api, "2027-01-01", "2027-03-31").await, "22"),
        80_000
    );
    assert_eq!(
        amount(&form(&api, "2027-01-01", "2027-01-31").await, "22"),
        80_000
    );
}

async fn save_return(api: &Api, from: &str, to: &str, manual: Value) -> i64 {
    api.ok(
        "POST",
        "/api/v1/tax-returns",
        Some(json!({ "kind": "gtgt01", "from": from, "to": to, "manual": manual, "note": "" })),
    )
    .await["id"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn rep_016_the_filed_return_decides_the_amount_carried_in() {
    let api = books("pgv17-rep016b").await;
    last_quarter(&api).await;
    let id = save_return(&api, "2026-12-01", "2026-12-31", json!({ "38": 5_000 })).await;
    let q = form(&api, "2027-01-01", "2027-03-31").await;
    assert_eq!(amount(&q, "22"), 85_000);
    api.ok(
        "POST",
        &format!("/api/v1/tax-returns/{id}/file"),
        Some(json!({ "filed_date": "2027-01-15" })),
    )
    .await;
    let before = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await["snapshot"]
        .clone();
    buy(&api, "2026-12-20", "103", 200_000).await;
    let q = form(&api, "2027-01-01", "2027-03-31").await;
    assert_eq!(amount(&q, "22"), 85_000);
    assert!(warned(&q, "[22]"), "số khác sổ cái phải có cảnh báo: {q}");
    buy(&api, "2027-01-10", "104", 100_000).await;
    let feb = form(&api, "2027-02-01", "2027-02-28").await;
    assert_eq!(amount(&feb, "22"), 95_000);
    let after = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await["snapshot"]
        .clone();
    assert_eq!(before, after, "không đổi tờ khai đã lưu");
}

#[tokio::test]
async fn rep_022_exempt_purchases_are_part_of_23() {
    let api = books("pgv17-rep022").await;
    buy(&api, "2026-01-05", "101", 10 * TR).await;
    let old = form(&api, "2026-01-01", "2026-01-31").await;
    trade(&api, false, "2026-01-06", "102", 7 * TR, "KCT", None).await;
    let f = form(&api, "2026-01-01", "2026-01-31").await;
    assert_eq!(amount(&f, "23"), 17 * TR);
    for code in ["24", "25", "36", "40", "43"] {
        assert_eq!(amount(&f, code), amount(&old, code), "[{code}]");
    }
    assert!(!warned(&f, "không đưa vào [23]"), "{f}");
}

#[tokio::test]
async fn trade_026_an_expired_rate_on_a_voucher_is_a_warning() {
    let api = books("pgv17-trade026").await;
    let d = "2027-01-05";
    let (s, v) = post(
        &api,
        "PKT",
        d,
        vec![goods(TR, "8", invoice("1", d)), vat_line(80_000)],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        v["warnings"].to_string().contains("vat_rate_expired"),
        "{v}"
    );
    let id = v["voucher"]["id"].as_str().unwrap().to_owned();
    let again = api.ok("GET", &format!("/api/v1/vouchers/{id}"), None).await;
    let w = again["warnings"].to_string();
    assert!(
        w.contains("vat_rate_expired") && w.contains("31/12/2026") && w.contains("căn cứ pháp lý"),
        "{w}"
    );
    let (s, v) = post(
        &api,
        "PKT",
        d,
        vec![goods(TR, "7", invoice("2", d)), vat_line(70_000)],
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
    let (s, v) = post(
        &api,
        "PKT",
        d,
        vec![goods(TR, "8", invoice("3", "2026-12-31")), vat_line(80_000)],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        !v["warnings"].to_string().contains("vat_rate_expired"),
        "{v}"
    );
}

use time::macros::date;
use vab_app::trade::{TradeInput, TradeInvoice, TradeLine};
use vab_reports::gtgt01::{Gtgt01Form, build, build_with};
use vab_reports::qtt05::{Edit, EditOp};
use vab_reports::vat::{InvoiceList, invoice_list_with, summary_with};
use vab_testkit::{TestEnv, env_with};

const JAN: (time::Date, time::Date) = (date!(2026 - 01 - 01), date!(2026 - 01 - 31));

async fn january() -> TestEnv {
    let env = env_with(false).await;
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    let d = date!(2026 - 01 - 10);
    for (sale, no, amount) in [
        (false, "101", 10 * TR),
        (false, "102", 4 * TR),
        (true, "1", 20 * TR),
    ] {
        let line: TradeLine = serde_json::from_value(json!({
            "description": "Dịch vụ", "account": if sale { "511" } else { "6427" }, "amount": amount, "vat_code": "10"
        }))
        .unwrap();
        let input = TradeInput {
            invoice: Some(TradeInvoice {
                form_no: "1".into(),
                series: if sale { "C26TBB" } else { "C26TAA" }.into(),
                number: no.into(),
                date: d,
                kind: String::new(),
            }),
            ..TradeInput::new(d, if sale { "KH1" } else { "NCC1" }.into(), vec![line])
        };
        let t = env.db.trade();
        if sale {
            t.post_sale(&env.admin, &input, None).await.unwrap();
        } else {
            t.post_purchase(&env.admin, &input, None).await.unwrap();
        }
    }
    env
}

fn edit(sheet: &str, key: &str, op: EditOp, code: &str, value: &str) -> Edit {
    Edit {
        sheet: sheet.into(),
        row_key: key.into(),
        code: code.into(),
        op,
        value: value.into(),
    }
}

async fn purchases(env: &TestEnv, edits: &[Edit]) -> InvoiceList {
    invoice_list_with(&env.db, "input", JAN.0, JAN.1, edits)
        .await
        .unwrap()
}

async fn edited(env: &TestEnv, edits: &[Edit]) -> Gtgt01Form {
    build_with(&env.db, JAN.0, JAN.1, edits).await.unwrap()
}

fn values(f: &Gtgt01Form, codes: &[&str]) -> Vec<i64> {
    codes.iter().map(|c| f.amount(c).unwrap()).collect()
}

fn says(warnings: &[String], part: &str) -> bool {
    warnings.iter().any(|w| w.contains(part))
}

#[tokio::test]
async fn req_001_the_return_follows_the_edited_invoice_list() {
    let env = january().await;
    let nets = env.nets().await;
    let list = purchases(&env, &[]).await;
    assert_eq!((list.total_base, list.total_vat), (14 * TR, 1_400_000));
    assert!(list.original.is_empty() && list.removed.is_empty() && list.warnings.is_empty());
    let key = |no: &str| {
        list.rows
            .iter()
            .find(|r| r.number == no)
            .unwrap()
            .key
            .clone()
    };
    let (k1, k2) = (key("101"), key("102"));
    assert_ne!(k1, k2);
    let edits = [
        edit("input", &k1, EditOp::Set, "vat", "900000"),
        edit("input", &k2, EditOp::Remove, "", ""),
        edit("input", "tay-1", EditOp::Add, "base", "3000000"),
        edit("input", "tay-1", EditOp::Set, "vat", "150000"),
        edit("input", "tay-1", EditOp::Set, "vat_code", "5"),
        edit("input", "tay-1", EditOp::Set, "number", "999"),
        edit("input", "khong-co", EditOp::Set, "vat", "1"),
    ];
    let l = purchases(&env, &edits).await;
    assert_eq!(
        (l.total_base, l.total_vat, l.source_base, l.source_vat),
        (13 * TR, 1_050_000, 14 * TR, 1_400_000)
    );
    assert_eq!(l.original[&k1]["vat"], "1000000");
    assert_eq!(l.removed.len(), 1);
    assert_eq!(l.removed[0].number, "102");
    assert!(l.rows.iter().any(|r| r.added && r.number == "999"));
    assert_eq!(l.ledger_vat, 1_400_000);
    assert_eq!(l.difference, 1_050_000 - 1_400_000);
    assert!(says(&l.warnings, "3 dòng") && says(&l.warnings, "không còn dòng"));

    let s = summary_with(&env.db, JAN.0, JAN.1, &edits).await.unwrap();
    assert_eq!((s.input_base, s.input_vat), (13 * TR, 1_050_000));
    assert_eq!(s.source_rows.len(), 1);
    let f = edited(&env, &edits).await;
    assert_eq!(
        values(&f, &["23", "24", "25", "40"]),
        [13 * TR, 1_050_000, 1_050_000, 950_000]
    );
    assert_eq!(
        [f.base["23"], f.base["24"], f.base["40"]],
        [14 * TR, 1_400_000, 600_000]
    );
    let plain = build(&env.db, JAN.0, JAN.1, &Default::default())
        .await
        .unwrap();
    let none = edited(&env, &[]).await;
    assert_eq!(
        none.cells()
            .map(|c| (&c.code, c.amount))
            .collect::<Vec<_>>(),
        plain
            .cells()
            .map(|c| (&c.code, c.amount))
            .collect::<Vec<_>>()
    );
    assert_eq!(env.nets().await, nets, "sổ cái không đổi");
    let e = invoice_list_with(
        &env.db,
        "input",
        JAN.0,
        JAN.1,
        &[edit("input", &k1, EditOp::Set, "vat", "x")],
    )
    .await
    .unwrap_err();
    assert!(e.message_vi.contains("vat"), "{}", e.message_vi);
}

#[tokio::test]
async fn req_001_every_code_takes_an_edit_and_totals_follow() {
    let env = january().await;
    let f = edited(&env, &[Edit::cell("33", 2_500_000)]).await;
    assert_eq!(
        values(&f, &["28", "35", "36", "40"]),
        [2_500_000, 2_500_000, 1_100_000, 1_100_000]
    );
    assert_eq!((f.base["33"], f.base["40"]), (2_000_000, 600_000));
    assert!(says(&f.warnings, "do người lập sửa"));
    let f = edited(
        &env,
        &[Edit::cell("33", 2_500_000), Edit::cell("40", 700_000)],
    )
    .await;
    assert_eq!(values(&f, &["40a", "40"]), [1_100_000, 700_000]);
    assert!(says(
        &f.warnings,
        "[40] đang là 700.000, theo công thức là 1.100.000"
    ));
    let codes: Vec<String> = f.cells().map(|c| c.code.clone()).collect();
    for code in codes {
        let f = edited(&env, &[Edit::cell(&code, 7)]).await;
        let c = f.cells().find(|c| c.code == code).unwrap();
        assert_eq!(
            (c.amount, c.overridden, c.editable),
            (7, true, true),
            "[{code}]"
        );
    }
}

#[tokio::test]
async fn req_002_the_decision_of_the_accountant_sets_25() {
    let env = january().await;
    let list = purchases(&env, &[]).await;
    assert_eq!(list.deductible_vat, 1_400_000);
    let k = &list.rows.iter().find(|r| r.number == "101").unwrap().key;
    let set = |code: &str, value: &str| edit("input", k, EditOp::Set, code, value);

    let no = [set("decision", "no"), set("looked_up", "1")];
    let l = purchases(&env, &no).await;
    let d = l
        .rows
        .iter()
        .find(|r| &r.key == k)
        .unwrap()
        .deduction
        .clone();
    let d = d.unwrap();
    assert_eq!((d.decision.as_str(), d.looked_up), ("no", Some(true)));
    assert_eq!((l.total_vat, l.deductible_vat), (1_400_000, 400_000));
    let f = edited(&env, &no).await;
    assert_eq!(
        values(&f, &["23", "24", "25", "40"]),
        [14 * TR, 1_400_000, 400_000, 1_600_000]
    );
    assert_eq!(f.base["25"], 1_400_000);
    assert!(says(&f.warnings, "Không được khấu trừ 1.000.000"));
    let s = summary_with(&env.db, JAN.0, JAN.1, &no).await.unwrap();
    assert_eq!(
        (s.input_vat, s.deductible, s.payable),
        (1_400_000, 400_000, 1_600_000)
    );

    let yes = [set("decision", "yes"), set("non_cash", "0")];
    let l = purchases(&env, &yes).await;
    assert!(says(&l.warnings, "không dùng tiền mặt"), "{:?}", l.warnings);
    assert_eq!(l.deductible_vat, 1_400_000);
    let later = [
        set("decision", "yes"),
        set("non_cash", "0"),
        set("deferred_contract", "1"),
        set("deferred_due", "0"),
    ];
    assert!(purchases(&env, &later).await.warnings.is_empty());
    let k2 = &list.rows.iter().find(|r| r.number == "102").unwrap().key;
    let small = [
        edit("input", k2, EditOp::Set, "decision", "yes"),
        edit("input", k2, EditOp::Set, "non_cash", "0"),
    ];
    assert!(purchases(&env, &small).await.warnings.is_empty());
}
