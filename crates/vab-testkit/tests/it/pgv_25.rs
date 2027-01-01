use super::common::{Api, PASSWORD};
use axum::http::StatusCode;
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use serde_json::{Value, json};
use std::io::Cursor;

const TR: i64 = 1_000_000;
const JUL: (&str, &str) = ("2026-07-01", "2026-07-31");
const OVERRIDES: &str = "/api/v1/tax-overrides";

async fn july(tag: &str) -> Api {
    let api = Api::setup(tag).await;
    for (code, kind) in [("KH1", "customer"), ("NCC1", "supplier")] {
        api.ok(
            "POST",
            "/api/v1/objects",
            Some(json!({ "code": code, "name": code, "kind": kind, "tax_code": "0309876543" })),
        )
        .await;
    }
    sell(&api, "2026-07-05", "201", 10 * TR).await;
    trade(&api, false, "2026-07-10", "101", 5 * TR).await;
    api
}

async fn trade(api: &Api, sale: bool, date: &str, no: &str, amount: i64) {
    api.ok(
        "POST",
        if sale { "/api/v1/trade/sales" } else { "/api/v1/trade/purchases" },
        Some(json!({
            "date": date, "partner": if sale { "KH1" } else { "NCC1" },
            "invoice": { "form_no": "1", "series": if sale { "C26TBB" } else { "C26TAA" }, "number": no, "date": date },
            "lines": [{ "description": "Dịch vụ", "account": if sale { "511" } else { "6427" }, "amount": amount,
                        "vat_code": "10" }]
        })),
    )
    .await;
}

async fn sell(api: &Api, date: &str, no: &str, amount: i64) {
    trade(api, true, date, no, amount).await;
}

fn change(sheet: &str, row_key: &str, code: &str, op: &str, value: &str) -> Value {
    json!({ "sheet": sheet, "row_key": row_key, "code": code, "op": op, "value": value })
}

fn cell_set(code: &str, value: i64) -> Value {
    change("", "", code, "set", &value.to_string())
}

fn body(kind: &str, from: &str, to: &str, changes: &[Value]) -> Value {
    json!({ "kind": kind, "from": from, "to": to, "changes": changes })
}

async fn edit(api: &Api, kind: &str, from: &str, to: &str, changes: &[Value]) -> Value {
    api.ok("POST", OVERRIDES, Some(body(kind, from, to, changes)))
        .await
}

async fn edit_jul(api: &Api, changes: &[Value]) -> Value {
    edit(api, "gtgt01", JUL.0, JUL.1, changes).await
}

async fn gtgt(api: &Api, from: &str, to: &str) -> Value {
    api.ok(
        "GET",
        &format!("/api/v1/reports/vat/return-01gtgt?from={from}&to={to}"),
        None,
    )
    .await
}

async fn purchases(api: &Api) -> Value {
    api.ok(
        "GET",
        &format!(
            "/api/v1/reports/vat/invoices?direction=input&from={}&to={}",
            JUL.0, JUL.1
        ),
        None,
    )
    .await
}

fn cell<'a>(form: &'a Value, code: &str) -> &'a Value {
    form["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| [&r["value"], &r["tax"], &r["cell"]])
        .find(|c| c["code"] == json!(code))
        .unwrap_or_else(|| panic!("không có [{code}]"))
}

fn amount(form: &Value, code: &str) -> i64 {
    cell(form, code)["amount"].as_i64().unwrap()
}

fn warned(v: &Value, part: &str) -> bool {
    v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains(part))
}

async fn file_bytes(api: &Api, path: &str) -> Vec<u8> {
    let (s, bytes, _) = api.bytes("GET", path, None).await;
    assert_eq!(
        s,
        StatusCode::OK,
        "{path}: {}",
        String::from_utf8_lossy(&bytes)
    );
    bytes
}

fn excel_amount(bytes: Vec<u8>, sheet: &str, code: &str) -> i64 {
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    let range = wb.worksheet_range(sheet).unwrap();
    let tag = format!("[{code}]");
    for row in range.rows() {
        if let Some(i) = row
            .iter()
            .position(|c| matches!(c, Data::String(s) if *s == tag))
        {
            return match &row[i + 1] {
                Data::Float(f) => *f as i64,
                Data::Int(n) => *n,
                other => panic!("{tag}: {other:?}"),
            };
        }
    }
    panic!("không thấy {tag} trên {sheet}")
}

fn excel_has(bytes: Vec<u8>, sheet: &str, part: &str) -> bool {
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    let range = wb.worksheet_range(sheet).unwrap();
    range
        .rows()
        .flatten()
        .any(|c| matches!(c, Data::String(s) if s.contains(part)))
}

#[tokio::test]
async fn req_001_screen_excel_xml_and_saved_draft_show_the_same_edited_number() {
    let api = july("pgv25-same").await;
    let out = edit_jul(&api, &[cell_set("33", 1_200_000)]).await;
    assert_eq!(out["edits"].as_array().unwrap().len(), 1);
    assert_eq!(out["edits"][0]["user"], "admin");

    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!(
        (amount(&f, "33"), amount(&f, "35"), amount(&f, "40")),
        (1_200_000, 1_200_000, 700_000)
    );
    assert_eq!(cell(&f, "33")["overridden"], true);
    assert_eq!(f["base"]["33"], 1_000_000);
    assert_eq!(f["base"]["40"], 500_000);

    let range = format!("from={}&to={}", JUL.0, JUL.1);
    let xlsx = file_bytes(&api, &format!("/api/v1/reports/export/gtgt01?{range}")).await;
    assert_eq!(excel_amount(xlsx.clone(), "01-GTGT", "33"), 1_200_000);
    assert_eq!(excel_amount(xlsx.clone(), "01-GTGT", "40"), 700_000);
    assert!(excel_has(xlsx, "01-GTGT", "người lập chịu trách nhiệm"));

    let xml = String::from_utf8(
        file_bytes(&api, &format!("/api/v1/reports/tax-xml/gtgt01?{range}")).await,
    )
    .unwrap();
    assert!(
        xml.contains("<ct33>1200000</ct33>") && xml.contains("<ct40>700000</ct40>"),
        "{xml}"
    );

    let saved = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(json!({ "kind": "gtgt01", "from": JUL.0, "to": JUL.1 })),
        )
        .await;
    assert_eq!(saved["headline_amount"], 700_000);
    assert_eq!(saved["manual"], json!({ "33": 1_200_000 }));
    assert_eq!(amount(&gtgt(&api, JUL.0, JUL.1).await, "33"), 1_200_000);
    let got = api
        .ok("GET", &format!("/api/v1/tax-returns/{}", saved["id"]), None)
        .await;
    assert!(
        got["changes"].as_array().unwrap().is_empty(),
        "{}",
        got["changes"]
    );
}

#[tokio::test]
async fn req_001_new_vouchers_move_the_source_number_not_the_edit_and_reset_returns_it() {
    let api = july("pgv25-reset").await;
    edit_jul(&api, &[cell_set("33", 1_200_000)]).await;
    sell(&api, "2026-07-20", "202", 2 * TR).await;
    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!(amount(&f, "33"), 1_200_000);
    assert_eq!(f["base"]["33"], 1_200_000);
    sell(&api, "2026-07-21", "203", TR).await;
    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!(
        (amount(&f, "33"), f["base"]["33"].as_i64()),
        (1_200_000, Some(1_300_000))
    );
    assert!(warned(&f, "do người lập sửa"), "{f}");

    edit_jul(&api, &[change("", "", "33", "reset", "")]).await;
    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!(
        (amount(&f, "33"), cell(&f, "33")["overridden"].as_bool()),
        (1_300_000, Some(false))
    );
}

#[tokio::test]
async fn req_001_an_edited_total_keeps_its_number_and_warns() {
    let api = july("pgv25-total").await;
    edit_jul(&api, &[cell_set("40", 450_000), cell_set("33", 1_200_000)]).await;
    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!((amount(&f, "40a"), amount(&f, "40")), (700_000, 450_000));
    assert!(
        warned(&f, "[40] đang là 450.000, theo công thức là 700.000"),
        "{f}"
    );
}

#[tokio::test]
async fn req_001_editing_reports_never_touches_the_ledger() {
    let api = july("pgv25-ledger").await;
    let path = format!("/api/v1/reports/trial-balance?from={}&to={}", JUL.0, JUL.1);
    let before = api.ok("GET", &path, None).await;
    let key = purchases(&api).await["rows"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    edit_jul(
        &api,
        &[cell_set("43", 7), change("input", &key, "vat", "set", "9")],
    )
    .await;
    edit_jul(&api, &[change("input", &key, "", "remove", "")]).await;
    assert_eq!(api.ok("GET", &path, None).await["rows"], before["rows"]);
}

#[tokio::test]
async fn req_001_invoice_list_rows_are_edited_added_removed_and_restored() {
    let api = july("pgv25-list").await;
    let key = purchases(&api).await["rows"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    edit_jul(
        &api,
        &[
            change("input", &key, "", "remove", ""),
            change("input", "tay-1", "", "add", ""),
            change("input", "tay-1", "number", "set", "999"),
            change("input", "tay-1", "vat_code", "set", "10"),
            change("input", "tay-1", "base", "set", "3000000"),
            change("input", "tay-1", "vat", "set", "300000"),
        ],
    )
    .await;
    let l = purchases(&api).await;
    assert_eq!(
        (l["total_base"].as_i64(), l["total_vat"].as_i64()),
        (Some(3 * TR), Some(300_000))
    );
    assert_eq!(l["removed"].as_array().unwrap().len(), 1);
    assert_eq!(l["source_vat"], 500_000);
    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!(
        (amount(&f, "23"), amount(&f, "25"), amount(&f, "40")),
        (3 * TR, 300_000, 700_000)
    );
    let xlsx = file_bytes(
        &api,
        &format!(
            "/api/v1/reports/export/vat-input?from={}&to={}",
            JUL.0, JUL.1
        ),
    )
    .await;
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(xlsx)).unwrap();
    let range = wb.worksheet_range_at(0).unwrap().unwrap();
    let text: Vec<String> = range.rows().flatten().map(ToString::to_string).collect();
    assert!(text.iter().any(|c| c == "999"), "{text:?}");
    assert!(text.iter().any(|c| c.contains("Dòng đã bỏ")), "{text:?}");
    assert!(
        text.iter()
            .any(|c| c.contains("người lập chịu trách nhiệm")),
        "{text:?}"
    );

    edit_jul(&api, &[change("input", &key, "", "restore", "")]).await;
    assert_eq!(purchases(&api).await["total_vat"], 800_000);
}

#[tokio::test]
async fn req_001_wrong_edits_are_refused_and_nothing_is_saved() {
    let api = july("pgv25-bad").await;
    for bad in [
        cell_set("999", 1),
        change("", "", "33", "set", "abc"),
        change("input", "khong-co", "vat", "set", "1"),
        change("la", "", "33", "set", "1"),
        change("", "", "33", "xoa", "1"),
    ] {
        let (s, v) = api
            .call(
                "POST",
                OVERRIDES,
                Some(body(
                    "gtgt01",
                    JUL.0,
                    JUL.1,
                    &[cell_set("33", 5), bad.clone()],
                )),
            )
            .await;
        assert_eq!(
            (s, v["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("invalid_input")),
            "{bad}: {v}"
        );
    }
    assert_eq!(amount(&gtgt(&api, JUL.0, JUL.1).await, "33"), 1_000_000);
}

#[tokio::test]
async fn req_001_a_filed_return_is_not_edited() {
    let api = july("pgv25-filed").await;
    edit_jul(&api, &[cell_set("33", 1_200_000)]).await;
    let save = json!({ "kind": "gtgt01", "from": JUL.0, "to": JUL.1 });
    let id = api
        .ok("POST", "/api/v1/tax-returns", Some(save.clone()))
        .await["id"]
        .to_string();
    api.ok(
        "POST",
        &format!("/api/v1/tax-returns/{id}/file"),
        Some(json!({ "filed_date": "2026-08-20" })),
    )
    .await;
    let filed = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await["snapshot"]
        .clone();
    assert_eq!(amount(&filed, "33"), 1_200_000);

    let (s, v) = api
        .call(
            "POST",
            OVERRIDES,
            Some(body("gtgt01", JUL.0, JUL.1, &[cell_set("33", 2)])),
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::CONFLICT, Some("tax_return_filed")),
        "{v}"
    );
    let got = api
        .ok(
            "GET",
            &format!("{OVERRIDES}?kind=gtgt01&from={}&to={}", JUL.0, JUL.1),
            None,
        )
        .await;
    assert_eq!(
        (got["locked"].as_bool(), got["filed_date"].as_str()),
        (Some(true), Some("2026-08-20"))
    );

    api.ok("POST", "/api/v1/tax-returns", Some(save)).await;
    edit_jul(&api, &[cell_set("33", 1_300_000)]).await;
    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!(amount(&f, "33"), 1_300_000);
    assert!(warned(&f, "đã nộp"), "{f}");
    assert_eq!(
        api.ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
            .await["snapshot"],
        filed
    );
}

#[tokio::test]
async fn req_001_the_audit_log_keeps_who_and_the_old_and_new_numbers() {
    let api = july("pgv25-audit").await;
    edit_jul(&api, &[cell_set("33", 1_200_000)]).await;
    edit_jul(&api, &[cell_set("33", 1_300_000)]).await;
    let rows = api.ok("GET", "/api/v1/audit", None).await;
    let text = rows.to_string();
    assert!(text.contains("tax_override"), "{text}");
    assert!(
        text.contains("1200000") && text.contains("1300000"),
        "{text}"
    );
}

#[tokio::test]
async fn req_001_view_only_people_cannot_edit() {
    let mut api = july("pgv25-rights").await;
    api.ok(
        "POST",
        "/api/v1/users",
        Some(json!({ "username": "xem", "password": PASSWORD, "role_codes": ["XEM"] })),
    )
    .await;
    api.login("xem", PASSWORD).await;
    let (s, _) = api
        .call(
            "POST",
            OVERRIDES,
            Some(body("gtgt01", JUL.0, JUL.1, &[cell_set("33", 1)])),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn req_001_cit_return_and_its_appendices_take_any_code() {
    let api = july("pgv25-cit").await;
    let (from, to) = ("2026-01-01", "2026-12-31");
    let base = api
        .ok("GET", "/api/v1/cit/return-03tndn?year=2026", None)
        .await;
    let profit = amount(&base, "A1");
    edit(
        &api,
        "tndn03",
        from,
        to,
        &[
            cell_set("A1", profit + 100 * TR),
            change("pl031a", "", "10", "set", "123"),
            change("03-2A", "2025", "", "add", ""),
            change("03-2A", "2025", "amount", "set", "40000000"),
            change("03-2A", "2025", "used_now", "set", "40000000"),
        ],
    )
    .await;
    let f = api
        .ok("GET", "/api/v1/cit/return-03tndn?year=2026", None)
        .await;
    assert_eq!(f["base"]["A1"].as_i64(), Some(profit));
    assert_eq!(amount(&f, "B13"), amount(&base, "B13") + 100 * TR);
    assert_eq!(amount(&f, "C3a"), amount(&base, "C3a") + 40 * TR);
    assert_eq!(f["losses"][0]["used_now"], 40 * TR);
    let pl = api
        .ok(
            "GET",
            "/api/v1/cit/return-03tndn/appendix-1a?year=2026",
            None,
        )
        .await;
    let row = pl["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "10")
        .unwrap();
    assert_eq!(
        (row["amount"].as_i64(), row["source"].as_str()),
        (Some(123), Some("nhập tay"))
    );

    let q = format!("year=2026&from={from}&to={to}");
    let xlsx = file_bytes(&api, &format!("/api/v1/reports/export/tndn03?{q}")).await;
    assert_eq!(excel_amount(xlsx, "03-TNDN", "A1"), profit + 100 * TR);
    let xml = String::from_utf8(file_bytes(&api, "/api/v1/reports/tax-xml/tndn03?year=2026").await)
        .unwrap();
    assert!(
        xml.contains(&format!("<ctA1>{}</ctA1>", profit + 100 * TR)),
        "{xml}"
    );
    assert!(xml.contains("<ct10>123</ct10>"), "{xml}");
}

#[tokio::test]
async fn req_001_personal_income_tax_returns_take_any_code() {
    let api = Api::setup("pgv25-pit").await;
    let (from, to) = ("2026-07-01", "2026-09-30");
    edit(&api, "kk05", from, to, &[cell_set("35", 12_345)]).await;
    let path = format!("/api/v1/payroll/pit-return?from={from}&to={to}");
    let f = api.ok("GET", &path, None).await;
    assert_eq!(
        (amount(&f, "35"), f["base"]["35"].as_i64()),
        (12_345, Some(0))
    );
    let xlsx = file_bytes(
        &api,
        &format!("/api/v1/reports/export/kk05?from={from}&to={to}"),
    )
    .await;
    assert_eq!(excel_amount(xlsx, "05-KK-TNCN", "35"), 12_345);

    let (from, to) = ("2026-01-01", "2026-12-31");
    edit(
        &api,
        "qtt05",
        from,
        to,
        &[
            change("05-2", "tay-1", "", "add", ""),
            change("05-2", "tay-1", "name", "set", "Người thêm tay"),
            change("05-2", "tay-1", "income", "set", "2000000"),
            change("05-2", "tay-1", "withheld", "set", "200000"),
        ],
    )
    .await;
    let f = api
        .ok("GET", "/api/v1/payroll/pit-qtt?year=2026", None)
        .await;
    assert!(
        f["appendix2"]["rows"]
            .to_string()
            .contains("Người thêm tay"),
        "{f}"
    );
    let xlsx = file_bytes(
        &api,
        &format!("/api/v1/reports/export/qtt05?year=2026&from={from}&to={to}"),
    )
    .await;
    assert!(excel_has(xlsx, "05-2-BK-QTT-TNCN", "Người thêm tay"));
}

#[tokio::test]
async fn req_001_the_next_period_follows_the_saved_edits() {
    let api = july("pgv25-carry").await;
    edit_jul(&api, &[cell_set("43", 80_000)]).await;
    let aug = gtgt(&api, "2026-08-01", "2026-08-31").await;
    assert!(warned(&aug, "chưa lưu tờ khai"), "{aug}");
    api.ok(
        "POST",
        "/api/v1/tax-returns",
        Some(json!({ "kind": "gtgt01", "from": JUL.0, "to": JUL.1 })),
    )
    .await;
    assert_eq!(
        amount(&gtgt(&api, "2026-08-01", "2026-08-31").await, "22"),
        80_000
    );
}

#[tokio::test]
async fn req_002_the_accountant_ticks_the_conditions_and_decides() {
    let api = july("pgv25-deduct").await;
    let key = purchases(&api).await["rows"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    edit_jul(
        &api,
        &[
            change("input", &key, "valid_invoice", "set", "1"),
            change("input", &key, "non_cash", "set", "0"),
            change("input", &key, "taxable_use", "set", "all"),
            change("input", &key, "decision", "set", "yes"),
        ],
    )
    .await;
    let l = purchases(&api).await;
    assert!(warned(&l, "không dùng tiền mặt"), "{l}");
    assert_eq!(l["rows"][0]["deduction"]["decision"], "yes");

    let out = edit_jul(&api, &[change("input", &key, "decision", "set", "no")]).await;
    let kept = out["edits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["code"] == "decision")
        .unwrap();
    assert_eq!(
        (kept["value"].as_str(), kept["user"].as_str()),
        (Some("no"), Some("admin"))
    );
    assert!(!kept["updated_at"].as_str().unwrap().is_empty());
    let f = gtgt(&api, JUL.0, JUL.1).await;
    assert_eq!((amount(&f, "24"), amount(&f, "25")), (500_000, 0));
    assert!(warned(&f, "Không được khấu trừ"), "{f}");
    let xml = String::from_utf8(
        file_bytes(
            &api,
            &format!("/api/v1/reports/tax-xml/gtgt01?from={}&to={}", JUL.0, JUL.1),
        )
        .await,
    )
    .unwrap();
    assert!(xml.contains("<ct25>0</ct25>"), "{xml}");
}
