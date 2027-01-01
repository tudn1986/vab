use crate::common::Api;
use serde_json::{Value, json};

const MST: &str = "0100109106";
const BUY: &str = "/api/v1/trade/purchases";
const SUG: &str = "/api/v1/gdt/suggest";

async fn api(tag: &str) -> Api {
    let api = Api::setup(tag).await;
    for (c, n) in [("K1", "Kho chính"), ("K2", "Kho phụ")] {
        api.ok(
            "POST",
            "/api/v1/stock/warehouses",
            Some(json!({ "code": c, "name": n })),
        )
        .await;
    }
    for (c, n, u) in [
        ("CAP6", "Cáp mạng loại 6", "mét"),
        ("GIAY", "Giấy in A4", "ream"),
    ] {
        let i = json!({ "code": c, "name": n, "unit": u, "method": "moving_average", "inventory_account": "156", "cogs_account": "632" });
        api.ok("POST", "/api/v1/stock/items", Some(i)).await;
    }
    for (c, n, t) in [
        ("NCC1", "Viễn thông Minh Họa", MST),
        ("NCC2", "Nhà cung cấp khác", "0202020202"),
        ("CN1", "Minh Họa chi nhánh", "0100109106-001"),
    ] {
        api.ok(
            "POST",
            "/api/v1/objects",
            Some(json!({ "code": c, "name": n, "kind": "supplier", "tax_code": t })),
        )
        .await;
    }
    for (k, c, n) in [
        ("department", "VP", "Văn phòng"),
        ("expense_item", "VT", "Viễn thông"),
    ] {
        api.ok(
            "POST",
            "/api/v1/dimensions",
            Some(json!({ "kind": k, "code": c, "name": n })),
        )
        .await;
    }
    api
}

type L<'a> = (&'a str, &'a str, &'a str, f64, i64, i64, &'a str);
fn inv(number: &str, date: &str, lines: &[L]) -> Value {
    let net: i64 = lines.iter().map(|l| l.5).sum();
    let tax = |l: &L| l.5 * l.6.trim_end_matches('%').parse::<i64>().unwrap_or(0) / 100;
    let vat: i64 = lines.iter().map(tax).sum();
    let rows: Vec<Value> = lines
        .iter()
        .map(|l| {
            json!({ "mhhdvu": l.0, "ten": l.1, "dvtinh": l.2, "sluong": l.3, "dgia": l.4, "thtien": l.5, "ltsuat": l.6,
                "tthue": tax(l), "tchat": if l.5 < 0 { 3 } else { 1 } })
        })
        .collect();
    json!({
        "direction": "purchase", "source": "gdt", "portal": "standard", "seller_tax_code": MST, "form_no": "1", "series": "C26TAA",
        "number": number, "issue_date": date, "party_name": "Viễn thông Minh Họa", "party_tax_code": MST,
        "net_amount": net, "vat_amount": vat, "gross_amount": net + vat, "invoice_status": "1",
        "detail": { "nbmst": MST, "nbten": "Công ty Viễn thông Minh Họa", "nmmst": "0101234567", "nmten": "ACME", "khmshdon": 1,
            "khhdon": "C26TAA", "shdon": number, "tdlap": format!("{date}T00:00:00Z"), "dvtte": "VND",
            "tgtcthue": net, "tgtthue": vat, "tgtttbso": net + vat, "hdhhdvu": rows }
    })
}

fn doc(partner: &str, number: &str, date: &str, kind: &str, line: Value) -> Value {
    json!({ "date": date, "partner": partner, "settlement": "credit", "doc_type": kind, "invoice_mode": "with",
        "invoice": { "form_no": "1", "series": "C26TAA", "number": number, "date": date }, "lines": [line] })
}
fn net_line(month: u32, account: &str) -> Value {
    json!({ "description": format!("Cước Internet tháng {month}/2026"), "amount": 2_000_000, "vat_code": "10", "account": account,
        "dims": { "department": "VP", "expense_item": "VT" } })
}
async fn internet(api: &Api, n: u32, account: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for m in 1..=n {
        let d = doc(
            "NCC1",
            &format!("{m}"),
            &format!("2026-{m:02}-10"),
            "service",
            net_line(m, account),
        );
        ids.push(
            api.ok("POST", BUY, Some(d)).await["voucher_id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    ids
}
fn new_internet() -> Value {
    inv(
        "900",
        "2026-10-10",
        &[(
            "",
            "Cước Internet tháng 10/2026",
            "tháng",
            1.0,
            2_000_000,
            2_000_000,
            "10%",
        )],
    )
}
async fn ask(api: &Api, body: Value) -> Value {
    api.ok("POST", SUG, Some(body)).await
}
fn field<'a>(r: &'a Value, line: usize, f: &str) -> &'a Value {
    r["lines"][line]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["field"] == f)
        .unwrap_or(&Value::Null)
}
fn top(r: &Value, line: usize, f: &str) -> (String, String, bool, i64) {
    let x = field(r, line, f);
    let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    (
        s(&x["options"][0]["value"]),
        s(&x["label"]),
        x["prefill"] == true,
        x["options"][0]["count"].as_i64().unwrap_or(0),
    )
}
fn want(v: &str, l: &str, p: bool, n: i64) -> (String, String, bool, i64) {
    (v.into(), l.into(), p, n)
}

#[tokio::test]
async fn the_same_service_is_filled_and_asking_changes_nothing() {
    let api = api("gy_dv").await;
    internet(&api, 4, "6422").await;
    let state = || async {
        (
            api.ok(
                "GET",
                "/api/v1/trade/documents?from=2026-01-01&to=2026-12-31",
                None,
            )
            .await,
            api.ok("GET", "/api/v1/audit", None).await,
            api.ok("GET", "/api/v1/stock/items", None).await,
            api.ok("GET", "/api/v1/objects", None).await,
        )
    };
    let before = state().await;
    let r = ask(&api, json!({ "invoice": new_internet() })).await;
    assert_eq!(r["mode"], "fill");
    assert_eq!(top(&r, 0, "account"), want("6422", "thong_nhat", true, 4));
    assert_eq!(top(&r, 0, "department"), want("VP", "thong_nhat", true, 4));
    assert_eq!(
        top(&r, 0, "expense_item"),
        want("VT", "thong_nhat", true, 4)
    );
    assert_eq!(
        (
            &r["doc_type"]["options"][0]["value"],
            &r["doc_type"]["prefill"]
        ),
        (&json!("service"), &json!(true))
    );
    let ev = field(&r, 0, "account")["options"][0]["evidence"]
        .as_array()
        .unwrap();
    assert_eq!((ev.len(), &ev[0]["date"]), (4, &json!("2026-04-10")));
    assert_eq!(
        state().await,
        before,
        "hỏi gợi ý không được đổi dữ liệu nào, kể cả nhật ký"
    );
    let d = api
        .ok(
            "POST",
            "/api/v1/gdt/draft-from",
            Some(json!({ "invoice": new_internet() })),
        )
        .await;
    assert_eq!(
        (
            &d["suggest"],
            &d["lines"][0]["account"],
            &d["lines"][0]["description"]
        ),
        (
            &json!("fill"),
            &Value::Null,
            &json!("Cước Internet tháng 10/2026")
        )
    );
}

#[tokio::test]
async fn cancelled_unposted_and_pending_vouchers_are_not_evidence() {
    let api = api("gy_loai").await;
    let ids = internet(&api, 5, "6422").await;
    let count = |r: Value| top(&r, 0, "account").3;
    let q = || json!({ "invoice": new_internet() });
    assert_eq!(count(ask(&api, q()).await), 5);
    let why = Some(json!({ "reason": "Lập nhầm" }));
    api.ok(
        "POST",
        &format!("/api/v1/trade/documents/{}/cancel", ids[0]),
        why.clone(),
    )
    .await;
    assert_eq!(count(ask(&api, q()).await), 4);
    api.ok(
        "POST",
        &format!("/api/v1/trade/documents/{}/unpost", ids[1]),
        why,
    )
    .await;
    let r = ask(&api, q()).await;
    assert_eq!(top(&r, 0, "account"), want("6422", "thong_nhat", true, 3));
    api.ok(
        "PUT",
        &format!("/api/v1/trade/documents/{}", ids[2]),
        Some(doc(
            "NCC1",
            "3",
            "2026-03-10",
            "service",
            net_line(3, "6421"),
        )),
    )
    .await;
    let r = ask(&api, q()).await;
    assert_eq!(top(&r, 0, "account"), want("6422", "can_chon", false, 2));
    let mut l = net_line(6, "");
    l["account"] = Value::Null;
    let (s, v) = api
        .confirmed("POST", BUY, doc("NCC1", "6", "2026-06-10", "service", l))
        .await;
    assert_eq!(s, 200, "{v}");
    let r = ask(&api, q()).await;
    assert!(!r["lines"][0].to_string().contains("1381"), "{r}");
    let r = ask(
        &api,
        json!({ "invoice": inv("3", "2026-03-10", &[("", "Cước", "", 1.0, 1, 1, "10%")]) }),
    )
    .await;
    assert_eq!(r["related"][0]["kind"], "booked");
    let r = ask(
        &api,
        json!({ "invoice": inv("1", "2026-01-10", &[("", "Cước", "", 1.0, 1, 1, "10%")]) }),
    )
    .await;
    assert_eq!(
        (&r["related"][0]["kind"], &r["related"][0]["reason"]),
        (&json!("cancelled"), &json!("Lập nhầm")),
        "{r}"
    );
}

#[tokio::test]
async fn unseen_cells_wait_and_seeing_them_does_not_touch_the_ledger() {
    let api = api("gy_xem").await;
    internet(&api, 2, "6422").await;
    let mut l = net_line(3, "6422");
    l["seller"] = json!({ "code": "", "name": "Cước Internet tháng 3/2026", "unit": "tháng", "qty": "1", "unit_price": "2000000", "amount": 2_000_000, "vat_code": "10" });
    l["filled"] = json!([{ "field": "account", "value": "6422", "state": "new" }, { "field": "department", "value": "XX", "state": "new" }]);
    let v = api
        .ok(
            "POST",
            BUY,
            Some(doc("NCC1", "3", "2026-03-10", "service", l)),
        )
        .await;
    let id = v["voucher_id"].as_str().unwrap().to_owned();
    let q = || json!({ "invoice": new_internet() });
    assert_eq!(
        top(&ask(&api, q()).await, 0, "account"),
        want("6422", "tham_khao", false, 2),
        "ô chưa xem không tính"
    );
    let input = api
        .ok("GET", &format!("/api/v1/trade/documents/{id}/input"), None)
        .await;
    assert_eq!(
        input["lines"][0]["filled"][1]["state"], "edited",
        "giá trị khác giá trị VAB điền là ô đã sửa"
    );
    let grid = "/api/v1/trade/documents/grid?kind=purchase&from=2026-01-01&to=2026-12-31";
    let g = api
        .ok("GET", &format!("{grid}&f=unseen_cells:nonzero"), None)
        .await;
    let unseen = |g: &Value| {
        g["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["unseen_cells"].as_i64().unwrap_or(0) > 0)
            .count()
    };
    assert_eq!(unseen(&g), 1, "{g}");
    let log = api.ok("GET", "/api/v1/audit", None).await.to_string();
    assert!(log.contains("VAB điền 2 ô, chưa xem 1."), "{log}");
    let view = |api: &Api| {
        let p = format!("/api/v1/trade/documents/{id}");
        let a = api.app.clone();
        let t = api.token.clone();
        async move { Api { app: a, token: t }.ok("GET", &p, None).await }
    };
    let mut before = view(&api).await;
    assert_eq!(before["unseen_cells"], 1);
    before["unseen_cells"] = json!(0);
    api.ok(
        "POST",
        &format!("/api/v1/trade/documents/{id}/seen"),
        Some(json!({ "cells": [] })),
    )
    .await;
    assert_eq!(view(&api).await, before);
    assert_eq!(
        top(&ask(&api, q()).await, 0, "account"),
        want("6422", "thong_nhat", true, 3)
    );
    assert_eq!(unseen(&api.ok("GET", grid, None).await), 0);
    let c = api
        .ok("GET", &format!("/api/v1/trade/documents/{id}/copy"), None)
        .await;
    assert!(
        c["input"]["lines"][0].get("filled").is_none()
            && c["input"]["lines"][0].get("seller").is_none(),
        "{c}"
    );
}

#[tokio::test]
async fn old_portal_invoices_give_vouchers_their_original_names_and_units() {
    let api = api("gy_cong").await;
    let mut old = Vec::new();
    for m in 1..=4u32 {
        let (n, d) = (format!("{:08}", 100 + m), format!("2026-{m:02}-05"));
        let l = json!({ "description": "Nhập vật tư", "item": "CAP6", "warehouse": "K1", "qty": format!("{}", 305 * m), "unit": "mét", "amount": 1_900_000 * i64::from(m), "vat_code": "10" });
        api.ok("POST", BUY, Some(doc("NCC1", &n, &d, "domestic_stock", l)))
            .await;
        old.push(inv(
            &format!("{}", 100 + m),
            &d,
            &[(
                "CB6",
                "Cáp mạng CAT6 305m",
                "thùng",
                f64::from(m),
                1_900_000,
                1_900_000 * i64::from(m),
                "10%",
            )],
        ));
    }
    let new = inv(
        "900",
        "2026-10-10",
        &[(
            "CB6",
            "Cáp mạng CAT6 305m",
            "thùng",
            2.0,
            1_900_000,
            3_800_000,
            "10%",
        )],
    );
    let r = ask(&api, json!({ "invoice": new })).await;
    assert_ne!(
        top(&r, 0, "item").1,
        "thong_nhat",
        "chưa có hóa đơn cũ thì chưa nối được"
    );
    let r = ask(&api, json!({ "invoice": new, "old": old })).await;
    assert_eq!(
        r["portal"],
        json!({ "invoices": 4, "linked": 4, "unbooked": 0, "void": 0, "lines": 4, "paired": 4 })
    );
    assert_eq!(top(&r, 0, "item"), want("CAP6", "thong_nhat", true, 4));
    assert_eq!(top(&r, 0, "factor"), want("305", "thong_nhat", true, 4));
    assert_eq!(top(&r, 0, "warehouse"), want("K1", "thong_nhat", true, 4));
    assert_eq!(
        field(&r, 0, "item")["options"][0]["evidence"][0]["invoice_no"],
        "00000104"
    );
    old[0]["invoice_status"] = json!("4");
    let r = ask(&api, json!({ "invoice": new, "old": old })).await;
    assert_eq!((&r["portal"]["void"], top(&r, 0, "item").3), (&json!(1), 3));
}

#[tokio::test]
async fn journal_vouchers_of_the_supplier_count_and_the_ledger_can_contradict() {
    let api = api("gy_pkt").await;
    let ncc = api
        .ok("GET", "/api/v1/objects", None)
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["code"] == "NCC1")
        .unwrap()["id"]
        .clone();
    let pkt = |date: &str, memo: &str, debit: &str, credit: &str, amount: i64| {
        json!({ "voucher_type": "PKT", "voucher_no": null, "voucher_date": date, "posting_date": date, "memo": memo, "object_id": null,
            "lines": [{ "debit_code": debit, "credit_code": credit, "amount": amount, "memo": memo, "credit_object": if credit == "331" { ncc.clone() } else { Value::Null } }] })
    };
    let post = |b: Value| async {
        let v = api.ok("POST", "/api/v1/vouchers", Some(b)).await;
        let id = v["voucher"]["id"]
            .as_str()
            .or(v["id"].as_str())
            .unwrap()
            .to_owned();
        api.call(
            "POST",
            &format!("/api/v1/vouchers/{id}/actions/self_post"),
            Some(json!({})),
        )
        .await
    };
    for m in 1..=3 {
        post(pkt(
            &format!("2026-{m:02}-12"),
            &format!("Cước Internet tháng {m}"),
            "6422",
            "331",
            2_000_000,
        ))
        .await;
    }
    let r = ask(&api, json!({ "invoice": new_internet() })).await;
    assert_eq!(
        top(&r, 0, "account"),
        want("6422", "thong_nhat", true, 3),
        "{r}"
    );
    assert!(
        field(&r, 0, "mode").is_null(),
        "phiếu kế toán không cho biết cách ghi hàng"
    );
    let i = inv(
        "55",
        "2026-03-20",
        &[("", "Phí khác", "", 1.0, 2_000_000, 2_000_000, "0%")],
    );
    let r = ask(&api, json!({ "invoice": i })).await;
    assert_eq!(
        r["related"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["kind"] == "maybe")
            .count(),
        2,
        "phiếu tháng 2 và tháng 3 cách không quá 45 ngày: {r}"
    );
    post(pkt("2026-04-01", "Phân bổ lại", "242", "6422", 2_000_000)).await;
    let r = ask(&api, json!({ "invoice": new_internet() })).await;
    assert_eq!(top(&r, 0, "account").1, "can_chon", "{r}");
    assert!(
        field(&r, 0, "account")["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["value"] == "242")
    );
}

#[tokio::test]
async fn a_voucher_without_an_invoice_number_is_used_only_after_a_yes() {
    let api = api("gy_dung").await;
    for m in 1..=3 {
        let mut d = doc(
            "NCC1",
            "",
            &format!("2026-{m:02}-05"),
            "service",
            json!({ "description": "Chi phí", "amount": 1_000_000 + i64::from(m), "account": "6422" }),
        );
        d["invoice"] = Value::Null;
        d["invoice_mode"] = json!("none");
        api.ok("POST", BUY, Some(d)).await;
    }
    let old: Vec<Value> = (1..=3)
        .map(|m| {
            inv(
                &format!("{m}"),
                &format!("2026-{m:02}-01"),
                &[(
                    "",
                    "Thuê bao cố định",
                    "",
                    1.0,
                    1_000_000 + m,
                    1_000_000 + m,
                    "0%",
                )],
            )
        })
        .collect();
    let new = inv(
        "9",
        "2026-05-01",
        &[("", "Thuê bao cố định", "", 1.0, 1_000_000, 1_000_000, "0%")],
    );
    let r = ask(&api, json!({ "invoice": new, "old": old })).await;
    let maybe = r["maybe"].as_array().unwrap().clone();
    assert_eq!((maybe.len(), top(&r, 0, "account").2), (3, false), "{r}");
    let yes: Vec<Value> = maybe.iter().map(|m| json!({ "series": m["series"], "number": m["number"], "voucher_id": m["voucher_id"] })).collect();
    let r = ask(
        &api,
        json!({ "invoice": new, "old": old, "confirmed": yes }),
    )
    .await;
    assert_eq!(
        top(&r, 0, "account"),
        want("6422", "thong_nhat", true, 3),
        "{r}"
    );
    let r = ask(&api, json!({ "invoice": new, "old": old })).await;
    assert_eq!(
        r["maybe"].as_array().unwrap().len(),
        3,
        "lời xác nhận chỉ dùng cho lần đó, không lưu"
    );
}

#[tokio::test]
async fn a_purchase_waiting_for_its_invoice_is_pointed_out() {
    let api = api("gy_cho").await;
    let mut d = doc(
        "NCC1",
        "",
        "2026-03-05",
        "domestic_stock",
        json!({ "description": "Cáp", "item": "CAP6", "warehouse": "K1", "qty": "10", "amount": 500_000 }),
    );
    d["invoice"] = Value::Null;
    d["invoice_mode"] = json!("later");
    api.ok("POST", BUY, Some(d)).await;
    let r = ask(&api, json!({ "invoice": inv("7", "2026-06-30", &[("", "Cáp", "mét", 10.0, 50_000, 500_000, "10%")]) })).await;
    assert_eq!(
        (
            r["related"].as_array().unwrap().len(),
            &r["related"][0]["kind"]
        ),
        (1, &json!("awaiting")),
        "{r}"
    );
}

#[tokio::test]
async fn branches_and_other_sellers_only_inform_and_rights_hide_voucher_numbers() {
    let mut api = api("gy_khac").await;
    for m in 1..=4 {
        for (p, a) in [("NCC2", "6421"), ("CN1", "6422")] {
            let l = json!({ "description": format!("Thuê máy chủ tháng {m}"), "amount": 700_000, "vat_code": "10", "account": a });
            api.ok(
                "POST",
                BUY,
                Some(doc(
                    p,
                    &format!("{p}{m}"),
                    &format!("2026-{m:02}-05"),
                    "service",
                    l,
                )),
            )
            .await;
        }
    }
    let i = || {
        inv(
            "7",
            "2026-06-30",
            &[("", "Thuê máy chủ tháng 6", "", 1.0, 700_000, 700_000, "10%")],
        )
    };
    let r = ask(&api, json!({ "invoice": i() })).await;
    assert_eq!(top(&r, 0, "account"), want("6422", "tham_khao", false, 4));
    assert_eq!(field(&r, 0, "account")["options"][0]["basis"], "branch");
    let set = |v: Value| json!({ "value": v.to_string() });
    let key = "/api/v1/settings/app/purchase_suggest";
    let (s, _) = api
        .call("PUT", key, Some(set(json!({ "mode": "tu_dong" }))))
        .await;
    assert_eq!(s, 400);
    api.ok("PUT", key, Some(set(json!({ "mode": "off" }))))
        .await;
    let r = ask(&api, json!({ "invoice": i() })).await;
    assert_eq!(
        (&r["mode"], r["lines"].as_array().unwrap().len()),
        (&json!("off"), 0)
    );
    api.ok("PUT", key, Some(set(json!({ "mode": "show" }))))
        .await;
    internet(&api, 3, "6422").await;
    let r = ask(&api, json!({ "invoice": new_internet() })).await;
    assert_eq!(
        top(&r, 0, "account"),
        want("6422", "thong_nhat", false, 3),
        "Chỉ hiện thì không điền ô nào"
    );
    api.ok("PUT", key, Some(set(json!({ "mode": "fill" }))))
        .await;
    let r = ask(
        &api,
        json!({ "invoice": new_internet(), "show_only": true }),
    )
    .await;
    assert_eq!(
        (&r["mode"], top(&r, 0, "account").2),
        (&json!("show"), false),
        "từng người hạ được về Chỉ hiện"
    );

    let ncc = api
        .ok("GET", "/api/v1/objects", None)
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["code"] == "NCC1")
        .unwrap()["id"]
        .clone();
    let b = json!({ "voucher_type": "PKT", "voucher_no": null, "voucher_date": "2026-04-12", "posting_date": "2026-04-12", "memo": "Cước Internet tháng 4", "object_id": null,
        "lines": [{ "debit_code": "6422", "credit_code": "331", "amount": 2_000_000, "memo": "Cước Internet tháng 4", "credit_object": ncc }] });
    let v = api.ok("POST", "/api/v1/vouchers", Some(b)).await;
    let id = v["voucher"]["id"]
        .as_str()
        .or(v["id"].as_str())
        .unwrap()
        .to_owned();
    api.call(
        "POST",
        &format!("/api/v1/vouchers/{id}/actions/self_post"),
        Some(json!({})),
    )
    .await;
    api.ok(
        "PUT",
        "/api/v1/roles/KTTT",
        Some(json!({ "grants": [{ "function": "trade", "actions": 7 }] })),
    )
    .await;
    api.ok("POST", "/api/v1/users", Some(json!({ "username": "mua1", "password": "matkhau-456", "role_codes": ["KTTT"], "self_posting": true }))).await;
    api.login("mua1", "matkhau-456").await;
    let r = ask(&api, json!({ "invoice": new_internet() })).await;
    let o = &field(&r, 0, "account")["options"][0];
    assert_eq!(
        (
            &o["count"],
            &o["hidden"],
            o["evidence"].as_array().unwrap().len()
        ),
        (&json!(4), &json!(1), 3),
        "{r}"
    );
}

#[tokio::test]
async fn an_invoice_keeps_its_amount_price_and_discount_apart() {
    let api = api("gy_ck").await;
    let i = inv(
        "8",
        "2026-06-30",
        &[
            (
                "",
                "Cước Internet tháng 12/2026",
                "tháng",
                1.0,
                2_000_000,
                2_000_000,
                "10%",
            ),
            (
                "CB6",
                "Cáp mạng CAT6 305m",
                "thùng",
                2.0,
                1_900_000,
                3_800_000,
                "10%",
            ),
            ("", "Lắp đặt", "", 1.0, 500_000, 500_000, "8%"),
            ("", "Chiết khấu", "", 1.0, 0, -290_000, "10%"),
        ],
    );
    let d = api
        .ok(
            "POST",
            "/api/v1/gdt/draft-from",
            Some(json!({ "invoice": i })),
        )
        .await;
    let l = d["lines"].as_array().unwrap();
    assert_eq!(
        l.iter()
            .map(|x| (
                x["amount"].as_i64().unwrap(),
                x["discount"].as_i64().unwrap(),
                x["vat_amount"].as_i64().unwrap()
            ))
            .collect::<Vec<_>>(),
        [
            (2_000_000, 100_000, 190_000),
            (3_800_000, 190_000, 361_000),
            (500_000, 0, 40_000)
        ]
    );
    assert_eq!(
        (&l[1]["qty"], &l[1]["unit_price"], &l[1]["warehouse"]),
        (&json!("2"), &json!("1900000"), &Value::Null)
    );
    let (s, _) = api
        .call(
            "POST",
            SUG,
            Some(json!({ "invoice": { "direction": "sold", "series": "C26TAA", "number": "1" } })),
        )
        .await;
    assert_eq!(s, 400);
}

#[tokio::test]
async fn one_invoice_on_two_vouchers_shows_both_numbers() {
    let api = api("gy_hai").await;
    let mut nos = Vec::new();
    for (a, x) in [("6422", 1_000_000), ("6421", 500_000)] {
        let l = json!({ "description": "Điện", "amount": x, "vat_code": "8", "account": a });
        let mut body = doc("NCC1", "77", "2026-03-05", "service", l);
        if !nos.is_empty() {
            body["accept_duplicate"] = json!("Một hóa đơn chia hai khoản mục");
        }
        nos.push(
            api.ok("POST", BUY, Some(body)).await["voucher_no"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    nos.sort();
    let k = json!({ "direction": "purchase", "keys": [{ "seller_tax_code": MST, "series": "C26TAA", "number": "0077" }, { "seller_tax_code": MST, "series": "C26TAA", "number": "78" }] });
    assert_eq!(
        api.ok("POST", "/api/v1/gdt/booked", Some(k)).await,
        json!([nos.join(", "), ""])
    );
}

#[tokio::test]
async fn what_the_screen_sends_is_kept_word_for_word() {
    let api = api("gy_man").await;
    let seller = json!({ "code": "BB", "name": "Bút bi xanh", "unit": "hộp", "qty": "2", "unit_price": "50000", "amount": 100_000, "discount": 0, "vat_code": "10", "vat_amount": 10_000 });
    let body = |number: &str, kind: &str, line: Value| {
        json!({ "date": "2026-03-05", "partner": "NCC1", "settlement": "credit", "memo": "Mua hàng", "voucher_no": null, "deliverer": "", "buyer": null, "attachments": "",
            "reference": "", "doc_type": kind, "invoice_mode": "with", "payment_method": null, "customs_rate": null, "vat_reason": null, "settlement_account": null,
            "settlement_object": null, "currency": null, "exchange_rate": null, "rate_reason": "", "customs": null, "costs": [],
            "invoice": { "form_no": "1", "series": "C26TBM", "number": number, "date": "2026-03-05" }, "lines": [line] })
    };
    let line = |x: Value| {
        let mut l = json!({ "item": null, "warehouse": null, "qty": "2", "unit": "hộp", "unit_price": "50000", "mode": null, "account": null, "amount": 100_000, "vat_code": "10",
            "vat_amount": 10_000, "non_deductible": null, "description": "Bút bi xanh", "seller": seller, "dims": { "department": null, "expense_item": null, "project": null,
            "contract": null, "cost_object": null, "statistic": null }, "stock_account": null, "cogs_account": null, "vat_account": null, "discount": null, "original": null,
            "import_duty": null, "excise_duty": null, "env_duty": null, "import_vat_code": null, "import_vat_amount": null, "antidumping_duty": null,
            "antidumping_account": null, "unreasonable": null, "lot_no": "", "expiry": null });
        for (k, v) in x.as_object().unwrap() {
            l[k] = v.clone();
        }
        l
    };
    let service = body(
        "1",
        "service",
        line(
            json!({ "account": "6422", "filled": [{ "field": "doc_type", "value": "service", "state": "new" }] }),
        ),
    );
    let stock = body(
        "2",
        "domestic_stock",
        line(
            json!({ "item": "GIAY", "warehouse": "K1", "qty": "24", "unit": "ream", "unit_price": "4166.6667", "mode": "stock",
        "filled": [{ "field": "item", "value": "GIAY", "state": "new" }, { "field": "factor", "value": "12", "state": "new" }, { "field": "warehouse", "value": "K1", "state": "seen" }] }),
        ),
    );
    let less = body(
        "3",
        "service",
        line(json!({ "account": "6422", "discount": 10_000, "vat_amount": 9_000 })),
    );
    for (b, unseen, gross) in [
        (service, 1, 110_000),
        (stock, 2, 110_000),
        (less, 0, 99_000),
    ] {
        let v = api.ok("POST", BUY, Some(b.clone())).await;
        assert_eq!(
            (v["unseen_cells"].as_i64(), v["gross_amount"].as_i64()),
            (Some(unseen), Some(gross)),
            "{v}"
        );
        let back = api
            .ok(
                "GET",
                &format!(
                    "/api/v1/trade/documents/{}/input",
                    v["voucher_id"].as_str().unwrap()
                ),
                None,
            )
            .await;
        let (l, sent) = (&back["lines"][0], &b["lines"][0]);
        for k in [
            "description",
            "qty",
            "unit",
            "unit_price",
            "amount",
            "vat_code",
            "item",
            "warehouse",
            "account",
        ] {
            assert_eq!(l[k], sent[k], "{k}: {back}");
        }
        assert_eq!(
            (&l["seller"]["name"], &l["seller"]["unit"]),
            (&json!("Bút bi xanh"), &json!("hộp"))
        );
    }
}
