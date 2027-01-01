use crate::common::Api;
use serde_json::{Value, json};
use std::path::PathBuf;
use vab_store_sqlite::{Db, data_path};

const A: &str = "/api/v1/assets";
const RUNS: &str = "/api/v1/assets/runs";

type Answer = (u16, Value);

struct T {
    api: Api,
    dir: PathBuf,
}

impl T {
    async fn new(tag: &str) -> T {
        let (api, dir, _) = Api::setup_dirs(tag).await;
        T { api, dir }
    }

    async fn call(&self, method: &str, path: &str, body: Value) -> Answer {
        let body = (!body.is_null()).then_some(body);
        let (s, v) = self.api.call(method, path, body).await;
        (s.as_u16(), v)
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert_eq!(s, 200, "{method} {path}: {v}");
        v
    }

    async fn get(&self, path: &str) -> Value {
        self.ok("GET", path, Value::Null).await
    }

    async fn card(&self, body: Value) -> i64 {
        self.ok("POST", A, body).await["id"].as_i64().unwrap()
    }

    async fn run(&self, month: &str) -> Value {
        self.ok("POST", RUNS, json!({ "month": month })).await
    }

    async fn try_run(&self, month: &str) -> Answer {
        self.call("POST", RUNS, json!({ "month": month })).await
    }

    async fn db(&self) -> Db {
        Db::open_file(&data_path(&self.dir, "acme")).await.unwrap()
    }

    async fn int(&self, sql: &'static str) -> i64 {
        let db = self.db().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.unwrap()
    }

    async fn balance(&self, prefix: &str, from: &str, to: &str) -> i64 {
        let db = self.db().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
             JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.voided = 0 AND a.code LIKE ?1 || '%' AND e.posting_date BETWEEN ?2 AND ?3",
        )
        .bind(prefix)
        .bind(from)
        .bind(to)
        .fetch_one(&mut *c)
        .await
        .unwrap()
    }

    async fn year(&self, prefix: &str) -> i64 {
        self.balance(prefix, "2026-01-01", "2026-12-31").await
    }

    async fn lock(&self, month: &str) {
        let periods = self.get("/api/v1/periods").await;
        let p = periods
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["start"].as_str().unwrap().starts_with(month))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let b = json!({ "reason": "khóa kỳ", "acknowledged": true, "confirm": true });
        self.ok("POST", &format!("/api/v1/periods/{p}/lock"), b)
            .await;
    }

    async fn verify(&self) {
        let v = self.get("/api/v1/system/verify").await;
        assert_eq!(v["ok"], true, "{v}");
    }
}

fn card(code: &str) -> Value {
    json!({ "code": code, "name": format!("Máy {code}"), "kind": "fixed", "cost_account": "211", "credit_account": "2141",
            "expense_account": "6424", "cost": 60_000_000, "life_months": 60, "in_service": "2026-03-15" })
}

fn with(mut v: Value, more: Value) -> Value {
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn is(a: &Answer, status: u16, code: &str) {
    let got = (a.0, a.1["code"].as_str().unwrap_or_default());
    assert_eq!(got, (status, code), "{}", a.1);
}

fn says(a: &Answer, part: &str) {
    let m = a.1["message_vi"].as_str().unwrap_or_default();
    assert!(m.contains(part), "thiếu {part:?} trong {m:?}");
}

fn warned(v: &Value, parts: &[&str]) {
    let w = v["warnings"].to_string();
    for p in parts {
        assert!(w.contains(p), "thiếu {p:?} trong {w}");
    }
}

fn codes(v: &Value) -> Vec<&str> {
    v["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["code"].as_str().unwrap())
        .collect()
}

async fn by_output(t: &T, code: &str) -> i64 {
    t.card(with(
        card(code),
        json!({ "expense_account": "6274", "cost": 120_000_000, "method": "units", "total_units": 100_000 }),
    ))
    .await
}

async fn output(t: &T, id: i64, month: &str, units: i64) {
    let b = json!({ "month": month, "units": units });
    t.ok("PUT", &format!("{A}/{id}/output"), b).await;
}

fn sell(date: &str) -> Value {
    json!({ "date": date, "reason": "hỏng" })
}

#[tokio::test]
async fn asset_001_disposal_by_output_waits_for_the_months_with_output() {
    let t = T::new("p8_a1").await;
    let id = by_output(&t, "U1").await;
    let dispose = format!("{A}/{id}/dispose");
    output(&t, id, "2026-04", 1_000).await;
    t.run("2026-04").await;
    output(&t, id, "2026-05", 2_000).await;
    let r = t.call("POST", &dispose, sell("2026-05-20")).await;
    is(&r, 409, "run_first");
    says(
        &r,
        "Hãy chạy khấu hao, phân bổ đến tháng 05/2026 trước khi thanh lý.",
    );
    t.run("2026-05").await;
    t.ok("POST", &dispose, sell("2026-05-20")).await;
    let again = t.try_run("2026-05").await;
    assert_eq!((again.0, codes(&again.1).len()), (200, 0), "{}", again.1);
    assert_eq!(t.year("2141").await, 0);
    assert_eq!(t.year("6274").await, 3_600_000);
    assert_eq!(t.year("811").await + t.year("6274").await, 120_000_000);
    let b = json!({ "month": "2026-05", "units": 5 });
    let r = t.call("PUT", &format!("{A}/{id}/output"), b).await;
    is(&r, 409, "asset_disposed");
    t.verify().await;
}

#[tokio::test]
async fn asset_001_disposal_by_output_before_a_booked_month_is_refused() {
    let t = T::new("p8_a1b").await;
    let id = by_output(&t, "U1").await;
    let dispose = format!("{A}/{id}/dispose");
    for (m, n) in [("2026-04", 1_000), ("2026-05", 2_000)] {
        output(&t, id, m, n).await;
        t.run(m).await;
    }
    let r = t.call("POST", &dispose, sell("2026-04-20")).await;
    is(&r, 409, "disposal_date");
    t.ok("POST", &dispose, sell("2026-06-20")).await;
    assert_eq!(t.year("2141").await, 0);
}

#[tokio::test]
async fn asset_001_a_fully_depreciated_card_by_output_can_be_disposed() {
    let t = T::new("p8_a1c").await;
    let id = by_output(&t, "U1").await;
    output(&t, id, "2026-04", 100_000).await;
    t.run("2026-04").await;
    output(&t, id, "2026-05", 10).await;
    assert_eq!(t.run("2026-05").await["total"], 0);
    t.ok("POST", &format!("{A}/{id}/dispose"), sell("2026-05-20"))
        .await;
    assert_eq!(t.year("6274").await, 120_000_000);
}

#[tokio::test]
async fn asset_001_nothing_is_booked_after_the_disposal() {
    let t = T::new("p8_a1d").await;
    let u = by_output(&t, "U1").await;
    let m = t.card(card("M1")).await;
    output(&t, u, "2026-04", 1_000).await;
    output(&t, u, "2026-06", 1_000).await;
    t.run("2026-04").await;
    for id in [u, m] {
        t.ok("POST", &format!("{A}/{id}/dispose"), sell("2026-04-25"))
            .await;
    }
    for month in ["2026-04", "2026-05", "2026-06"] {
        assert_eq!(t.run(month).await["total"], 0, "{month}");
    }
    assert_eq!(t.year("2141").await, 0);
    assert_eq!(t.year("6424").await, 1_000_000);
}

#[tokio::test]
async fn asset_002_a_month_before_the_transfer_keeps_the_old_department() {
    let t = T::new("p8_a2").await;
    let id = t.card(card("M1")).await;
    for m in ["2026-04", "2026-05"] {
        t.run(m).await;
    }
    let path = format!("{A}/{id}");
    let to = |a: &str| with(card("M1"), json!({ "expense_account": a }));
    t.ok("PUT", &path, to("6414")).await;
    let why = json!({ "reason": "x" });
    t.ok("POST", &format!("{RUNS}/2026-05/cancel"), why.clone())
        .await;
    let p = t.get(&format!("{RUNS}/preview?month=2026-05")).await;
    assert_eq!(p["lines"][0]["expense_account"], "6424", "{p}");
    t.run("2026-05").await;
    let may = |a: &'static str| t.balance(a, "2026-05-01", "2026-05-31");
    assert_eq!((may("6424").await, may("6414").await), (1_000_000, 0));
    t.run("2026-06").await;
    assert_eq!(
        t.balance("6414", "2026-06-01", "2026-06-30").await,
        1_000_000
    );
    for m in ["2026-06", "2026-05"] {
        t.ok("POST", &format!("{RUNS}/{m}/cancel"), why.clone())
            .await;
    }
    t.ok("PUT", &path, to("6274")).await;
    for m in ["2026-05", "2026-06"] {
        t.run(m).await;
    }
    assert_eq!((t.year("6274").await, t.year("6414").await), (2_000_000, 0));
}

#[tokio::test]
async fn asset_003_an_increase_in_use_is_not_cancelled() {
    let t = T::new("p8_a3").await;
    let id = t.card(card("M1")).await;
    let inc = json!({ "source_account": "112", "date": "2026-03-15" });
    t.ok("POST", &format!("{A}/{id}/increase"), inc).await;
    let cancel = format!("{A}/{id}/increase/cancel");
    let why = json!({ "reason": "nhầm" });
    t.run("2026-04").await;
    let r = t.call("POST", &cancel, why.clone()).await;
    is(&r, 409, "asset_in_use");
    says(&r, "khấu hao");
    assert_eq!(t.year("211").await, 60_000_000);
    t.ok("POST", &format!("{RUNS}/2026-04/cancel"), why.clone())
        .await;

    let up = json!({ "added_cost": 6_000_000, "months": 60, "source_account": "112", "date": "2026-03-20" });
    t.ok("POST", &format!("{A}/{id}/upgrade"), up).await;
    let r = t.call("POST", &cancel, why.clone()).await;
    is(&r, 409, "asset_in_use");
    says(&r, "nâng cấp");
    t.ok("POST", &format!("{A}/{id}/upgrade/cancel"), why.clone())
        .await;

    t.ok("POST", &cancel, why).await;
    assert_eq!(t.year("211").await, 0);
}

async fn late_card(tag: &str) -> T {
    let t = T::new(tag).await;
    t.card(card("M1")).await;
    t.run("2026-04").await;
    for month in ["2026-01", "2026-02", "2026-03", "2026-04"] {
        t.lock(month).await;
    }
    let late = with(
        card("M9"),
        json!({ "in_service": "2026-03-20", "life_months": 36, "cost": 72_000_000 }),
    );
    let v = t.ok("POST", A, late).await;
    warned(&v, &["04/2026", "đã khóa"]);
    t
}

#[tokio::test]
async fn asset_004_a_card_with_a_gap_does_not_stop_the_others() {
    let t = late_card("p8_a4").await;
    let p = t.get(&format!("{RUNS}/preview?month=2026-05")).await;
    assert_eq!(codes(&p), ["M1"]);
    warned(&p, &["M9", "04/2026"]);
    assert_eq!(p["catch_up"], 2_000_000);
    let v = t.run("2026-05").await;
    assert_eq!(codes(&v), ["M1"]);
    warned(&v, &["M9", "04/2026"]);
    assert_eq!(v["total"], 1_000_000);
}

#[tokio::test]
async fn asset_004_the_missing_months_are_booked_in_the_open_month() {
    let t = late_card("p8_a4b").await;
    let p = t
        .get(&format!("{RUNS}/preview?month=2026-05&catch_up=1"))
        .await;
    assert_eq!(p["total"], 5_000_000, "{p}");
    let b = json!({ "month": "2026-05", "catch_up": true });
    let v = t.ok("POST", RUNS, b).await;
    assert_eq!((codes(&v).len(), &v["total"]), (3, &json!(5_000_000)));
    assert_eq!(v["warnings"], json!([]));
    assert_eq!(
        t.balance("6424", "2026-04-01", "2026-04-30").await,
        1_000_000
    );
    assert_eq!(
        t.balance("6424", "2026-05-01", "2026-05-31").await,
        5_000_000
    );
    for d in ["2026-04-30", "2026-05-31"] {
        let r = t.get(&format!("{A}/reconciliation?as_of={d}")).await;
        let x = r
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["account"] == "2141")
            .unwrap();
        assert_eq!(x["difference"], 0, "{d}: {r}");
    }
    assert_eq!(t.run("2026-06").await["total"], 3_000_000);
    let why = json!({ "reason": "x" });
    t.ok("POST", &format!("{RUNS}/2026-06/cancel"), why.clone())
        .await;
    t.ok("POST", &format!("{RUNS}/2026-05/cancel"), why).await;
    assert_eq!(t.year("6424").await, 1_000_000);
    assert_eq!(t.int("SELECT COUNT(*) FROM asset_run").await, 1);
    warned(&t.run("2026-05").await, &["M9"]);
    t.verify().await;
}

#[tokio::test]
async fn asset_004_an_open_missing_month_is_run_in_its_own_month() {
    let t = T::new("p8_a4c").await;
    t.card(card("M1")).await;
    let r = t.try_run("2026-05").await;
    is(&r, 409, "run_gap");
    says(&r, "M1");
    t.run("2026-04").await;
    t.card(with(card("M9"), json!({ "in_service": "2026-03-20" })))
        .await;
    let b = json!({ "month": "2026-05", "catch_up": true });
    let v = t.ok("POST", RUNS, b).await;
    assert_eq!(codes(&v), ["M1"]);
    warned(&v, &["M9", "04/2026"]);
    assert_eq!(codes(&t.run("2026-04").await), ["M9"]);
    let v = t.run("2026-05").await;
    assert_eq!((codes(&v), &v["warnings"]), (vec!["M9"], &json!([])));
    assert_eq!(t.year("6424").await, 4_000_000);
}

#[tokio::test]
async fn asset_005_the_reconciliation_leaves_out_later_cards() {
    let t = T::new("p8_a5").await;
    let late = with(
        card("M1"),
        json!({ "in_service": "2026-11-10", "cost": 200_000_000 }),
    );
    let id = t.card(late).await;
    let inc = json!({ "source_account": "112", "date": "2026-11-12" });
    t.ok("POST", &format!("{A}/{id}/increase"), inc).await;
    for d in ["2026-10-31", "2026-11-11", "2026-11-30"] {
        let r = t.get(&format!("{A}/reconciliation?as_of={d}")).await;
        for x in r.as_array().unwrap() {
            assert_eq!(x["difference"], 0, "{d}: {r}");
        }
    }
}

#[tokio::test]
async fn asset_006_a_new_count_takes_the_next_number_after_a_deletion() {
    let t = T::new("p8_a6").await;
    t.card(card("M1")).await;
    let counts = format!("{A}/counts");
    let open = || t.ok("POST", &counts, json!({ "date": "2026-12-31" }));
    let first = open().await;
    open().await;
    let id = first["summary"]["id"].as_i64().unwrap();
    t.ok("DELETE", &format!("{counts}/{id}"), Value::Null).await;
    let v = open().await;
    assert_eq!(v["summary"]["count_no"], "KKTS-2026-003");
}

#[tokio::test]
async fn asset_007_a_card_out_of_time_with_value_left_is_refused() {
    let t = T::new("p8_a7").await;
    let old = |more: Value| {
        with(
            with(
                card("CU1"),
                json!({ "in_service": "2020-01-10", "depreciated_before": 50_000_000 }),
            ),
            more,
        )
    };
    let r = t.call("POST", A, old(json!({}))).await;
    is(&r, 400, "invalid_input");
    says(&r, "10.000.000");
    says(&r, "nhập lại số tháng");
    let v = t.ok("POST", A, old(json!({ "life_months": 81 }))).await;
    assert_eq!(
        (&v["months"], &v["monthly"]),
        (&json!(10), &json!(1_000_000))
    );
    let done = json!({ "code": "CU2", "depreciated_before": 60_000_000 });
    let v = t.ok("POST", A, old(done)).await;
    assert_eq!((&v["months"], &v["remaining"]), (&json!(0), &json!(0)));
}

#[tokio::test]
async fn web_010_a_card_changed_by_someone_else_is_not_overwritten() {
    let t = T::new("p8_w10").await;
    let id = t.card(card("M1")).await;
    let path = format!("{A}/{id}");
    let v = t.get(&path).await["asset"]["version"].clone();
    assert_eq!(v, 1);
    let edit =
        |name: &str, v: &Value| with(card("M1"), json!({ "name": name, "expected_version": v }));
    let saved = t.ok("PUT", &path, edit("Máy A", &v)).await;
    assert_eq!(saved["version"], 2);
    let r = t.call("PUT", &path, edit("Máy B", &v)).await;
    is(&r, 409, "version_conflict");
    assert_eq!(t.get(&path).await["asset"]["name"], "Máy A");
    t.run("2026-04").await;
    t.ok("PUT", &path, edit("Máy C", &json!(2))).await;
    let r = t.call("PUT", &path, edit("Máy D", &json!(2))).await;
    is(&r, 409, "version_conflict");
}
