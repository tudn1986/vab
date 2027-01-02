use crate::common::{Api, PASSWORD};
use serde_json::{Value, json};
use std::path::PathBuf;
use vab_store_sqlite::{Db, data_path};

mod quet;
mod tro_ly;

const V: &str = "/api/v1/vouchers";
const POST: &str = "/api/v1/vouchers/save-and-post";
const TB: &str = "/api/v1/reports/trial-balance?from=2026-01-01&to=2026-12-31";
const SECRET: &str = "BIMATHAI";

struct S {
    api: Api,
    dir: PathBuf,
    two: std::collections::BTreeMap<&'static str, String>,
    one: std::collections::BTreeMap<&'static str, String>,
}

type Answer = (u16, Value);

fn line(debit: &str, credit: &str, amount: i64) -> Value {
    json!({ "debit_code": debit, "credit_code": credit, "amount": amount, "memo": "" })
}

fn voucher(ty: &str, memo: &str, lines: Vec<Value>) -> Value {
    json!({ "voucher_type": ty, "voucher_date": "2026-03-05", "posting_date": "2026-03-05", "memo": memo, "lines": lines })
}

fn vid(v: &Value) -> String {
    let id = [&v["voucher"]["id"], &v["voucher_id"]];
    id.iter()
        .find_map(|x| x.as_str())
        .unwrap_or_else(|| panic!("không có mã chứng từ: {v}"))
        .to_owned()
}

fn is(a: &Answer, status: u16, code: &str) {
    assert_eq!(
        (a.0, a.1["code"].as_str().unwrap_or_default()),
        (status, code),
        "{}",
        a.1
    );
}

fn forbidden(a: &Answer) {
    is(a, 403, "branch_forbidden");
}

impl S {
    async fn call(&self, who: &str, method: &str, path: &str, body: Value) -> Answer {
        let api = Api {
            app: self.api.app.clone(),
            token: who.to_owned(),
        };
        let body = (!body.is_null()).then_some(body);
        let (s, v) = api.json(method, path, body).await;
        (s.as_u16(), v)
    }

    async fn admin(&self, method: &str, path: &str, body: Value) -> Value {
        let (s, v) = self.call(&self.api.token, method, path, body).await;
        assert_eq!(s, 200, "{method} {path}: {v}");
        v
    }

    async fn get(&self, who: &str, path: &str) -> Value {
        let (s, v) = self.call(who, "GET", path, Value::Null).await;
        assert_eq!(s, 200, "{path}: {v}");
        v
    }

    async fn login(&self, name: &str) -> String {
        let mut api = Api {
            app: self.api.app.clone(),
            token: String::new(),
        };
        api.login(name, PASSWORD).await;
        api.token
    }

    async fn user(&self, name: &str, roles: &[&str], branches: &[&str]) -> String {
        let body = json!({ "username": name, "password": PASSWORD, "role_codes": roles, "self_posting": true,
            "all_branches": branches.is_empty(), "branches": branches });
        self.admin("POST", "/api/v1/users", body).await;
        self.login(name).await
    }

    async fn assign(&self, name: &str, branches: &[&str]) {
        let db = Db::open_file(&data_path(&self.dir, "acme")).await.unwrap();
        let mut tx = db.begin().await.unwrap();
        for sql in [
            "UPDATE app_user SET all_branches = 0 WHERE username = ?1",
            "DELETE FROM user_branch_access WHERE user_id = (SELECT id FROM app_user WHERE username = ?1)",
        ] {
            sqlx::query(sql)
                .bind(name)
                .execute(tx.conn())
                .await
                .unwrap();
        }
        for b in branches {
            sqlx::query("INSERT INTO user_branch_access (user_id, branch_id) SELECT u.id, b.id FROM app_user u, branch b WHERE u.username = ?1 AND b.code = ?2")
                .bind(name)
                .bind(b)
                .execute(tx.conn())
                .await
                .unwrap();
        }
        tx.commit().await.unwrap();
        db.close().await;
    }

    async fn text(&self, sql: &'static str) -> String {
        let db = Db::open_file(&data_path(&self.dir, "acme")).await.unwrap();
        let v: Option<String> = {
            let mut r = db.read().await.unwrap();
            sqlx::query_scalar(sql).fetch_one(&mut *r).await.unwrap()
        };
        db.close().await;
        v.unwrap_or_default()
    }

    async fn work_in(&self, who: &str, branch: &str) -> Answer {
        self.call(
            who,
            "PUT",
            "/api/v1/branches/current",
            json!({ "branch": branch }),
        )
        .await
    }

    async fn debit(&self, who: &str, path: &str, account: &str) -> i64 {
        let tb = self.get(who, path).await;
        tb["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["code"] == account)
            .map_or(0, |r| {
                r["amounts"]["period_debit"]
                    .as_i64()
                    .unwrap_or_else(|| r["period_debit"].as_i64().unwrap_or(0))
            })
    }

    async fn fill(
        &self,
        memo: &str,
        no: &str,
        n: i64,
    ) -> std::collections::BTreeMap<&'static str, String> {
        let mut out = std::collections::BTreeMap::new();
        let mut v = voucher("PKT", memo, vec![line("6427", "335", 1_111_000 * n)]);
        v["voucher_no"] = json!(format!("{memo}-PKT"));
        out.insert("nhap", vid(&self.admin("POST", V, v).await));
        let mut v = voucher("PC", memo, vec![line("6427", "111", 1_113_000 * n)]);
        v["voucher_no"] = json!(format!("{memo}-PC"));
        out.insert("chi", vid(&self.admin("POST", POST, v).await));
        let buy = json!({ "date": "2026-03-05", "partner": "NCC1", "settlement": "credit", "memo": memo,
            "invoice": { "form_no": "1", "series": "C26TAA", "number": format!("00001{no}"), "date": "2026-03-05" },
            "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_117_000 * n, "vat_code": "10", "description": memo }] });
        out.insert(
            "mua",
            vid(&self.admin("POST", "/api/v1/trade/purchases", buy).await),
        );
        let sell = json!({ "date": "2026-03-10", "partner": "KH1", "settlement": "credit", "memo": memo,
            "invoice": { "form_no": "1", "series": "C26TBB", "number": format!("00002{no}"), "date": "2026-03-10" },
            "lines": [{ "description": memo, "amount": 1_119_000 * n, "vat_code": "10" }] });
        out.insert(
            "ban",
            vid(&self.admin("POST", "/api/v1/trade/sales", sell).await),
        );
        let slip = json!({ "kind": "receipt", "reason": "NK_KHAC", "date": "2026-03-07", "warehouse": "K1", "account": "111",
            "memo": memo, "person": memo, "post": true, "lines": [{ "item": "H1", "qty": "5", "amount": 1_121_000 * n }] });
        let slip = self.admin("POST", "/api/v1/stock/docs", slip).await;
        out.insert("phieu_kho", slip["key"].as_str().unwrap().to_owned());
        let asset = json!({ "code": format!("TS{no}"), "name": "Máy", "kind": "fixed", "cost_account": "211",
            "credit_account": "2141", "expense_account": "6424", "cost": 60_000_000, "life_months": 60, "in_service": "2026-03-15" });
        let asset = self.admin("POST", "/api/v1/assets", asset).await;
        out.insert("tai_san", asset["id"].to_string());
        let count = json!({ "date": "2026-03-31", "gl_account": "111", "explanation": memo, "resolution": memo,
            "denominations": [], "other_amount": 0 });
        let (s, count) = self
            .call(&self.api.token, "POST", "/api/v1/cash-counts", count)
            .await;
        if s == 200 {
            out.insert("kiem_quy", count["id"].to_string());
        }
        out
    }
}

async fn site(tag: &str) -> (S, String) {
    let (api, dir, _) = Api::setup_dirs(tag).await;
    let mut s = S {
        api,
        dir,
        two: Default::default(),
        one: Default::default(),
    };
    s.admin(
        "POST",
        "/api/v1/stock/warehouses",
        json!({ "code": "K1", "name": "Kho" }),
    )
    .await;
    s.admin(
        "POST",
        "/api/v1/stock/items",
        json!({ "code": "H1", "name": "Hàng", "unit": "cái", "method": "moving_average",
        "inventory_account": "156", "cogs_account": "632" }),
    )
    .await;
    for (code, kind, tax) in [
        ("NCC1", "supplier", "0101234567"),
        ("KH1", "customer", "0309876543"),
    ] {
        s.admin(
            "POST",
            "/api/v1/objects",
            json!({ "code": code, "name": code, "kind": kind, "tax_code": tax }),
        )
        .await;
    }
    let admin = s.api.token.clone();
    let mut v = voucher("PKT", "vốn", vec![line("111", "4118", 900_000_000)]);
    for k in ["voucher_date", "posting_date"] {
        v[k] = json!("2026-01-02");
    }
    s.admin("POST", POST, v).await;
    for c in ["CN1", "CN2"] {
        s.admin("POST", "/api/v1/branches", json!({ "code": c, "name": c }))
            .await;
    }
    assert_eq!(s.work_in(&admin, "CN1").await.0, 200);
    s.one = s.fill("CUAMOT", "01", 1).await;
    assert_eq!(s.work_in(&admin, "CN2").await.0, 200);
    s.two = s.fill(SECRET, "02", 7).await;
    assert_eq!(s.work_in(&admin, "").await.0, 200);
    let lan = s.user("lan", &["KTT"], &["CN1"]).await;
    (s, lan)
}

#[tokio::test]
async fn sec_008_every_way_into_a_foreign_voucher_is_refused() {
    let (s, lan) = site("p24_seven").await;
    forbidden(&s.work_in(&lan, "CN2").await);
    let (draft, paid) = (&s.two["nhap"], &s.two["chi"]);
    let edit = voucher("PKT", "sửa", vec![line("6427", "335", 9_000)]);
    let ask: Vec<(&str, String, Value)> = vec![
        ("GET", format!("{V}/{draft}"), Value::Null),
        ("PUT", format!("{V}/{draft}"), edit),
        ("DELETE", format!("{V}/{draft}"), Value::Null),
        ("GET", format!("{V}/{draft}/copy"), Value::Null),
        ("GET", format!("{V}/{paid}/history"), Value::Null),
        ("GET", format!("{V}/{paid}/cancel-check"), Value::Null),
        ("GET", format!("{V}/{paid}/branch"), Value::Null),
        (
            "PUT",
            format!("{V}/{paid}/branch"),
            json!({ "branch": "CN1" }),
        ),
        ("GET", format!("{V}/{paid}/cash-item"), Value::Null),
        ("POST", format!("{V}/{draft}/actions/self_post"), json!({})),
        (
            "POST",
            format!("{V}/{paid}/actions/unpost"),
            json!({ "reason": "x" }),
        ),
        (
            "POST",
            format!("{V}/{paid}/actions/cancel"),
            json!({ "reason": "x" }),
        ),
        (
            "POST",
            format!("{V}/{draft}/renumber"),
            json!({ "voucher_no": "X1", "reason": "x" }),
        ),
        (
            "POST",
            format!("{V}/{paid}/reversal"),
            json!({ "date": "2026-04-01", "reason": "x" }),
        ),
        (
            "POST",
            format!("{V}/copy"),
            json!({ "ids": [draft], "date": "2026-03-20" }),
        ),
        (
            "GET",
            format!("/api/v1/trade/documents/{}", s.two["mua"]),
            Value::Null,
        ),
        (
            "GET",
            format!("/api/v1/trade/documents/{}/input", s.two["mua"]),
            Value::Null,
        ),
        (
            "GET",
            format!("/api/v1/trade/documents/{}/copy", s.two["ban"]),
            Value::Null,
        ),
        (
            "POST",
            format!("/api/v1/trade/documents/{}/cancel", s.two["ban"]),
            json!({ "reason": "x" }),
        ),
        (
            "GET",
            format!("/api/v1/stock/docs/{}", s.two["phieu_kho"]),
            Value::Null,
        ),
        (
            "POST",
            format!("/api/v1/stock/docs/{}/unpost", s.two["phieu_kho"]),
            json!({ "reason": "x" }),
        ),
        (
            "POST",
            format!("/api/v1/stock/docs/{}/cancel", s.two["phieu_kho"]),
            json!({ "reason": "x" }),
        ),
    ];
    let mut open = Vec::new();
    for (method, path, body) in ask {
        let a = s.call(&lan, method, &path, body).await;
        if (a.0, a.1["code"].as_str().unwrap_or_default()) != (403, "branch_forbidden") {
            open.push(format!("{method} {path}: {} {}", a.0, a.1["code"]));
        }
    }
    assert!(open.is_empty(), "còn hở:\n{}", open.join("\n"));
    let a = s
        .call(&lan, "GET", &format!("{V}/{draft}"), Value::Null)
        .await;
    assert_eq!(
        a.1["message_vi"],
        "Bạn không thuộc chi nhánh CN2. Nhờ quản trị gán chi nhánh này cho bạn nếu cần."
    );
    let mine = &s.one["nhap"];
    let v = s.get(&lan, &format!("{V}/{mine}")).await;
    let mut b = voucher("PKT", "đã sửa", vec![line("6427", "335", 2_000)]);
    b["version"] = v["voucher"]["version"].clone();
    let a = s.call(&lan, "PUT", &format!("{V}/{mine}"), b).await;
    assert_eq!(a.0, 200, "{}", a.1);
    let a = s
        .call(
            &lan,
            "POST",
            &format!("{V}/{mine}/actions/self_post"),
            json!({}),
        )
        .await;
    assert_eq!(a.0, 200, "{}", a.1);
}

#[tokio::test]
async fn sec_008_reports_hold_only_the_branches_of_the_reader() {
    let (s, lan) = site("p24_reports").await;
    let admin = s.api.token.clone();
    let all = s.debit(&admin, TB, "6427").await;
    assert_eq!(all, 1_113_000 * 8);
    assert_eq!(s.debit(&lan, TB, "6427").await, 1_113_000);
    assert_eq!(
        s.debit(&lan, &format!("{TB}&branch=CN1"), "6427").await,
        1_113_000
    );
    for b in ["CN2", "TSC"] {
        let a = s
            .call(&lan, "GET", &format!("{TB}&branch={b}"), Value::Null)
            .await;
        forbidden(&a);
    }
    s.assign("lan", &["TSC"]).await;
    assert_eq!(s.debit(&lan, &format!("{TB}&branch=TSC"), "6427").await, 0);
    assert_eq!(s.debit(&lan, TB, "111").await, 900_000_000);
    s.assign("lan", &["CN1"]).await;
    assert_eq!(s.debit(&lan, TB, "111").await, 0);
    let list = "/api/v1/reports/vat/invoices?direction=input&from=2026-01-01&to=2026-12-31";
    let mine = s.get(&lan, list).await.to_string();
    assert!(
        mine.contains("0000101") && !mine.contains("0000102"),
        "{mine}"
    );
    let hand = "/api/v1/stock/on-hand?date=2026-12-31&warehouse=K1";
    assert_eq!(s.get(&lan, hand).await, s.get(&admin, hand).await);
    let sum = "/api/v1/stock/summary?from=2026-01-01&to=2026-12-31";
    assert_eq!(s.get(&lan, sum).await, s.get(&admin, sum).await);
    let next = format!("{V}/next-no?type=PC&date=2026-03-20");
    assert_eq!(s.get(&lan, &next).await, s.get(&admin, &next).await);
}

#[tokio::test]
async fn sec_008_company_wide_work_is_for_people_of_every_branch() {
    let (s, lan) = site("p24_company").await;
    let range = "from=2026-01-01&to=2026-03-31";
    for path in [
        "/api/v1/opening".to_owned(),
        "/api/v1/opening/invoices?account=131".to_owned(),
        "/api/v1/opening/wip".to_owned(),
        format!("/api/v1/closing/preview?{range}"),
        "/api/v1/tax-returns".to_owned(),
        format!("/api/v1/reports/vat/return-01gtgt?{range}"),
        format!("/api/v1/reports/vat/summary?{range}"),
        format!("/api/v1/reports/tax-xml/gtgt01?{range}"),
        format!("/api/v1/reports/export/gtgt01?{range}"),
        format!("/api/v1/reports/export/tndn03?{range}"),
        format!("/api/v1/reports/export/kk05?{range}"),
        format!("/api/v1/reports/export/qtt05?{range}"),
        "/api/v1/payroll/pit-return?month=2026-03".to_owned(),
        "/api/v1/stock/costing?to=2026-03-31".to_owned(),
        "/api/v1/stock/reconciliation?to=2026-03-31".to_owned(),
        "/api/v1/assets/reconciliation?to=2026-03-31".to_owned(),
        "/api/v1/assets/runs".to_owned(),
        "/api/v1/audit".to_owned(),
        "/api/v1/audit/search?q=PC".to_owned(),
        "/api/v1/comparatives".to_owned(),
        "/api/v1/periods/lock-date/check?date=2026-03-31".to_owned(),
    ] {
        let a = s.call(&lan, "GET", &path, Value::Null).await;
        assert_eq!(
            (a.0, a.1["code"].as_str().unwrap_or_default()),
            (403, "branch_forbidden"),
            "{path}: {}",
            a.1
        );
        assert!(
            a.1["message_vi"]
                .as_str()
                .unwrap()
                .contains("mọi chi nhánh"),
            "{}",
            a.1
        );
    }
    for (path, body) in [
        (
            "/api/v1/closing",
            json!({ "from": "2026-01-01", "to": "2026-01-31" }),
        ),
        ("/api/v1/periods/lock-date", json!({ "date": "2026-01-31" })),
        ("/api/v1/assets/runs", json!({ "month": "2026-04" })),
        ("/api/v1/objects/NCC1/merge", json!({ "into": "KH1" })),
    ] {
        forbidden(&s.call(&lan, "POST", path, body).await);
    }
}

#[tokio::test]
async fn sec_008_people_of_every_branch_work_as_before() {
    let (s, lan) = site("p24_all").await;
    let admin = s.api.token.clone();
    let boss = s.user("truong", &["KTT"], &[]).await;
    for _ in 0..3 {
        assert_eq!(s.debit(&lan, TB, "6427").await, 1_113_000);
        assert_eq!(s.debit(&boss, TB, "6427").await, 1_113_000 * 8);
    }
    for path in [
        TB,
        "/api/v1/vouchers",
        "/api/v1/trade/documents?kind=purchase&from=2026-01-01&to=2026-12-31",
        "/api/v1/stock/docs?from=2026-01-01&to=2026-12-31",
    ] {
        assert_eq!(
            s.get(&boss, path).await,
            s.get(&admin, path).await,
            "{path}"
        );
    }
    assert_eq!(s.work_in(&boss, "CN2").await.0, 200);
    let v = voucher("PC", "của trưởng", vec![line("6427", "111", 5_000)]);
    let a = s.call(&boss, "POST", POST, v).await;
    assert_eq!(a.0, 200, "{}", a.1);
    let path = format!("{V}/{}", vid(&a.1));
    forbidden(&s.call(&lan, "GET", &path, Value::Null).await);
    let a = s
        .call(
            &boss,
            "DELETE",
            &format!("{V}/{}", s.two["nhap"]),
            Value::Null,
        )
        .await;
    assert_eq!(a.0, 200, "{}", a.1);
    let v = s.admin("GET", "/api/v1/system/verify", Value::Null).await;
    assert_eq!(v["ok"], true, "{v}");
}

#[tokio::test]
async fn sec_008_a_change_of_branches_applies_to_the_next_request() {
    let (s, lan) = site("p24_next").await;
    let (one, two) = (
        format!("{V}/{}", s.one["chi"]),
        format!("{V}/{}", s.two["chi"]),
    );
    assert_eq!(s.call(&lan, "GET", &one, Value::Null).await.0, 200);
    forbidden(&s.call(&lan, "GET", &two, Value::Null).await);
    s.assign("lan", &["CN2"]).await;
    forbidden(&s.call(&lan, "GET", &one, Value::Null).await);
    assert_eq!(s.call(&lan, "GET", &two, Value::Null).await.0, 200);
    assert_eq!(s.debit(&lan, TB, "6427").await, 1_113_000 * 7);
    s.assign("lan", &["CN1", "CN2"]).await;
    assert_eq!(s.debit(&lan, TB, "6427").await, 1_113_000 * 8);
    s.assign("lan", &[]).await;
    assert_eq!(s.debit(&lan, TB, "6427").await, 0);
    forbidden(&s.call(&lan, "GET", &one, Value::Null).await);
}

#[tokio::test]
async fn sec_008_a_new_voucher_goes_to_a_branch_of_its_maker() {
    let (s, lan) = site("p24_new").await;
    let cur = s.get(&lan, "/api/v1/branches/current").await;
    assert_eq!(cur["code"], "CN1", "{cur}");
    let v = voucher("PC", "của lan", vec![line("6427", "111", 1_000)]);
    let a = s.call(&lan, "POST", POST, v.clone()).await;
    assert_eq!(a.0, 200, "{}", a.1);
    let b = s.get(&lan, &format!("{V}/{}/branch", vid(&a.1))).await;
    assert_eq!(b["branch"], "CN1", "{b}");
    s.assign("lan", &["CN2"]).await;
    let a = s.call(&lan, "POST", POST, v).await;
    assert_eq!(a.0, 200, "{}", a.1);
    let b = s.get(&lan, &format!("{V}/{}/branch", vid(&a.1))).await;
    assert_eq!(b["branch"], "CN2", "{b}");
    let list = s.get(&lan, "/api/v1/branches").await;
    let mine: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["member"] == true)
        .map(|b| b["code"].as_str().unwrap())
        .collect();
    assert_eq!(mine, ["CN2"], "{list}");
}

#[tokio::test]
async fn sec_008_a_replayed_request_does_not_give_back_a_foreign_voucher() {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let (s, lan) = site("p24_replay").await;
    let send = || {
        let v = voucher("PC", "gửi lại", vec![line("6427", "111", 1_000)]);
        let req = Request::builder()
            .method("POST")
            .uri(POST)
            .header("authorization", format!("Bearer {lan}"))
            .header("content-type", "application/json")
            .header("idempotency-key", "khoa-1")
            .body(Body::from(v.to_string()))
            .unwrap();
        let app = s.api.app.clone();
        async move {
            let r = app.oneshot(req).await.unwrap();
            let st = r.status().as_u16();
            let b = r.into_body().collect().await.unwrap().to_bytes();
            (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
        }
    };
    let first: Answer = send().await;
    assert_eq!(first.0, 200, "{}", first.1);
    assert_eq!(send().await, first, "gửi lại trả cùng câu trả lời");
    s.assign("lan", &["CN2"]).await;
    forbidden(&send().await);
}

#[tokio::test]
async fn sec_008_the_administrator_assigns_branches_and_it_is_logged() {
    let (s, lan) = site("p24_assign").await;
    let boss = s.user("truong", &["KTT"], &[]).await;
    let list = s.admin("GET", "/api/v1/user-branches", Value::Null).await;
    let row = |list: &Value, name: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|u| u["username"] == name)
            .cloned()
            .unwrap()
    };
    let (l, a) = (row(&list, "lan"), row(&list, "admin"));
    assert_eq!(
        (&l["all_branches"], &l["branches"]),
        (&json!(false), &json!(["CN1"]))
    );
    assert_eq!(
        (&a["all_branches"], &a["is_admin"]),
        (&json!(true), &json!(true))
    );
    let path = format!("/api/v1/user-branches/{}", l["user_id"].as_str().unwrap());
    for who in [&lan, &boss] {
        assert_eq!(
            s.call(who, "GET", "/api/v1/user-branches", Value::Null)
                .await
                .0,
            403
        );
        let b = json!({ "all_branches": true });
        assert_eq!(s.call(who, "PUT", &path, b).await.0, 403);
    }
    let out = s
        .admin("PUT", &path, json!({ "branches": ["cn2", "CN1"] }))
        .await;
    assert_eq!(out["branches"], json!(["CN1", "CN2"]), "{out}");
    assert_eq!(s.debit(&lan, TB, "6427").await, 1_113_000 * 8);
    let log = s
        .text("SELECT detail FROM audit_event WHERE kind = 'user_branches_changed' ORDER BY seq DESC LIMIT 1")
        .await;
    let log: Value = serde_json::from_str(&log).unwrap_or(Value::Null);
    assert_eq!(log["branches"]["before"], json!(["CN1"]), "{log}");
    assert_eq!(log["branches"]["after"], json!(["CN1", "CN2"]), "{log}");
    let n = "SELECT CAST(COUNT(*) AS TEXT) FROM audit_event WHERE kind = 'user_branches_changed'";
    let before = s.text(n).await;
    s.admin("PUT", &path, json!({ "branches": ["CN1", "CN2"] }))
        .await;
    assert_eq!(s.text(n).await, before);
    assert_eq!(s.work_in(&lan, "CN2").await.0, 200);
    s.admin("PUT", &path, json!({ "branches": ["CN1"] })).await;
    assert_eq!(s.get(&lan, "/api/v1/branches/current").await["code"], "CN1");
    let out = s.admin("PUT", &path, json!({ "all_branches": true })).await;
    assert_eq!(
        (&out["all_branches"], &out["branches"]),
        (&json!(true), &json!([]))
    );
    for (path, body) in [
        (path.clone(), json!({ "branches": [] })),
        (path.clone(), json!({ "branches": ["CN9"] })),
        (
            format!("/api/v1/user-branches/{}", a["user_id"].as_str().unwrap()),
            json!({ "branches": ["CN1"] }),
        ),
    ] {
        let r = s.call(&s.api.token, "PUT", &path, body).await;
        assert_eq!(r.0, 400, "{}", r.1);
    }
}

#[tokio::test]
async fn sec_008_a_saved_statement_shows_only_inside_its_branches() {
    let (s, lan) = site("p24_stmt").await;
    let admin = s.api.token.clone();
    let run = |who: String, extra: Value| {
        let s = &s;
        async move {
            let mut b = json!({ "from": "2026-01-01", "to": "2026-03-31" });
            for (k, v) in extra.as_object().unwrap() {
                b[k] = v.clone();
            }
            let a = s
                .call(&who, "POST", "/api/v1/reports/statements/B02", b)
                .await;
            assert_eq!(a.0, 200, "{}", a.1);
            a.1["run_id"].as_str().unwrap().to_owned()
        }
    };
    let company = run(admin.clone(), json!({})).await;
    let cn2 = run(admin.clone(), json!({ "branch": "CN2" })).await;
    let cn1 = run(admin.clone(), json!({ "branch": "CN1" })).await;
    let mine = run(lan.clone(), json!({})).await;
    let list = s.get(&lan, "/api/v1/reports/statement-runs").await;
    let mut seen: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    seen.sort_unstable();
    let mut want = [cn1.as_str(), mine.as_str()];
    want.sort_unstable();
    assert_eq!(seen, want, "{list}");
    for id in [&company, &cn2] {
        let p = format!("/api/v1/reports/statement-runs/{id}");
        let a = s.call(&lan, "GET", &p, Value::Null).await;
        assert!(matches!(a.0, 403 | 404), "{}", a.1);
    }
    let p = format!("/api/v1/reports/statement-runs/{mine}");
    let kept = s.get(&admin, &p).await.to_string();
    assert!(kept.contains("CN1"), "{kept}");
}

#[tokio::test]
async fn sec_004_changing_the_branch_needs_the_right_on_that_kind_of_voucher_only() {
    let (s, _) = site("p24_sec4").await;
    let hoa = s.user("hoa", &["KTTT"], &[]).await;
    let v = voucher("PC", "chi", vec![line("6427", "111", 1_000)]);
    let a = s.call(&hoa, "POST", V, v).await;
    assert_eq!(a.0, 200, "{}", a.1);
    let path = format!("{V}/{}/branch", vid(&a.1));
    assert_eq!(s.get(&hoa, &path).await["branch"], "TSC");
    let a = s.call(&hoa, "PUT", &path, json!({ "branch": "CN1" })).await;
    assert_eq!((a.0, &a.1["branch"]), (200, &json!("CN1")), "{}", a.1);
    let other = format!("{V}/{}/branch", s.one["nhap"]);
    assert_eq!(s.call(&hoa, "GET", &other, Value::Null).await.0, 403);
    let b = json!({ "branch": "CN2" });
    assert_eq!(s.call(&hoa, "PUT", &other, b).await.0, 403);
}

#[test]
fn sec_008_reads_do_not_go_through_the_write_connection() {
    const ALLOWED: &[(&str, usize, &str)] = &[
        ("ai.rs", 7, "hội thoại, tệp của trợ lý: theo người dùng"),
        ("ai/drafts.rs", 4, "ghi nháp của trợ lý"),
        ("backup.rs", 1, "sao lưu: chỉ quản trị dữ liệu"),
        ("cashctl.rs", 1, "một thông số"),
        ("cit.rs", 3, "thuế TNDN: việc toàn công ty"),
        ("jobcost.rs", 1, "giá thành: việc toàn công ty"),
        ("lib.rs", 1, "chỗ khai hàm"),
        ("payroll/qtt.rs", 1, "tờ khai: việc toàn công ty"),
        ("prodcost.rs", 2, "giá thành: việc toàn công ty"),
        (
            "recurring.rs",
            4,
            "đọc để ghi mẫu; mã chứng từ trong nội dung đã qua check_text",
        ),
        (
            "request_log.rs",
            2,
            "khóa chống trùng; câu trả lời cũ đã qua check_text",
        ),
    ];
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vab-store-sqlite/src");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut found = Vec::new();
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let n = src.matches("write_conn(").count();
        if n > 0 {
            let name = f
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            found.push((name, n));
        }
    }
    found.sort();
    let mut want: Vec<(String, usize)> = ALLOWED.iter().map(|a| (a.0.to_owned(), a.1)).collect();
    want.sort();
    assert_eq!(
        found, want,
        "hàm đọc dùng self.read(); buộc phải dùng write_conn thì thêm vào bảng, kèm lý do vì sao không lộ chứng từ chi nhánh khác"
    );
}

#[tokio::test]
async fn sec_008_debts_are_not_offset_against_a_foreign_voucher() {
    let (s, lan) = site("p24_offset").await;
    let admin = s.api.token.clone();
    let kh = s
        .text("SELECT lower(hex(id)) FROM accounting_object WHERE code = 'KH1'")
        .await;
    let kh = uuid::Uuid::parse_str(&kh).unwrap().to_string();
    let mut l = line("111", "131", 1_000);
    l["credit_object"] = json!(kh);
    let a = s
        .call(&lan, "POST", POST, voucher("PT", "thu", vec![l]))
        .await;
    assert_eq!(a.0, 200, "{}", a.1);
    let open = "/api/v1/partners/open-docs?account=131&object=KH1&as_of=2026-12-31";
    let all = s.admin("GET", open, Value::Null).await;
    let mine = s.get(&lan, open).await;
    let refs = |v: &Value| -> Vec<String> {
        let rows = v["raises"].as_array().unwrap();
        rows.iter()
            .map(|r| r["doc_ref"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!((refs(&all).len(), refs(&mine).len()), (2, 1));
    let foreign = refs(&all)
        .into_iter()
        .find(|r| !refs(&mine).contains(r))
        .unwrap();
    let pair = |raise: &str| {
        json!({ "account": "131", "object_code": "KH1", "date": "2026-03-31", "pairs": [
            { "raise_ref": raise, "settle_ref": mine["settles"][0]["doc_ref"], "amount": 1_000 }] })
    };
    let path = "/api/v1/partners/offsets";
    forbidden(&s.call(&lan, "POST", path, pair(&foreign)).await);
    let a = s.call(&lan, "POST", path, pair(&refs(&mine)[0])).await;
    assert_eq!(
        (a.0, a.1.as_array().map(Vec::len)),
        (200, Some(1)),
        "{}",
        a.1
    );
    let mut l = line("111", "131", 2_000);
    l["credit_object"] = json!(kh);
    s.work_in(&s.api.token, "CN2").await;
    s.admin("POST", POST, voucher("PT", SECRET, vec![l])).await;
    let settles = s.admin("GET", open, Value::Null).await["settles"].clone();
    let other = settles
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["doc_ref"] != mine["settles"][0]["doc_ref"])
        .unwrap();
    let theirs = json!({ "account": "131", "object_code": "KH1", "date": "2026-03-31", "pairs": [
        { "raise_ref": foreign, "settle_ref": other["doc_ref"], "amount": 2_000 }] });
    s.admin("POST", path, theirs).await;
    let list = format!("{path}?account=131&object=KH1");
    assert_eq!(s.get(&admin, &list).await.as_array().unwrap().len(), 2);
    assert_eq!(s.get(&lan, &list).await.as_array().unwrap().len(), 1);
    let id = s
        .text("SELECT CAST(MAX(id) AS TEXT) FROM debt_offset")
        .await;
    let gone = format!("{path}/{id}");
    forbidden(&s.call(&lan, "DELETE", &gone, Value::Null).await);
    let mut l = line("111", "131", 3_000);
    l["credit_object"] = json!(kh);
    s.call(&lan, "POST", POST, voucher("PT", "thu nữa", vec![l]))
        .await;
    let auto =
        json!({ "account": "131", "object_code": "KH1", "date": "2026-12-31", "auto": true });
    let a = s.call(&lan, "POST", path, auto).await;
    if a.0 == 200 {
        let seen = s.get(&lan, &list).await;
        let seen = seen.as_array().unwrap();
        assert!(
            a.1.as_array().unwrap().iter().all(|r| seen.contains(r)),
            "{}",
            a.1
        );
    } else {
        forbidden(&a);
    }
}
