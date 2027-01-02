use crate::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};
use time::Date;
use time::macros::date;
use vab_app::input::{NewAccountInput, OpeningSaveInput, VoucherLineInput};
use vab_domain::permission::{Action, Function};
use vab_testkit::*;

const CLEAR: &str = "opening_clear_unconfirmed";

struct S {
    env: TestEnv,
    api: Api,
}

async fn setup() -> S {
    let env = env().await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let api = Api {
        app: vab_api::router(state),
        token: format!("test~{}", env.admin_token),
    };
    S { env, api }
}

fn code(v: &Value) -> &str {
    v["code"].as_str().unwrap_or_default()
}

fn says(v: &Value) -> String {
    v["message_vi"].as_str().unwrap_or_default().to_owned()
}

impl S {
    async fn sign_in(&self, name: &str, role: &str) -> Api {
        self.env.user(name, &[role], true).await;
        let l = self.env.db.login(name, "matkhau-456").await.expect("login");
        Api {
            app: self.api.app.clone(),
            token: format!("test~{}", l.token),
        }
    }

    async fn book(&self, d: Date, debit: &str, credit: &str, amount: i64) {
        let v = voucher("PKT", d, vec![line(debit, credit, amount)]);
        self.env
            .db
            .save_and_post(&self.env.admin, &v, None)
            .await
            .unwrap_or_else(|e| panic!("{debit}/{credit} {d}: {e:?}"));
    }

    async fn child(&self, parent: &str, code: &str) {
        let input = NewAccountInput {
            code: code.into(),
            name: format!("TK {code}"),
            parent: self.env.account(parent).await,
            policy_note: String::new(),
            move_balance: None,
        };
        self.env
            .db
            .catalog_ops()
            .add_account(&self.env.admin, &input)
            .await
            .expect(code);
    }

    async fn net(&self, account: &str) -> i64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.voided = 0 AND a.code = ?1",
        )
        .bind(account)
        .fetch_one(&mut *c)
        .await
        .expect("net")
    }

    async fn period(&self, month: u8) -> vab_domain::Period {
        self.env
            .db
            .catalog_ops()
            .list_periods(&self.env.admin)
            .await
            .expect("periods")
            .into_iter()
            .find(|p| p.number == month && p.start.year() == 2026)
            .expect("period")
    }

    async fn lock(&self, month: u8) {
        let p = self.period(month).await;
        self.env
            .db
            .catalog_ops()
            .lock_period(&self.env.admin, p.id)
            .await
            .unwrap_or_else(|e| panic!("khóa tháng {month}: {e:?}"));
    }

    async fn lock_to(&self, month: u8) {
        for m in 1..=month {
            self.lock(m).await;
        }
    }

    async fn close(&self, from: &str, to: &str) -> (StatusCode, Value) {
        self.api
            .json(
                "POST",
                "/api/v1/closing",
                Some(json!({ "from": from, "to": to })),
            )
            .await
    }

    async fn preview_close(&self, from: &str, to: &str) -> (StatusCode, Value) {
        let path = format!("/api/v1/closing/preview?from={from}&to={to}");
        self.api.json("GET", &path, None).await
    }

    async fn cancel_close(&self, entry_no: &Value, reason: &str) -> (StatusCode, Value) {
        self.api
            .json(
                "POST",
                "/api/v1/closing/cancel",
                Some(json!({ "entry_no": entry_no, "reason": reason })),
            )
            .await
    }

    async fn year(&self) -> String {
        self.env
            .db
            .closing_ops()
            .list_years(&self.env.admin)
            .await
            .expect("years")
            .into_iter()
            .find(|y| y.code == "2026")
            .expect("2026")
            .id
            .to_string()
    }

    async fn close_year(&self, api: &Api) -> (StatusCode, Value) {
        let path = format!("/api/v1/years/{}/close", self.year().await);
        api.json("POST", &path, Some(json!({}))).await
    }

    async fn opening_lines(&self, rows: &[(&str, &str, i64)]) -> Value {
        let mut out = Vec::new();
        for (account, side, amount) in rows {
            let id = self.env.account(account).await.to_string();
            out.push(json!({ "account": id, "side": side, "amount": amount }));
        }
        Value::Array(out)
    }

    async fn open(&self, lines: Value, replace: &str, extra: Value) -> (StatusCode, Value) {
        let mut body = json!({ "lines": lines, "replace": replace, "reason": "kiểm thử" });
        for (k, v) in extra.as_object().into_iter().flatten() {
            body[k.as_str()] = v.clone();
        }
        self.api.json("POST", "/api/v1/opening", Some(body)).await
    }

    async fn open_five_million(&self) {
        let lines = self
            .opening_lines(&[("112", "debit", 5_000_000), ("4118", "credit", 5_000_000)])
            .await;
        let (s, v) = self.open(lines, "all", json!({})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }

    async fn audit(&self, kind: &str) -> Vec<String> {
        self.env
            .db
            .catalog_ops()
            .list_audit(&self.env.admin, 500)
            .await
            .expect("audit")
            .into_iter()
            .filter(|r| r.kind == kind)
            .map(|r| r.detail)
            .collect()
    }

    async fn rate(&self, d: Date, rate: &str) {
        self.env
            .db
            .catalog_ops()
            .set_exchange_rate(&self.env.admin, "USD", d, rate)
            .await
            .expect("rate");
    }

    async fn hundred_dollars(&self) {
        self.rate(date!(2026 - 01 - 02), "25000").await;
        let mut v = voucher(
            "BC",
            date!(2026 - 01 - 02),
            vec![VoucherLineInput {
                debit_code: Some("112".into()),
                credit_code: Some("4118".into()),
                original: Some(10_000),
                ..Default::default()
            }],
        );
        v.currency = Some("USD".into());
        self.env
            .db
            .save_and_post(&self.env.admin, &v, None)
            .await
            .expect("USD");
    }
}

#[tokio::test]
async fn data_003_a_locked_first_period_keeps_the_opening_balances() {
    let s = setup().await;
    s.open_five_million().await;
    s.lock(1).await;
    let seven = s
        .opening_lines(&[("112", "debit", 7_000_000), ("4118", "credit", 7_000_000)])
        .await;
    for (lines, replace) in [
        (json!([]), "all"),
        (json!([]), "clear"),
        (seven.clone(), "all"),
        (seven, "accounts"),
    ] {
        for preview in [true, false] {
            let (st, v) = s
                .open(lines.clone(), replace, json!({ "preview": preview }))
                .await;
            assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{replace}: {v}");
            assert_eq!(code(&v), "period_closed", "{v}");
            assert!(says(&v).contains("01/2026"), "{v}");
        }
    }
    assert_eq!(s.net("112").await, 5_000_000);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn data_003_a_closed_year_keeps_the_opening_balances() {
    let s = setup().await;
    s.open_five_million().await;
    s.lock_to(12).await;
    let (st, v) = s.close_year(&s.api).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    for replace in ["all", "clear"] {
        let (st, v) = s.open(json!([]), replace, json!({})).await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
        assert_eq!(code(&v), "period_closed", "{v}");
    }
    assert_eq!(s.net("112").await, 5_000_000);
}

#[tokio::test]
async fn data_003_an_empty_list_clears_only_when_asked_to() {
    let s = setup().await;
    s.open_five_million().await;
    for preview in [true, false] {
        let (st, v) = s
            .open(json!([]), "all", json!({ "preview": preview }))
            .await;
        assert_eq!((st, code(&v)), (StatusCode::CONFLICT, CLEAR), "{v}");
    }
    let lines = s
        .opening_lines(&[("112", "debit", 1), ("4118", "credit", 1)])
        .await;
    let (st, v) = s.open(lines, "clear", json!({})).await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::BAD_REQUEST, "invalid_input"),
        "{v}"
    );
    let (st, v) = s.open(json!([]), "clear", json!({ "preview": true })).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["replaced_lines"], 2, "{v}");
    assert_eq!(s.net("112").await, 5_000_000);
    let (st, v) = s.open(json!([]), "clear", json!({})).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("112").await, 0);
    let log = s.audit("opening_set").await;
    assert!(
        log[0].contains("2 dòng cũ bị thay") && log[0].contains("5.000.000"),
        "nhật ký nêu số dòng và số tiền đã xóa: {log:?}"
    );
    s.env.verify_clean().await;
}

#[tokio::test]
async fn data_003_opening_invoices_follow_the_same_lock() {
    use vab_app::catalog_ext::{OpeningInvoiceLine, OpeningInvoicesInput};
    let s = setup().await;
    let kh = s.env.object("KH01", "customer").await;
    let mut lines = s
        .opening_lines(&[("131", "debit", 5_000_000), ("4118", "credit", 5_000_000)])
        .await;
    lines[0]["object_id"] = json!(kh.to_string());
    let (st, v) = s.open(lines, "all", json!({})).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let input = |amount: i64| OpeningInvoicesInput {
        account: "131".into(),
        lines: vec![OpeningInvoiceLine {
            currency: None,
            original: None,
            rate: None,
            object_code: "KH01".into(),
            invoice_no: "0000123".into(),
            invoice_date: "2025-12-10".into(),
            due_date: String::new(),
            amount,
            note: String::new(),
        }],
    };
    let svc = s.env.db.catalog_ext();
    svc.save_opening_invoices(&s.env.admin, &input(5_000_000))
        .await
        .expect("kỳ mở");
    s.lock(1).await;
    let e = svc
        .save_opening_invoices(&s.env.admin, &input(4_000_000))
        .await
        .expect_err("kỳ khóa");
    assert_eq!(e.code, "period_closed", "{e:?}");
    let rows = svc.list_opening_invoices(&s.env.admin).await.unwrap();
    assert_eq!(rows[0].amount, 5_000_000);
}

async fn first_quarter() -> S {
    let s = setup().await;
    s.book(date!(2026 - 01 - 15), "112", "511", 100_000_000)
        .await;
    s.book(date!(2026 - 02 - 15), "112", "511", 20_000_000)
        .await;
    s.book(date!(2026 - 02 - 16), "6428", "112", 40_000_000)
        .await;
    s.book(date!(2026 - 03 - 15), "112", "511", 3_000_000).await;
    s
}

const PROFIT: i64 = 83_000_000;

#[tokio::test]
async fn gl_001_a_shorter_range_after_a_longer_one_is_refused() {
    let s = first_quarter().await;
    for (old, new) in [
        (("2026-01-01", "2026-03-31"), ("2026-01-01", "2026-01-31")),
        (("2026-01-01", "2026-03-31"), ("2026-02-01", "2026-04-30")),
    ] {
        let (st, run) = s.close(old.0, old.1).await;
        assert_eq!(st, StatusCode::OK, "{run}");
        for (st, v) in [
            s.preview_close(new.0, new.1).await,
            s.close(new.0, new.1).await,
        ] {
            assert_eq!(
                (st, code(&v)),
                (StatusCode::CONFLICT, "closing_overlaps"),
                "{v}"
            );
            assert!(says(&v).contains("01/01/2026–31/03/2026"), "{v}");
            for k in ["overlap", "last"] {
                assert_eq!(v["details"][k]["from"], old.0, "{v}");
                assert_eq!(v["details"][k]["to"], old.1, "{v}");
                assert_eq!(v["details"][k]["entry_no"], run["entry_no"], "{v}");
            }
        }
        assert_eq!(s.net("4212").await, -PROFIT, "lãi chỉ vào 4212 một lần");
        let (st, v) = s.cancel_close(&run["entry_no"], "thử khoảng khác").await;
        assert_eq!(st, StatusCode::OK, "{v}");
    }
    assert_eq!(s.close("2026-01-01", "2026-12-31").await.0, StatusCode::OK);
    let (st, v) = s.close("2026-01-01", "2026-03-31").await;
    assert_eq!(st, StatusCode::CONFLICT, "{v}");
    assert_eq!(s.net("4212").await, -PROFIT);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_001_overlapping_months_are_refused() {
    let s = first_quarter().await;
    assert_eq!(s.close("2026-01-01", "2026-02-28").await.0, StatusCode::OK);
    let (st, v) = s.close("2026-02-01", "2026-03-31").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "closing_overlaps"),
        "{v}"
    );
    assert_eq!(s.net("4212").await, -80_000_000);
}

#[tokio::test]
async fn gl_001_months_then_the_quarter_add_up() {
    let s = first_quarter().await;
    for (from, to) in [
        ("2026-01-01", "2026-01-31"),
        ("2026-02-01", "2026-02-28"),
        ("2026-03-01", "2026-03-31"),
    ] {
        let (st, v) = s.close(from, to).await;
        assert_eq!(st, StatusCode::OK, "{v}");
    }
    assert_eq!(s.net("4212").await, -PROFIT);
    let (st, v) = s.close("2026-01-01", "2026-03-31").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "nothing_to_do"),
        "{v}"
    );
    s.book(date!(2026 - 03 - 20), "112", "511", 1_000_000).await;
    assert_eq!(s.close("2026-03-01", "2026-03-31").await.0, StatusCode::OK);
    s.book(date!(2026 - 01 - 20), "112", "511", 2_000_000).await;
    let (st, v) = s.close("2026-01-01", "2026-03-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("4212").await, -(PROFIT + 3_000_000));
    assert_eq!(s.net("511").await, 0);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_001_two_people_at_once_cannot_slip_through() {
    let s = first_quarter().await;
    let (a, b) = tokio::join!(
        s.close("2026-01-01", "2026-02-28"),
        s.close("2026-02-01", "2026-03-31")
    );
    let mut st = [a.0, b.0];
    st.sort();
    assert_eq!(
        st,
        [StatusCode::OK, StatusCode::CONFLICT],
        "{} {}",
        a.1,
        b.1
    );
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_001_only_the_latest_run_can_be_cancelled_with_a_reason() {
    let s = first_quarter().await;
    let (_, p) = s.preview_close("2026-01-01", "2026-01-31").await;
    assert_eq!(p["last_run"], Value::Null, "{p}");
    assert!(p.as_object().unwrap().contains_key("last_run"), "{p}");
    let (_, jan) = s.close("2026-01-01", "2026-01-31").await;
    let (_, feb) = s.close("2026-02-01", "2026-02-28").await;
    let (_, p) = s.preview_close("2026-03-01", "2026-03-31").await;
    assert_eq!(p["last_run"]["entry_no"], feb["entry_no"], "{p}");
    assert_eq!(p["last_run"]["from"], "2026-02-01", "{p}");

    let (st, v) = s.cancel_close(&feb["entry_no"], "  ").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::BAD_REQUEST, "reason_required"),
        "{v}"
    );
    let (st, v) = s.cancel_close(&jan["entry_no"], "nhầm").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "not_latest_run"),
        "{v}"
    );
    let (st, v) = s.cancel_close(&json!(999_999), "nhầm").await;
    assert_eq!(st, StatusCode::NOT_FOUND, "{v}");
    assert_eq!(s.net("4212").await, -80_000_000);

    let (st, v) = s
        .cancel_close(&feb["entry_no"], "Ghi sót chi phí tháng 2")
        .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(
        (&v["from"], &v["to"], &v["entry_no"]),
        (&json!("2026-02-01"), &json!("2026-02-28"), &feb["entry_no"])
    );
    assert!(v["reversal_no"].as_i64().unwrap() > feb["entry_no"].as_i64().unwrap());
    assert_eq!(s.net("4212").await, -100_000_000);
    let log = s.audit("closing_cancelled").await;
    assert!(log[0].contains("Ghi sót chi phí tháng 2"), "{log:?}");
    let (st, v) = s.cancel_close(&feb["entry_no"], "lần nữa").await;
    assert_eq!(st, StatusCode::NOT_FOUND, "{v}");
    let (st, feb2) = s.close("2026-02-01", "2026-02-28").await;
    assert_eq!(st, StatusCode::OK, "{feb2}");
    assert_eq!(s.net("4212").await, -80_000_000);
    s.lock_to(2).await;
    let (st, v) = s.cancel_close(&feb2["entry_no"], "sau khi khóa").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed"),
        "{v}"
    );
    assert_eq!(s.net("4212").await, -80_000_000);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_002_the_only_child_of_511_receives_the_reductions() {
    let s = setup().await;
    s.child("511", "5111").await;
    s.book(date!(2026 - 01 - 10), "112", "5111", 100_000_000)
        .await;
    s.book(date!(2026 - 01 - 12), "521", "112", 10_000_000)
        .await;
    let (st, v) = s.close("2026-01-01", "2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["profit"], 90_000_000, "{v}");
    assert_eq!(s.net("4212").await, -90_000_000);
    for a in ["511", "5111", "521", "911"] {
        assert_eq!(s.net(a).await, 0, "{a}");
    }
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_002_two_children_need_a_chosen_pair() {
    let s = setup().await;
    s.child("511", "5111").await;
    s.child("511", "5112").await;
    s.book(date!(2026 - 01 - 10), "112", "5111", 100_000_000)
        .await;
    let (st, v) = s.preview_close("2026-01-01", "2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    s.book(date!(2026 - 01 - 12), "521", "112", 10_000_000)
        .await;
    for (st, v) in [
        s.preview_close("2026-01-01", "2026-01-31").await,
        s.close("2026-01-01", "2026-01-31").await,
    ] {
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
        assert_eq!(code(&v), "closing_target_not_leaf", "{v}");
        let m = says(&v);
        assert!(m.contains("TK 511") && m.contains("TK 521"), "{m}");
    }
    assert_eq!(s.net("4212").await, 0);
    let pairs = json!({ "pairs": [
        { "from": ["521"], "to": "5111", "memo": "Kết chuyển giảm trừ doanh thu" }
    ] });
    s.api.ok("PUT", "/api/v1/closing/rules", Some(pairs)).await;
    let (st, v) = s.close("2026-01-01", "2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("4212").await, -90_000_000);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_002_a_month_with_only_returns_closes_to_a_loss() {
    let s = setup().await;
    s.book(date!(2026 - 01 - 12), "521", "112", 10_000_000)
        .await;
    let (st, v) = s.close("2026-01-01", "2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["profit"], -10_000_000, "{v}");
    assert_eq!(s.net("4212").await, 10_000_000);
    for a in ["511", "521", "911"] {
        assert_eq!(s.net(a).await, 0, "{a}");
    }
}

#[tokio::test]
async fn gl_002_production_costs_go_to_the_only_child_of_154() {
    let s = setup().await;
    s.child("154", "1541").await;
    s.book(date!(2026 - 01 - 10), "621", "112", 5_000_000).await;
    let (st, v) = s.close("2026-01-01", "2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(
        (s.net("154").await, s.net("1541").await, s.net("621").await),
        (0, 5_000_000, 0)
    );
}

#[tokio::test]
async fn gl_020_only_the_chief_accountant_and_the_administrator_lock_the_books() {
    let s = setup().await;
    let general = s.sign_in("tonghop", "KTTH").await;
    let chief = s.sign_in("truong", "KTT").await;
    let path = format!("/api/v1/periods/{}/lock", s.period(1).await.id);
    let (st, v) = general.json("POST", &path, Some(json!({}))).await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{v}");
    let (st, v) = s.close_year(&general).await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{v}");
    let (st, v) = chief
        .json("POST", &path, Some(json!({ "acknowledged": true })))
        .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let unlock = path.replace("/lock", "/unlock");
    let (st, v) = chief.json("POST", &unlock, Some(json!({}))).await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::BAD_REQUEST, "reason_required"),
        "{v}"
    );
    let (st, v) = chief
        .json("POST", &unlock, Some(json!({ "reason": "Sửa hóa đơn" })))
        .await;
    assert_eq!(st, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn gl_020_the_right_to_close_accounts_does_not_close_the_year() {
    let s = setup().await;
    let act = Action::USE | Action::CREATE;
    s.env
        .db
        .users()
        .set_role_grants(
            &s.env.admin,
            "KTTH",
            &[
                (Function::PeriodClosing, act),
                (Function::Reports, Action::USE),
            ],
        )
        .await
        .expect("grants");
    let u = s.env.user("ketchuyen", &["KTTH"], true).await;
    s.book(date!(2026 - 01 - 15), "112", "511", 1_000_000).await;
    let svc = s.env.db.closing_ops();
    svc.closing_post(&u, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .expect("kết chuyển vẫn làm được");
    s.lock_to(12).await;
    let y = svc.list_years(&s.env.admin).await.unwrap()[0].id;
    let e = svc.close_year(&u, y).await.expect_err("khóa năm");
    assert_eq!(e.code, "forbidden", "{e:?}");
    svc.close_year(&s.env.admin, y).await.expect("quản trị");
}

#[tokio::test]
async fn gl_005_a_balance_left_on_911_keeps_the_year_open() {
    let s = setup().await;
    s.book(date!(2026 - 12 - 01), "111", "4118", 1_000_000)
        .await;
    s.book(date!(2026 - 12 - 10), "6428", "111", 400_000).await;
    s.book(date!(2026 - 12 - 31), "911", "6428", 400_000).await;
    s.lock_to(12).await;
    let (st, v) = s.close_year(&s.api).await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "year_not_ready"),
        "{v}"
    );
    let m = says(&v);
    assert!(m.contains("911") && m.contains("400.000"), "{m}");
}

#[tokio::test]
async fn gl_013_revaluations_run_in_date_order() {
    let s = setup().await;
    s.hundred_dollars().await;
    s.rate(date!(2026 - 01 - 31), "25200").await;
    s.rate(date!(2026 - 03 - 31), "25500").await;
    let run = |d: &'static str| {
        let api = &s.api;
        async move {
            let body = json!({ "date": d });
            api.json("POST", "/api/v1/closing/fx-revaluation", Some(body))
                .await
        }
    };
    let (st, v) = run("2026-03-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("112").await, 2_550_000);
    let (st, v) = run("2026-01-31").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "not_latest_run"),
        "{v}"
    );
    assert!(says(&v).contains("31/03/2026"), "{v}");
    let (st, _) = s
        .api
        .json(
            "GET",
            "/api/v1/closing/fx-revaluation?date=2026-01-31",
            None,
        )
        .await;
    assert_eq!(st, StatusCode::CONFLICT, "bản xem trước báo cùng lỗi");
    assert_eq!(s.net("112").await, 2_550_000);
    s.rate(date!(2026 - 03 - 31), "25600").await;
    let (st, v) = run("2026-03-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.net("112").await, 2_560_000);
}

#[tokio::test]
async fn gl_021_the_preview_names_the_date_of_the_rate() {
    let s = setup().await;
    s.hundred_dollars().await;
    s.rate(date!(2026 - 02 - 10), "25300").await;
    let v = s
        .api
        .ok(
            "GET",
            "/api/v1/closing/fx-revaluation?date=2026-12-31",
            None,
        )
        .await;
    assert_eq!(v["lines"][0]["rate_date"], "2026-02-10", "{v}");
}

#[tokio::test]
async fn gl_018_periods_lock_and_unlock_in_order() {
    let s = setup().await;
    let act = |m: u8, what: &'static str| {
        let s = &s;
        async move {
            let path = format!("/api/v1/periods/{}/{what}", s.period(m).await.id);
            let body = json!({ "reason": "kiểm thử" });
            s.api.json("POST", &path, Some(body)).await
        }
    };
    let (st, v) = act(3, "lock").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "period_not_locked"),
        "{v}"
    );
    assert!(says(&v).contains("01/2026"), "nêu kỳ phải khóa trước: {v}");
    assert!(!s.period(3).await.locked);
    for m in 1..=3 {
        let (st, v) = act(m, "lock").await;
        assert_eq!(st, StatusCode::OK, "tháng {m}: {v}");
    }
    let (st, v) = act(1, "unlock").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "has_dependents"),
        "{v}"
    );
    assert!(says(&v).contains("03/2026"), "nêu kỳ phải mở trước: {v}");
    assert!(s.period(1).await.locked);
    for m in [3, 2, 1] {
        let (st, v) = act(m, "unlock").await;
        assert_eq!(st, StatusCode::OK, "tháng {m}: {v}");
    }
}

#[tokio::test]
async fn web_012_the_accepted_warnings_are_in_the_log() {
    let s = setup().await;
    let path = format!("/api/v1/periods/{}/lock", s.period(1).await.id);
    let body = json!({ "reason": "Đã xem cảnh báo: PC-02, PC-12" });
    s.api.ok("POST", &path, Some(body)).await;
    let log = s.audit("period_locked").await;
    assert_eq!(log, ["Đã xem cảnh báo: PC-02, PC-12"]);
}

#[tokio::test]
async fn rep_018_an_account_in_use_stays_active() {
    let s = setup().await;
    s.child("156", "1561").await;
    s.child("156", "1562").await;
    s.child("511", "5118").await;
    s.book(date!(2026 - 01 - 05), "1561", "112", 3_000_000)
        .await;
    let off = |code: &'static str| {
        let s = &s;
        async move {
            let path = format!("/api/v1/accounts/{}/active", s.env.account(code).await);
            s.api
                .json("PUT", &path, Some(json!({ "active": false })))
                .await
        }
    };
    let (st, v) = off("1561").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "account_in_use"),
        "{v}"
    );
    let m = says(&v);
    assert!(m.contains("số dư Nợ") && m.contains("3.000.000"), "{m}");
    let pairs = json!({ "pairs": [
        { "from": ["521"], "to": "5118", "memo": "Kết chuyển giảm trừ doanh thu" }
    ] });
    s.api.ok("PUT", "/api/v1/closing/rules", Some(pairs)).await;
    let (st, v) = off("5118").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "account_in_use"),
        "{v}"
    );
    assert!(says(&v).contains("kết chuyển"), "{v}");
    let (st, v) = off("1562").await;
    assert_eq!(st, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn web_010_company_info_is_not_overwritten_silently() {
    let s = setup().await;
    let v0 = s.api.ok("GET", "/api/v1/company", None).await["version"]
        .as_i64()
        .expect("version");
    let body = |name: &str, version: Option<i64>| {
        let mut b = json!({ "name": name, "tax_code": "0101234567", "address": "Hà Nội" });
        if let Some(n) = version {
            b["expected_version"] = json!(n);
        }
        Some(b)
    };
    let v = s
        .api
        .ok("PUT", "/api/v1/company", body("Người thứ nhất", Some(v0)))
        .await;
    assert!(v["version"].as_i64().unwrap() > v0, "{v}");
    let (st, e) = s
        .api
        .json("PUT", "/api/v1/company", body("Người thứ hai", Some(v0)))
        .await;
    assert_eq!(
        (st, code(&e)),
        (StatusCode::CONFLICT, "version_conflict"),
        "{e}"
    );
    let now = s.api.ok("GET", "/api/v1/company", None).await;
    assert_eq!(now["name"], "Người thứ nhất");
    s.api
        .ok("PUT", "/api/v1/company", body("Bên gọi cũ", None))
        .await;
}

#[tokio::test]
async fn web_010_the_opening_view_carries_a_version_that_every_save_changes() {
    let s = setup().await;
    let version = || async {
        s.api.ok("GET", "/api/v1/opening", None).await["version"]
            .as_i64()
            .expect("version")
    };
    let v0 = version().await;
    s.open_five_million().await;
    let v1 = version().await;
    let (st, v) = s.open(json!([]), "clear", json!({})).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let v2 = version().await;
    assert!(v0 < v1 && v1 < v2, "{v0} {v1} {v2}");
}

#[tokio::test]
async fn web_010_an_opening_saved_by_someone_else_is_not_overwritten() {
    let s = setup().await;
    s.open_five_million().await;
    let svc = s.env.db.closing_ops();
    let seen = svc.get_opening(&s.env.admin).await.unwrap().version;
    let mut save = OpeningSaveInput::new();
    save.replace = Some("clear".into());
    s.open_five_million().await;
    let e = svc
        .save_opening_checked(&s.env.admin, &[], &save, Some(seen))
        .await
        .expect_err("phiên bản cũ");
    assert_eq!(e.code, "version_conflict", "{e:?}");
    assert_eq!(s.net("112").await, 5_000_000);
    let seen = svc.get_opening(&s.env.admin).await.unwrap().version;
    svc.save_opening_checked(&s.env.admin, &[], &save, Some(seen))
        .await
        .expect("phiên bản mới");
    assert_eq!(s.net("112").await, 0);
}

#[tokio::test]
async fn gl_019_an_unbalanced_opening_saves_but_keeps_the_year_open() {
    let s = setup().await;
    let lines = s
        .opening_lines(&[("112", "debit", 15_000_000), ("4118", "credit", 10_000_000)])
        .await;
    let (st, v) = s.open(lines, "all", json!({})).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let view = s.api.ok("GET", "/api/v1/opening", None).await;
    assert_eq!(view["unbalanced"], 5_000_000, "{view}");
    assert_eq!(s.net("3388").await, -5_000_000, "phần lệch ở TK chờ");
    s.lock_to(12).await;
    let (st, v) = s.close_year(&s.api).await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "opening_unbalanced"),
        "{v}"
    );
    assert!(says(&v).contains("5.000.000"), "{v}");
    for m in (1..=12).rev() {
        let p = s.period(m).await;
        s.env
            .db
            .catalog_ops()
            .unlock_period(&s.env.admin, p.id, "sửa đầu kỳ")
            .await
            .expect("mở khóa");
    }
    let lines = s
        .opening_lines(&[("112", "debit", 15_000_000), ("4118", "credit", 15_000_000)])
        .await;
    let (st, v) = s.open(lines, "all", json!({})).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let view = s.api.ok("GET", "/api/v1/opening", None).await;
    assert_eq!(view["unbalanced"], 0, "{view}");
    s.lock_to(12).await;
    let (st, v) = s.close_year(&s.api).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_019_the_opening_policy_has_no_blocking_mode() {
    let s = setup().await;
    let path = "/api/v1/settings/policies/opening_unbalanced";
    let (st, v) = s
        .api
        .json("PUT", path, Some(json!({ "mode": "block" })))
        .await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::BAD_REQUEST, "invalid_input"),
        "{v}"
    );
    let v = s
        .api
        .ok(
            "PUT",
            path,
            Some(json!({ "mode": "allow", "value": "1388" })),
        )
        .await;
    assert_eq!(
        (&v["mode"], &v["value"]),
        (&json!("allow"), &json!("1388")),
        "{v}"
    );
}

#[tokio::test]
async fn stock_019_an_item_keeps_a_stock_account_and_its_unit_once_moved() {
    let s = setup().await;
    s.api
        .ok(
            "POST",
            "/api/v1/stock/warehouses",
            Some(json!({ "code": "K1", "name": "Kho 1" })),
        )
        .await;
    let item = |unit: &str, account: &str| {
        json!({ "code": "H1", "name": "Hàng 1", "unit": unit, "method": "moving_average",
            "inventory_account": account, "cogs_account": "632" })
    };
    s.api
        .ok("POST", "/api/v1/stock/items", Some(item("cái", "156")))
        .await;
    let path = "/api/v1/stock/items/H1";
    let (st, v) = s.api.json("PUT", path, Some(item("cái", "111"))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "TK kho 111: {v}");
    s.api.ok("PUT", path, Some(item("thùng", "156"))).await;
    s.api
        .ok(
            "POST",
            "/api/v1/stock/receipts",
            Some(
                json!({ "item": "H1", "warehouse": "K1", "date": "2026-01-05", "qty": "10",
                "amount": 1_000_000, "counter_account": "112", "memo": "" }),
            ),
        )
        .await;
    let (st, v) = s.api.json("PUT", path, Some(item("hộp", "156"))).await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "item_has_moves"),
        "{v}"
    );
    assert!(says(&v).contains("đơn vị tính"), "{v}");
    s.api.ok("PUT", path, Some(item("thùng", "156"))).await;
}

#[tokio::test]
async fn data_006_a_list_of_rates_is_all_or_nothing() {
    let s = setup().await;
    let svc = s.env.db.catalog_ops();
    let row = |cur: &str, d: Date, rate: &str| (cur.to_owned(), d, rate.to_owned());
    let good = row("USD", date!(2026 - 03 - 05), "25000");
    for bad in [
        row("ZZZ", date!(2026 - 03 - 06), "25100"),
        row("USD", date!(2026 - 03 - 06), "không phải số"),
    ] {
        let e = svc
            .set_exchange_rates(&s.env.admin, &[good.clone(), bad])
            .await
            .expect_err("một dòng sai");
        assert!(e.message_vi.contains("Dòng 2"), "{e:?}");
        let rows = svc.list_rates(&s.env.admin, None).await.unwrap();
        assert!(rows.is_empty(), "không dòng nào được ghi: {rows:?}");
    }
    let next = row("USD", date!(2026 - 03 - 06), "25100");
    let n = svc
        .set_exchange_rates(&s.env.admin, &[good, next])
        .await
        .expect("ghi");
    assert_eq!(n, 2);
    assert_eq!(
        svc.list_rates(&s.env.admin, Some("USD"))
            .await
            .unwrap()
            .len(),
        2
    );
    let log = s.audit("rates_imported").await;
    assert!(log.len() == 1 && log[0].contains("2 dòng"), "{log:?}");
    let viewer = s.env.user("xem", &["XEM"], false).await;
    let e = svc
        .set_exchange_rates(&viewer, &[])
        .await
        .expect_err("không có quyền sửa tỷ giá");
    assert_eq!(e.code, "forbidden");
}

impl S {
    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.api.json("POST", path, Some(body)).await
    }

    async fn revalue(&self, d: &str) -> Value {
        let (st, v) = self
            .post("/api/v1/closing/fx-revaluation", json!({ "date": d }))
            .await;
        assert_eq!(st, StatusCode::OK, "{d}: {v}");
        v
    }

    async fn cancel_fx(&self, entry_no: &Value, reason: &str) -> (StatusCode, Value) {
        let body = json!({ "entry_no": entry_no, "reason": reason });
        self.post("/api/v1/closing/fx-revaluation/cancel", body)
            .await
    }

    async fn lock_date(&self, d: &str) -> (StatusCode, Value) {
        let body = json!({ "date": d, "reason": "Đã xem cảnh báo" });
        self.post("/api/v1/periods/lock-date", body).await
    }

    async fn unlock_date(&self, d: &str, reason: &str) -> (StatusCode, Value) {
        let body = json!({ "date": d, "reason": reason });
        self.post("/api/v1/periods/unlock-date", body).await
    }

    async fn locked_through(&self) -> Value {
        self.api.ok("GET", "/api/v1/periods/lock-date", None).await["date"].clone()
    }

    async fn try_book(&self, d: Date) -> Result<(), String> {
        let v = voucher("PKT", d, vec![line("112", "4118", 1_000)]);
        match self.env.db.save_and_post(&self.env.admin, &v, None).await {
            Ok(_) => Ok(()),
            Err(e) => {
                assert_eq!(e.code, "period_closed", "{e}");
                Err(e.message_vi)
            }
        }
    }
}

#[tokio::test]
async fn gl_013_a_later_revaluation_can_be_cancelled_and_redone_in_order() {
    let s = setup().await;
    s.hundred_dollars().await;
    s.rate(date!(2026 - 02 - 15), "25200").await;
    s.rate(date!(2026 - 03 - 31), "25500").await;
    let mar = s.revalue("2026-03-31").await;
    let path = "/api/v1/closing/fx-revaluation?date=2026-02-15";
    let (st, v) = s.api.json("GET", path, None).await;
    assert_eq!(st, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["details"]["last"]["entry_no"], mar["entry_no"], "{v}");
    assert_eq!(v["details"]["last"]["date"], "2026-03-31", "{v}");

    let (st, v) = s.cancel_fx(&mar["entry_no"], " ").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::BAD_REQUEST, "reason_required"),
        "{v}"
    );
    let (st, v) = s
        .cancel_fx(&mar["entry_no"], "Lập lại báo cáo giữa tháng 2")
        .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["date"], "2026-03-31", "{v}");
    assert_eq!(s.net("112").await, 2_500_000);
    let log = s.audit("fx_revaluation_cancelled").await;
    assert!(log[0].contains("Lập lại báo cáo giữa tháng 2"), "{log:?}");
    let (st, v) = s.cancel_fx(&mar["entry_no"], "lần nữa").await;
    assert_eq!(st, StatusCode::NOT_FOUND, "{v}");

    let feb = s.revalue("2026-02-15").await;
    assert_eq!(s.net("112").await, 2_520_000);
    let mar = s.revalue("2026-03-31").await;
    assert_eq!(s.net("112").await, 2_550_000);
    let v = s
        .api
        .ok(
            "GET",
            "/api/v1/closing/fx-revaluation?date=2026-03-31",
            None,
        )
        .await;
    assert_eq!(v["last_run"]["entry_no"], mar["entry_no"], "{v}");
    let (st, v) = s.cancel_fx(&feb["entry_no"], "sai thứ tự").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "not_latest_run"),
        "{v}"
    );
    let (st, v) = s.lock_date("2026-03-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (st, v) = s.cancel_fx(&mar["entry_no"], "sau khi khóa").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed"),
        "{v}"
    );
    assert_eq!(s.net("112").await, 2_550_000);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_018_the_books_lock_up_to_any_date_and_unlock_in_one_step() {
    let s = setup().await;
    s.book(date!(2026 - 02 - 10), "112", "4118", 1_000).await;
    assert_eq!(s.locked_through().await, Value::Null);
    let (st, v) = s.lock_date("2026-02-15").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.locked_through().await, "2026-02-15");
    assert!(s.period(1).await.locked && !s.period(2).await.locked);
    let e = s.try_book(date!(2026 - 02 - 15)).await.unwrap_err();
    assert!(e.contains("15/02/2026"), "nêu ngày khóa: {e}");
    s.try_book(date!(2026 - 01 - 20)).await.unwrap_err();
    s.try_book(date!(2026 - 02 - 16))
        .await
        .expect("sau ngày khóa");

    let (st, v) = s.lock_date("2026-01-31").await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(s.locked_through().await, "2026-02-15");

    let (st, v) = s.lock_date("2026-06-30").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    for m in 1..=6 {
        assert!(s.period(m).await.locked, "tháng {m}");
    }
    assert!(!s.period(7).await.locked);

    let (st, v) = s.unlock_date("2026-01-20", "").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::BAD_REQUEST, "reason_required"),
        "{v}"
    );
    let (st, v) = s.unlock_date("2026-07-31", "ngày muộn hơn").await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    let (st, v) = s.unlock_date("2026-01-20", "Sửa hóa đơn tháng 1").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.locked_through().await, "2026-01-20");
    for m in 1..=6 {
        assert!(!s.period(m).await.locked, "tháng {m}");
    }
    s.try_book(date!(2026 - 01 - 20)).await.unwrap_err();
    s.try_book(date!(2026 - 01 - 21)).await.expect("đã mở");
    s.try_book(date!(2026 - 06 - 30)).await.expect("đã mở");
    let log = s.audit("period_unlocked").await;
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].contains("Sửa hóa đơn tháng 1") && log[0].contains("30/06/2026"));

    let (st, v) = s.unlock_date("2025-12-31", "Mở hết").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.locked_through().await, Value::Null);
    s.try_book(date!(2026 - 01 - 02)).await.expect("đã mở hết");
    s.env.verify_clean().await;
}

#[tokio::test]
async fn gl_018_a_day_inside_the_first_month_protects_posted_vouchers_and_the_opening() {
    let s = setup().await;
    s.open_five_million().await;
    let v = voucher(
        "PKT",
        date!(2026 - 01 - 05),
        vec![line("112", "4118", 1_000)],
    );
    let v = s
        .env
        .db
        .save_and_post(&s.env.admin, &v, None)
        .await
        .expect("ghi sổ");
    let (st, r) = s.lock_date("2026-01-10").await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let path = format!("/api/v1/vouchers/{}/actions/unpost", v.voucher.id);
    let (st, r) = s.post(&path, json!({ "reason": "thử" })).await;
    assert_eq!(
        (st, code(&r)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed"),
        "{r}"
    );
    let (st, r) = s.open(json!([]), "clear", json!({})).await;
    assert_eq!(
        (st, code(&r)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed"),
        "{r}"
    );
    assert_eq!(s.net("112").await, 5_001_000);
}

#[tokio::test]
async fn gl_018_locking_by_date_and_by_period_agree() {
    let s = setup().await;
    let (st, v) = s.lock_date("2026-02-15").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let path = format!("/api/v1/periods/{}/unlock", s.period(1).await.id);
    let (st, v) = s.post(&path, json!({ "reason": "thử" })).await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "has_dependents"),
        "{v}"
    );
    s.lock(2).await;
    assert_eq!(s.locked_through().await, "2026-02-28");
    let path = format!("/api/v1/periods/{}/unlock", s.period(2).await.id);
    let (st, v) = s.post(&path, json!({ "reason": "thử" })).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(s.locked_through().await, "2026-01-31");
    s.try_book(date!(2026 - 02 - 10)).await.expect("đã mở");
}

#[tokio::test]
async fn gl_018_only_the_two_roles_lock_by_date_and_a_closed_year_stays() {
    let s = setup().await;
    let clerk = s.sign_in("tonghop", "KTTH").await;
    for path in ["/api/v1/periods/lock-date", "/api/v1/periods/unlock-date"] {
        let body = json!({ "date": "2026-01-31", "reason": "thử" });
        let (st, v) = clerk.json("POST", path, Some(body)).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{path}: {v}");
    }
    let (st, v) = s.lock_date("2026-12-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (st, v) = s.close_year(&s.api).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (st, v) = s.unlock_date("2026-06-30", "thử").await;
    assert_eq!((st, code(&v)), (StatusCode::CONFLICT, "year_closed"), "{v}");
    assert_eq!(s.locked_through().await, "2026-12-31");
}

#[tokio::test]
async fn gl_018_the_checks_before_locking_cover_every_month_locked() {
    let s = setup().await;
    s.book(date!(2026 - 11 - 05), "112", "511", 1_000_000).await;
    let check = |d: &'static str| {
        let s = &s;
        async move {
            let path = format!("/api/v1/periods/lock-date/check?date={d}");
            s.api.ok("GET", &path, None).await
        }
    };
    let v = check("2026-12-15").await;
    assert_eq!(v["blocking"], json!([]), "{v}");
    assert_eq!(v["months"].as_array().unwrap().len(), 11, "{v}");
    let v = check("2026-12-31").await;
    assert_eq!(v["blocking"][0]["code"], "PC-08", "{v}");
    assert_eq!(v["blocking"][0]["month"], "12/2026", "{v}");
    let (st, v) = s.lock_date("2026-12-31").await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "pre_close_blocked"),
        "{v}"
    );
    assert_eq!(
        s.locked_through().await,
        Value::Null,
        "không khóa nửa chừng"
    );
    let body = json!({ "date": "2026-12-15" });
    let (st, v) = s.post("/api/v1/periods/lock-date", body).await;
    assert_eq!(
        (st, code(&v)),
        (StatusCode::CONFLICT, "pre_close_warnings"),
        "{v}"
    );
    assert!(
        !v["details"]["warnings"].as_array().unwrap().is_empty(),
        "{v}"
    );
    let body = json!({ "date": "2026-12-15", "acknowledged": true });
    let (st, v) = s.post("/api/v1/periods/lock-date", body).await;
    assert_eq!(st, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn gl_018_books_locked_out_of_order_by_an_older_version_can_be_completed() {
    let s = setup().await;
    let mar = s.period(3).await.id;
    let mut c = s.env.db.write_conn().await.expect("conn");
    sqlx::query("UPDATE period SET locked = 1 WHERE id = ?1")
        .bind(mar.as_uuid().as_bytes().to_vec())
        .execute(&mut *c)
        .await
        .expect("khóa nhảy kỳ như bản cũ");
    drop(c);
    let v = s.api.ok("GET", "/api/v1/periods/lock-date", None).await;
    assert_eq!(
        (&v["date"], &v["open_before"]),
        (&json!("2026-03-31"), &json!(2))
    );
    let (st, v) = s.lock_date("2026-03-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert!(s.period(1).await.locked && s.period(2).await.locked);
    s.try_book(date!(2026 - 01 - 20)).await.unwrap_err();
}
