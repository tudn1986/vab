use crate::common::Api;
use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

const PAY_BINH: i64 = 12_345_678;
const PAY_HOA: i64 = 23_456_789;
const PAY_HAND: i64 = 3_456_987;
const PAY_OPENING: i64 = 4_567_893;
const JAN: &str = "from=2026-01-01&to=2026-01-31";

fn line(debit: &str, credit: &str, amount: i64) -> Value {
    json!({ "debit_code": debit, "credit_code": credit, "amount": amount })
}

async fn post(api: &Api, ty: &str, day: &str, lines: Vec<Value>) -> Value {
    api.ok(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(json!({ "voucher_type": ty, "voucher_date": day, "posting_date": day, "memo": "thử", "lines": lines })),
    )
    .await
}

async fn sign_in(api: &Api, user: &str) -> Api {
    let mut a = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    a.login(user, "Viec-moi-456").await;
    let me = a.ok("GET", "/api/v1/auth/me", None).await;
    if me["must_change_password"] == json!(true) {
        a.ok(
            "POST",
            "/api/v1/auth/change-password",
            Some(json!({ "old_password": "Viec-moi-456", "new_password": "Viec-moi-789" })),
        )
        .await;
        a.login(user, "Viec-moi-789").await;
    }
    a
}

async fn user(api: &Api, name: &str, role: &str) -> Api {
    api.ok(
        "POST",
        "/api/v1/users",
        Some(
            json!({ "username": name, "password": "Viec-moi-456", "role_codes": [role],
            "self_posting": true, "all_branches": true }),
        ),
    )
    .await;
    sign_in(api, name).await
}

async fn grant(api: &Api, role: &str, grants: &[(&str, u16)]) {
    let g: Vec<Value> = grants
        .iter()
        .map(|(f, a)| json!({ "function": f, "actions": a }))
        .collect();
    api.ok(
        "PUT",
        &format!("/api/v1/roles/{role}"),
        Some(json!({ "grants": g })),
    )
    .await;
}

async fn account(api: &Api, code: &str) -> String {
    let all = api.ok("GET", "/api/v1/accounts", None).await;
    all.as_array()
        .unwrap()
        .iter()
        .find(|a| a["code"] == code)
        .unwrap_or_else(|| panic!("no account {code}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn object(api: &Api, code: &str) -> String {
    let all = api.ok("GET", "/api/v1/objects", None).await;
    all.as_array()
        .unwrap()
        .iter()
        .find(|a| a["code"] == code)
        .unwrap_or_else(|| panic!("no object {code}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn period(api: &Api, month: &str) -> String {
    let all = api.ok("GET", "/api/v1/periods", None).await;
    all.as_array()
        .unwrap()
        .iter()
        .find(|p| p["start"].as_str().unwrap().starts_with(month))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn employee(api: &Api, code: &str, name: &str, salary: i64) {
    api.ok(
        "POST",
        "/api/v1/payroll/employees",
        Some(json!({ "code": code, "name": name, "group": "admin", "insured": false, "unemployment": false,
            "base_salary": salary, "start_date": "2026-01-01", "tax_code": "", "id_number": "" })),
    )
    .await;
}

struct Payroll {
    made: Vec<String>,
    by_hand: String,
}

async fn payroll(api: &Api) -> Payroll {
    employee(api, "NV1", "Tran Binh", PAY_BINH).await;
    employee(api, "NV2", "Le Hoa", PAY_HOA).await;
    let (binh, hoa) = (object(api, "NV1").await, object(api, "NV2").await);
    api.ok(
        "POST",
        "/api/v1/opening",
        Some(json!({ "lines": [
            { "account": account(api, "111").await, "side": "debit", "amount": 200_000_000 + PAY_OPENING + 1_000 },
            { "account": account(api, "4118").await, "side": "credit", "amount": 200_000_000 },
            { "account": account(api, "334").await, "side": "credit", "amount": PAY_OPENING, "object_id": binh },
            { "account": account(api, "334").await, "side": "credit", "amount": 1_000, "object_id": hoa },
        ] })),
    )
    .await;
    let run = api
        .ok(
            "POST",
            "/api/v1/payroll/runs",
            Some(json!({ "month": "2026-01", "note": "" })),
        )
        .await["id"]
        .as_i64()
        .unwrap();
    api.ok(
        "POST",
        &format!("/api/v1/payroll/runs/{run}/post"),
        Some(json!({})),
    )
    .await;
    api.ok(
        "POST",
        &format!("/api/v1/payroll/runs/{run}/pay"),
        Some(json!({ "date": "2026-01-31", "account": "111" })),
    )
    .await;
    let made = api
        .ok("GET", "/api/v1/vouchers?limit=50", None)
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap().to_owned())
        .collect();
    let mut l = line("334", "111", PAY_HAND);
    l["debit_object"] = json!(binh);
    l["memo"] = json!("Chi lương Tran Binh");
    let v = post(api, "PC", "2026-01-20", vec![l]).await;
    Payroll {
        made,
        by_hand: v["voucher"]["id"].as_str().unwrap().to_owned(),
    }
}

async fn all_but_payroll(api: &Api, role: &str) {
    let funcs = [
        "accounts",
        "objects",
        "currencies",
        "cash_receipt",
        "cash_payment",
        "bank_credit",
        "bank_debit",
        "general_journal",
        "opening_balance",
        "period_closing",
        "period_lock",
        "reports",
        "financial_statements",
        "settings",
        "audit_log",
        "stock",
        "trade",
        "assets",
        "tax_returns",
        "ai_assistant",
    ];
    let mut g: Vec<(&str, u16)> = funcs.iter().map(|f| (*f, 1 | 2 | 16)).collect();
    g.retain(|(f, _)| *f != "period_lock");
    grant(api, role, &g).await;
}

fn readable(bytes: &[u8]) -> String {
    let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    let mut out = String::new();
    for i in 0..z.len() {
        let mut part = String::new();
        if z.by_index(i).unwrap().read_to_string(&mut part).is_ok() {
            out.push_str(&part);
        }
    }
    out
}

fn dotted(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn leaks(bytes: &[u8]) -> Vec<String> {
    let t = readable(bytes);
    [PAY_BINH, PAY_HOA, PAY_OPENING]
        .iter()
        .flat_map(|n| [n.to_string(), dotted(*n)])
        .chain(["Chi lương Tran Binh".to_owned()])
        .filter(|s| t.contains(s.as_str()))
        .collect()
}

fn ledger_routes() -> Vec<String> {
    vab_api::gate::openapi()["paths"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, item)| item["get"]["x-flags"].to_string().contains("reads_ledger"))
        .map(|(path, _)| path.clone())
        .collect()
}

const PENDING: [&str; 1] = ["/api/v1/partners/open-docs"];

const KINDS: [&str; 20] = [
    "trial-balance",
    "journal",
    "ledger",
    "by-dimension",
    "deposit-book",
    "deposit-summary",
    "cash-book",
    "vat-input",
    "vat-output",
    "gtgt01",
    "tndn03",
    "kk05",
    "qtt05",
    "s61",
    "b09",
    "b09a",
    "B01",
    "B02",
    "B03",
    "B03G",
];

#[tokio::test]
async fn pay_001_no_ledger_route_ties_a_salary_to_a_person() {
    let api = Api::setup("pgv05-pay").await;
    let p = payroll(&api).await;
    api.ok(
        "POST",
        "/api/v1/bank-accounts",
        Some(json!({ "code": "NH1", "bank_name": "Ngân hàng", "number": "123", "gl_account": "112" })),
    )
    .await;
    let bank = api.ok("GET", "/api/v1/bank-accounts", None).await[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    all_but_payroll(&api, "XEM").await;
    let viewer = user(&api, "xem", "XEM").await;
    let mut paths = Vec::new();
    for route in ledger_routes() {
        let q = format!(
            "{JAN}&year=2026&as_of=2026-01-31&date=2026-01-31&account=334&gl_account=111&bank_account={bank}\
             &kind=department&row=department&col=expense_item&prefix=6&cash_item=ch%C6%B0a%20g%E1%BA%AFn&months=1&limit=200"
        );
        if route.starts_with("/api/v1/vouchers/{id}") {
            for id in p.made.iter().chain([&p.by_hand]) {
                paths.push(route.replace("{id}", id));
            }
        } else if route.contains("{kind}") {
            paths.extend(
                KINDS
                    .iter()
                    .map(|k| format!("{}?{q}", route.replace("{kind}", k))),
            );
        } else if route.contains("{code}") || route.contains("{statement}") {
            for c in ["B01", "B02", "B03", "B03G"] {
                let r = route.replace("{code}", c).replace("{statement}", c);
                paths.push(format!("{r}?{q}"));
            }
        } else if !route.contains('{') {
            paths.push(format!("{route}?{q}"));
            for a in ["111", "3341", "642"] {
                paths.push(format!(
                    "{route}?{}",
                    q.replace("account=334", &format!("account={a}"))
                ));
            }
            paths.push(format!("{route}?{q}&object=NV1&grain=line"));
            paths.push(format!("{route}?{q}&object=NV1&turnover=1"));
        }
    }
    let mut bad = Vec::new();
    let mut read = 0;
    for path in &paths {
        let (s, body, _) = viewer.bytes("GET", path, None).await;
        assert!(!s.is_server_error(), "{path}: {}", readable(&body));
        read += usize::from(s == StatusCode::OK);
        let l = if path.starts_with("/api/v1/bank/reconciliation") {
            let t = readable(&body);
            assert!(
                !t.contains("Tran Binh") && !t.contains("NV1"),
                "{path}: {t}"
            );
            Vec::new()
        } else {
            leaks(&body)
        };
        if !l.is_empty() && !PENDING.iter().any(|p| path.starts_with(p)) {
            bad.push(format!("{path}: {l:?}"));
        }
    }
    assert!(read > 80, "chỉ {read} đường trả lời 200");
    assert!(
        bad.is_empty(),
        "{} đường lộ lương:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[tokio::test]
async fn pay_001_totals_do_not_change_and_the_payroll_right_still_sees_each_person() {
    let api = Api::setup("pgv05-tong").await;
    payroll(&api).await;
    let viewer = user(&api, "xem", "XEM").await;
    grant(&api, "KTTT", &[("reports", 17), ("attendance", 3)]).await;
    let clock = user(&api, "chamcong", "KTTT").await;
    for (path, keys) in [
        (
            "ledger?account=334&",
            &[
                "open_credit",
                "period_debit",
                "period_credit",
                "close_credit",
            ][..],
        ),
        (
            "ledger?account=111&",
            &["open_debit", "period_debit", "period_credit", "close_debit"][..],
        ),
        (
            "journal?",
            &[
                "total_debit",
                "total_credit",
                "opening_debit",
                "opening_credit",
            ][..],
        ),
    ] {
        let path = format!("/api/v1/reports/{path}{JAN}");
        let full = api.ok("GET", &path, None).await;
        for who in [&viewer, &clock] {
            let part = who.ok("GET", &path, None).await;
            for k in keys {
                assert!(full[k].is_i64(), "{path} {k}");
                assert_eq!(full[k], part[k], "{path} {k}");
            }
            assert!(
                part["rows"].as_array().unwrap().len() < full["rows"].as_array().unwrap().len(),
                "{path}: dòng lương phải gộp"
            );
        }
    }
    let detail = format!("/api/v1/reports/detail-ledger?account=334&{JAN}");
    let closing = |v: &Value| -> i64 {
        v.as_array()
            .unwrap()
            .iter()
            .map(|b| b["closing"].as_i64().unwrap())
            .sum()
    };
    let full = api.ok("GET", &detail, None).await;
    assert!(
        full.to_string().contains("Tran Binh") && full.to_string().contains(&PAY_BINH.to_string())
    );
    let part = viewer.ok("GET", &detail, None).await;
    assert_eq!(closing(&full), closing(&part));
    assert_eq!(part.as_array().unwrap().len(), 1, "{part}");
    assert_eq!(part[0]["object_code"], "", "{part}");
    assert_eq!(part[0]["rows"][0]["memo"], "Lương, thưởng", "{part}");
    let (s, e) = viewer
        .json(
            "GET",
            &format!("/api/v1/reports/partner-balances?account=334&{JAN}"),
            None,
        )
        .await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("payroll_restricted")),
        "{e}"
    );
    let one = viewer
        .ok("GET", &format!("{detail}&object=NV1"), None)
        .await;
    assert_eq!(one, json!([]));
    let lines = viewer
        .ok(
            "GET",
            &format!("/api/v1/reports/detail-lines?account=334&object=NV1&{JAN}"),
            None,
        )
        .await;
    assert_eq!((&lines["rows"], &lines["closing"]), (&json!([]), &json!(0)));
}

#[tokio::test]
async fn pay_001_a_payroll_voucher_opens_without_its_lines_and_cannot_be_changed() {
    let api = Api::setup("pgv05-ct").await;
    let p = payroll(&api).await;
    grant(
        &api,
        "KTTT",
        &[
            ("reports", 17),
            ("general_journal", 1023),
            ("cash_payment", 1023),
            ("opening_balance", 7),
            ("accounts", 1),
        ],
    )
    .await;
    let kt = user(&api, "kttt", "KTTT").await;
    for id in p.made.iter().chain([&p.by_hand]) {
        let v = kt.ok("GET", &format!("/api/v1/vouchers/{id}"), None).await;
        assert_eq!(v["restricted"], "payroll", "{v}");
        assert_eq!(v["voucher"]["lines"], json!([]), "{v}");
        assert!(v["total"].as_i64().unwrap() > 0, "{v}");
        let body = json!({ "voucher_type": "PC", "voucher_date": "2026-01-20", "posting_date": "2026-01-20",
            "memo": "x", "lines": [line("334", "111", 1)] });
        for (method, path, body) in [
            ("GET", format!("/api/v1/vouchers/{id}/copy"), None),
            ("PUT", format!("/api/v1/vouchers/{id}"), Some(body)),
        ] {
            let (s, e) = kt.json(method, &path, body).await;
            assert_eq!(
                (s, e["code"].as_str()),
                (StatusCode::FORBIDDEN, Some("payroll_restricted")),
                "{method} {path}: {e}"
            );
        }
    }
    let full = api
        .ok("GET", &format!("/api/v1/vouchers/{}", p.made[0]), None)
        .await;
    assert!(full.get("restricted").is_none());
    assert!(!full["voucher"]["lines"].as_array().unwrap().is_empty());
    let mut l = line("334", "111", 5_000_000);
    l["debit_object"] = json!(object(&api, "NV2").await);
    let mine = post(&kt, "PC", "2026-01-21", vec![l]).await;
    let id = mine["voucher"]["id"].as_str().unwrap();
    let again = kt.ok("GET", &format!("/api/v1/vouchers/{id}"), None).await;
    assert_eq!(again["voucher"]["lines"].as_array().unwrap().len(), 1);

    let o = kt.ok("GET", "/api/v1/opening", None).await;
    let salary: Vec<&Value> = o["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["account_code"] == "334")
        .collect();
    assert_eq!(salary.len(), 1, "{o}");
    assert_eq!(
        (&salary[0]["amount"], &salary[0]["object_code"]),
        (&json!(PAY_OPENING + 1_000), &Value::Null)
    );
    let (s, e) = kt
        .json(
            "POST",
            "/api/v1/opening",
            Some(json!({ "replace": "all", "reason": "sửa", "lines": [
            { "account": account(&api, "111").await, "side": "debit", "amount": 5 },
            { "account": account(&api, "4118").await, "side": "credit", "amount": 5 }] })),
        )
        .await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("payroll_restricted")),
        "{e}"
    );
}

#[tokio::test]
async fn pay_004_no_employee_number_reaches_the_model() {
    use axum::{Json, Router, extract::State, routing::post as route};
    use std::sync::{Arc, Mutex};
    type Log = Arc<Mutex<Vec<Value>>>;
    async fn model(State(log): State<Log>, Json(req): Json<Value>) -> Json<Value> {
        log.lock().unwrap().push(req.clone());
        let done = req["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "tool")
            .count();
        let call = |id: &str, name: &str, args: Value| {
            json!({ "id": id, "type": "function",
            "function": { "name": name, "arguments": args.to_string() } })
        };
        let message = if done == 0 {
            json!({ "role": "assistant", "content": null, "tool_calls": [
                call("a", "tim_doi_tuong", json!({ "tu_khoa": "NV" })),
                call("b", "tim_chung_tu", json!({ "tu_khoa": "" })),
                call("c", "xem_so_cai", json!({ "tai_khoan": "334", "tu_ngay": "2026-01-01", "den_ngay": "2026-01-31" })),
                call("d", "tim_doi_tuong", json!({ "tu_khoa": "NCC" })) ] })
        } else {
            json!({ "role": "assistant", "content": "xong" })
        };
        Json(
            json!({ "model": "fake", "choices": [{ "message": message, "finish_reason": "stop" }],
            "usage": { "prompt_tokens": 1, "completion_tokens": 1 } }),
        )
    }
    let log: Log = Arc::default();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", l.local_addr().unwrap());
    let app = Router::new()
        .route("/v1/chat/completions", route(model))
        .with_state(log.clone());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });

    let (api, _, _) = Api::setup_dirs("pgv05-ai").await;
    payroll(&api).await;
    api.ok("POST", "/api/v1/payroll/employees", Some(json!({ "code": "NV3", "name": "Pham Ba", "group": "admin",
        "insured": false, "unemployment": false, "base_salary": 1_000_000, "start_date": "2026-01-01",
        "tax_code": "8000000017", "id_number": "001099012345", "bhxh_no": "0123456789" }))).await;
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(json!({ "code": "NV4", "name": "Do Tu", "kind": "employee",
        "tax_code": "8000000024" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(
            json!({ "code": "NCC1", "name": "Nhà cung cấp", "kind": "supplier",
        "tax_code": "0101234567" }),
        ),
    )
    .await;
    post(
        &api,
        "PKT",
        "2026-01-15",
        vec![json!({ "debit_code": "6428", "credit_code": "111", "amount": 1000 })],
    )
    .await;
    api.ok("PUT", "/api/v1/ai/settings", Some(json!({ "enabled": true, "provider": "local", "base_url": base,
        "model": "fake", "api_key": "k", "monthly_token_quota": 0, "max_drafts_per_turn": 5, "mask_pii": true,
        "ai_role_grants": { "objects": 1, "accounts": 1, "reports": 1, "cash_payment": 1, "general_journal": 1, "payroll": 1 } })))
        .await;
    grant(
        &api,
        "KTTT",
        &[
            ("ai_assistant", 1),
            ("objects", 1),
            ("accounts", 1),
            ("reports", 17),
            ("cash_payment", 1),
            ("general_journal", 1),
        ],
    )
    .await;
    let kt = user(&api, "kttt", "KTTT").await;
    for who in [&api, &kt] {
        log.lock().unwrap().clear();
        let conv = who
            .ok("POST", "/api/v1/ai/conversations", Some(json!({})))
            .await["id"]
            .as_i64()
            .unwrap();
        let t = who.ok("POST", &format!("/api/v1/ai/conversations/{conv}/turns"),
            Some(json!({ "text": "Tìm người có MST 8000000024, 8000 000 017 và căn cước 001099012345" }))).await;
        let turn = t["turn_id"].as_i64().unwrap();
        for _ in 0..200 {
            let t = who
                .ok("GET", &format!("/api/v1/ai/turns/{turn}"), None)
                .await;
            if t["turn"]["status"] != "running" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let sent = serde_json::to_string(&*log.lock().unwrap()).unwrap();
        assert!(
            sent.contains("NCC1") && sent.contains("0101234567"),
            "mã số thuế công ty giữ nguyên: {sent}"
        );
        assert!(sent.contains("[số đã che]"), "{sent}");
        for id in [
            "8000000017",
            "8000000024",
            "001099012345",
            "0123456789",
            "8000 000 017",
        ] {
            assert!(!sent.contains(id), "{id} ra ngoài: {sent}");
        }
    }
    let sent = serde_json::to_string(&*log.lock().unwrap()).unwrap();
    assert_eq!(
        leaks(sent.as_bytes()),
        Vec::<String>::new(),
        "người không có quyền lương hỏi Trợ lý"
    );
}

#[tokio::test]
async fn sec_002_every_export_asks_for_the_right_of_its_screen() {
    let api = Api::setup("pgv05-xuat").await;
    api.ok("POST", "/api/v1/bank-accounts",
        Some(json!({ "code": "NH1", "bank_name": "Ngân hàng", "number": "123", "gl_account": "112" }))).await;
    let bank = api.ok("GET", "/api/v1/bank-accounts", None).await[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let q = format!(
        "from=2026-01-01&to=2026-03-31&year=2026&account=111&gl_account=111&bank_account={bank}&kind=department"
    );
    let export = |kind: &str| format!("/api/v1/reports/export/{kind}?{q}");
    grant(
        &api,
        "KTTT",
        &[
            ("reports", 17),
            ("tax_reports", 0),
            ("cash_books", 0),
            ("debt_reports", 0),
            ("objects", 1),
        ],
    )
    .await;
    let only = user(&api, "chibaocao", "KTTT").await;
    let open: BTreeSet<&str> = ["trial-balance", "journal", "ledger", "by-dimension"].into();
    for kind in KINDS {
        let (s, body, _) = only.bytes("GET", &export(kind), None).await;
        let want = if open.contains(kind) {
            StatusCode::OK
        } else {
            StatusCode::FORBIDDEN
        };
        assert_eq!(
            s,
            want,
            "{kind}: {}",
            String::from_utf8_lossy(&body)
                .chars()
                .take(200)
                .collect::<String>()
        );
    }
    let (_, e) = only.json("GET", &export("vat-input"), None).await;
    assert_eq!(
        e["message_vi"], "Bạn chưa có quyền Báo cáo thuế – In, xuất tệp.",
        "{e}"
    );
    let (s, _) = api.json("GET", &export("khong-co"), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    for kind in KINDS {
        let (s, body, _) = api.bytes("GET", &export(kind), None).await;
        assert_eq!(
            s,
            StatusCode::OK,
            "{kind}: {}",
            String::from_utf8_lossy(&body)
        );
    }
    let log = api
        .ok("GET", "/api/v1/audit/search?q=trial-balance", None)
        .await
        .to_string();
    assert!(
        log.contains("report_exported") && log.contains("chibaocao") && log.contains("2026-03-31"),
        "{log}"
    );
}

#[test]
fn sec_002_the_table_of_rights_has_one_row_per_export() {
    let src = source("vab-api/src/handlers_export.rs");
    let table: BTreeSet<&str> = KINDS.into();
    let from = src.find("match kind.as_str() {").expect("match");
    let body = &src[from..src[from..].find("other =>").unwrap() + from];
    let arms: BTreeSet<&str> = body
        .lines()
        .filter(|l| l.starts_with("        \"") && l.contains("=>"))
        .flat_map(|l| l.split("=>").next().unwrap().split('|'))
        .map(|s| s.trim().trim_matches('"'))
        .collect();
    assert_eq!(arms, table);
    let rights = &src[src.find("const EXPORT_RIGHTS").expect("EXPORT_RIGHTS")..];
    let rights = &rights[..rights.find("];").unwrap()];
    for k in table {
        assert_eq!(rights.matches(&format!("\"{k}\"")).count(), 1, "{k}");
    }
}

#[tokio::test]
async fn pay_014_the_pit_files_follow_the_pit_report_right() {
    let api = Api::setup("pgv05-tncn").await;
    payroll(&api).await;
    grant(
        &api,
        "KTTH",
        &[("payroll", 17), ("pit_reports", 0), ("reports", 17)],
    )
    .await;
    grant(
        &api,
        "KTTT",
        &[("payroll", 0), ("pit_reports", 17), ("reports", 17)],
    )
    .await;
    let (a, b) = (user(&api, "a", "KTTH").await, user(&api, "b", "KTTT").await);
    for (who, want) in [(&a, StatusCode::FORBIDDEN), (&b, StatusCode::OK)] {
        for path in [
            "payroll/pit-qtt?year=2026",
            "reports/export/qtt05?from=2026-01-01&to=2026-12-31",
            "reports/export/kk05?from=2026-01-01&to=2026-01-31",
        ] {
            let (s, _, _) = who.bytes("GET", &format!("/api/v1/{path}"), None).await;
            assert_eq!(s, want, "{path}");
        }
    }
}

fn source(path: &str) -> String {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::read_to_string(crates.join(path)).unwrap()
}

async fn sell(api: &Api, day: &str, number: &str, amount: i64) {
    api.ok(
        "POST",
        "/api/v1/trade/sales",
        Some(
            json!({ "date": day, "partner": "KH1", "settlement": "credit",
        "invoice": { "form_no": "1", "series": "C26TBB", "number": number, "date": day },
        "lines": [{ "description": "Dịch vụ", "amount": amount, "vat_code": "10" }] }),
        ),
    )
    .await;
}

async fn customer(api: &Api) {
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(
            json!({ "code": "KH1", "name": "Khách 1", "kind": "customer",
        "tax_code": "0309876543" }),
        ),
    )
    .await;
}

fn total_count(h: &HeaderMap) -> Option<&str> {
    h.get("x-total-count").and_then(|v| v.to_str().ok())
}

#[tokio::test]
async fn rep_005_sec_008_tax_files_are_for_the_whole_company_or_name_the_branches() {
    let api = Api::setup("pgv05-cn").await;
    customer(&api).await;
    for c in ["CN1", "CN2"] {
        api.ok(
            "POST",
            "/api/v1/branches",
            Some(json!({ "code": c, "name": format!("Chi nhánh {c}") })),
        )
        .await;
    }
    sell(&api, "2026-01-10", "0000201", 7_654_321).await;
    for kind in ["gtgt01", "vat-output", "s61"] {
        let path = format!("/api/v1/reports/export/{kind}?{JAN}&branch=CN1");
        let (s, body, _) = api.bytes("GET", &path, None).await;
        assert_eq!(s, StatusCode::OK);
        let t = readable(&body);
        assert!(
            t.contains("765432") && !t.contains("chi nhánh CN1"),
            "{kind}: thiếu số toàn công ty"
        );
    }
    let (_, body, _) = api
        .bytes(
            "GET",
            &format!("/api/v1/reports/export/journal?{JAN}&branch=CN1"),
            None,
        )
        .await;
    let t = readable(&body);
    assert!(!t.contains("7654321") && t.contains("chi nhánh CN1"));
}

#[tokio::test]
async fn rep_004_closing_entries_made_by_hand_do_not_empty_the_profit_reports() {
    let (auto, hand) = (Api::setup("pgv05-kc1").await, Api::setup("pgv05-kc2").await);
    for api in [&auto, &hand] {
        post(
            api,
            "PKT",
            "2026-01-10",
            vec![line("111", "511", 10_000_000)],
        )
        .await;
        post(
            api,
            "PKT",
            "2026-01-11",
            vec![line("521", "111", 1_000_000)],
        )
        .await;
        post(
            api,
            "PKT",
            "2026-01-12",
            vec![line("6428", "111", 4_000_000)],
        )
        .await;
    }
    auto.ok(
        "POST",
        "/api/v1/closing",
        Some(json!({ "from": "2026-01-01", "to": "2026-01-31" })),
    )
    .await;
    post(
        &hand,
        "PKT",
        "2026-01-31",
        vec![
            line("511", "521", 1_000_000),
            line("511", "911", 9_000_000),
            line("911", "6428", 4_000_000),
            line("911", "4212", 5_000_000),
        ],
    )
    .await;
    for path in [
        format!("reports/management/pnl?{JAN}"),
        "reports/dashboard?as_of=2026-01-31&months=1".to_owned(),
        format!("reports/management/compare?{JAN}&prefix=5"),
        format!("reports/management/compare?{JAN}&prefix=6"),
        format!("reports/by-dimension?{JAN}&kind=department&prefix=6"),
        format!("reports/management/cross?{JAN}&prefix=6"),
        format!("reports/statements/B02?{JAN}"),
        format!("reports/statements/B03G?{JAN}"),
        format!("reports/notes-b09?{JAN}"),
    ] {
        let path = format!("/api/v1/{path}");
        assert_eq!(
            hand.ok("GET", &path, None).await,
            auto.ok("GET", &path, None).await,
            "{path}"
        );
    }
    let pnl = hand
        .ok(
            "GET",
            &format!("/api/v1/reports/management/pnl?{JAN}"),
            None,
        )
        .await
        .to_string();
    assert!(pnl.contains("5000000"), "{pnl}");
}

#[test]
fn rep_010_reports_read_one_snapshot() {
    for f in [
        "handlers_books.rs",
        "handlers_books/notes.rs",
        "handlers_export.rs",
        "handlers_taxxml.rs",
        "handlers_vat.rs",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../vab-api/src")
            .join(f);
        let Ok(src) = std::fs::read_to_string(path) else {
            continue;
        };
        let flat: String = src.split_whitespace().collect();
        let mut at = 0;
        while let Some(i) = flat[at..]
            .find("(&cx.db,")
            .or_else(|| flat[at..].find(",&cx.db,"))
        {
            let start = at + i;
            let name: String = flat[..start]
                .chars()
                .rev()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let name: String = name.chars().rev().collect();
            assert!(
                name.starts_with("pre_close"),
                "{f}: {name} đọc nhiều ảnh chụp"
            );
            at = start + 1;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rep_010_books_stay_balanced_while_someone_posts() {
    let api = std::sync::Arc::new(Api::setup("pgv05-anh").await);
    customer(&api).await;
    let kh = object(&api, "KH1").await;
    let w = api.clone();
    let writer = tokio::spawn(async move {
        for _ in 0..120 {
            let mut l = line("131", "511", 1000);
            l["debit_object"] = json!(kh);
            post(&w, "PKT", "2026-03-05", vec![l]).await;
        }
    });
    let mut n = 0;
    while !writer.is_finished() || n < 20 {
        let b = api
            .ok(
                "GET",
                "/api/v1/reports/ledger?account=131&from=2026-01-01&to=2026-12-31",
                None,
            )
            .await;
        let rows: i64 = b["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["debit"].as_i64().unwrap())
            .sum();
        assert_eq!(b["close_debit"], json!(rows));
        let t = api
            .ok(
                "GET",
                "/api/v1/reports/trial-balance?from=2026-01-01&to=2026-12-31",
                None,
            )
            .await;
        assert_eq!(t["balanced"], json!(true), "{}", t["totals"]);
        n += 1;
    }
    writer.await.unwrap();
}

#[tokio::test]
async fn rep_013_a_saved_statement_keeps_the_branch_it_was_read_for() {
    let api = Api::setup("pgv05-luu").await;
    api.ok(
        "POST",
        "/api/v1/branches",
        Some(json!({ "code": "CN1", "name": "Chi nhánh 1" })),
    )
    .await;
    post(
        &api,
        "PKT",
        "2026-01-05",
        vec![line("112", "4118", 1_000_000)],
    )
    .await;
    let range = json!({ "from": "2026-01-01", "to": "2026-01-31" });
    let mut with_branch = range.clone();
    with_branch["branch"] = json!("CN1");
    let seen = api
        .ok(
            "GET",
            &format!("/api/v1/reports/statements/B01?{JAN}&branch=CN1"),
            None,
        )
        .await;
    for (path, body) in [("B01?branch=CN1", range.clone()), ("B01", with_branch)] {
        let r = api
            .ok(
                "POST",
                &format!("/api/v1/reports/statements/{path}"),
                Some(body),
            )
            .await;
        assert_eq!(r["result"]["rows"], seen["rows"], "{path}");
        let saved = api
            .ok(
                "GET",
                &format!(
                    "/api/v1/reports/statement-runs/{}",
                    r["run_id"].as_str().unwrap()
                ),
                None,
            )
            .await;
        assert_eq!(saved["result"]["rows"], seen["rows"]);
        assert!(
            saved["run"]["params_json"]
                .as_str()
                .unwrap()
                .contains("\"branch\":\"CN1\""),
            "{saved}"
        );
    }
    let whole = api
        .ok("POST", "/api/v1/reports/statements/B01", Some(range))
        .await;
    assert!(whole.to_string().contains("1000000"));
    let (s, _) = api
        .json(
            "POST",
            "/api/v1/reports/statements/B01",
            Some(json!({ "from": "2026-01-01", "to": "2026-01-31", "branch": "KHONGCO" })),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn rep_020_the_signing_day_is_the_day_in_vietnam() {
    let api = Api::setup("pgv05-xml").await;
    let (s, body, _) = api
        .bytes(
            "GET",
            &format!("/api/v1/reports/tax-xml/gtgt01?{JAN}&signer=A"),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let day = vab_domain::dates::business_today().to_string();
    assert!(readable(&body).contains(&day), "thiếu ngày {day}");
    assert!(!source("vab-api/src/handlers_taxxml.rs").contains("now_utc"));
}

#[tokio::test]
async fn gl_012_the_rate_adjustment_of_cash_paid_out_is_not_a_cash_flow() {
    let api = Api::setup("pgv05-tygia").await;
    api.ok(
        "PUT",
        "/api/v1/company",
        Some(
            json!({ "name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
        "foreign_enabled": true }),
        ),
    )
    .await;
    let rate = |d: &str, r: &str| json!({ "currency": "USD", "date": d, "rate": r });
    api.ok(
        "POST",
        "/api/v1/currencies",
        Some(json!({ "code": "USD", "name": "Đô la Mỹ", "minor_units": 2 })),
    )
    .await;
    api.ok(
        "PUT",
        "/api/v1/exchange-rates",
        Some(rate("2026-01-02", "25000")),
    )
    .await;
    api.ok(
        "PUT",
        "/api/v1/exchange-rates",
        Some(rate("2026-01-20", "27000")),
    )
    .await;
    let usd = |ty: &str, d: &str, dr: &str, cr: &str, cents: i64| {
        json!({ "voucher_type": ty, "voucher_date": d, "posting_date": d, "memo": "usd", "currency": "USD",
            "lines": [{ "debit_code": dr, "credit_code": cr, "original": cents }] })
    };
    for v in [
        usd("BC", "2026-01-02", "112", "711", 10_000),
        usd("BC", "2026-01-20", "112", "711", 10_000),
    ] {
        api.ok("POST", "/api/v1/vouchers/save-and-post", Some(v))
            .await;
    }
    api.ok(
        "PUT",
        "/api/v1/fx-issue/method",
        Some(json!({ "method": "specific_identification" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(usd("PKT", "2026-01-25", "156", "112", 5_000)),
    )
    .await;
    api.ok(
        "PUT",
        "/api/v1/fx-issue/method",
        Some(json!({ "method": "weighted_average" })),
    )
    .await;
    let r = api
        .ok(
            "POST",
            "/api/v1/fx-issue",
            Some(json!({ "from": "2026-01-01", "to": "2026-01-31" })),
        )
        .await;
    assert!(
        !r["adjust"].as_array().unwrap().is_empty(),
        "phải có bút toán điều chỉnh: {r}"
    );
    let b03 = api
        .ok(
            "GET",
            &format!("/api/v1/reports/statements/B03?{JAN}"),
            None,
        )
        .await;
    let v = |code: &str| {
        b03["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["code"] == code)
            .unwrap()["values"][0]
            .as_i64()
            .unwrap()
    };
    assert_eq!((v("27"), v("04")), (0, 0), "{b03}");
    assert_ne!(v("61"), 0);
    let l = api
        .ok(
            "GET",
            &format!("/api/v1/cash-items/lines?cash_item=ch%C6%B0a%20g%E1%BA%AFn&{JAN}"),
            None,
        )
        .await;
    assert_eq!(
        l["rows"].as_array().unwrap().len(),
        3,
        "chỉ ba chứng từ tiền, không có dòng điều chỉnh: {l}"
    );
}

async fn close_check(api: &Api, month: &str, code: &str) -> Value {
    let id = period(api, month).await;
    let r = api
        .ok(
            "GET",
            &format!("/api/v1/periods/{id}/pre-close-check"),
            None,
        )
        .await;
    r["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["code"] == code)
        .unwrap_or_else(|| panic!("không có mục {code}: {r}"))
        .clone()
}

async fn lock(api: &Api, month: &str, body: Value) -> (StatusCode, Value) {
    let id = period(api, month).await;
    api.json("POST", &format!("/api/v1/periods/{id}/lock"), Some(body))
        .await
}

#[tokio::test]
async fn stock_014_a_period_with_uncosted_issues_is_not_locked() {
    let api = Api::setup("pgv05-kho").await;
    assert_eq!(
        close_check(&api, "2026-01", "PC-13").await["outcome"],
        "skip"
    );
    assert_eq!(
        close_check(&api, "2026-01", "PC-14").await["outcome"],
        "skip"
    );
    for w in ["K1", "K2"] {
        api.ok(
            "POST",
            "/api/v1/stock/warehouses",
            Some(json!({ "code": w, "name": w })),
        )
        .await;
    }
    api.ok(
        "POST",
        "/api/v1/stock/items",
        Some(json!({ "code": "H1", "name": "Hàng", "unit": "cái",
        "method": "moving_average", "inventory_account": "156", "cogs_account": "632" })),
    )
    .await;
    post(
        &api,
        "PKT",
        "2026-01-02",
        vec![line("111", "4118", 50_000_000)],
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/stock/receipts",
        Some(
            json!({ "item": "H1", "warehouse": "K1", "date": "2026-01-05",
        "qty": "100", "amount": 1_000_000, "counter_account": "111", "memo": "" }),
        ),
    )
    .await;
    for day in ["2026-01-10", "2026-01-11", "2026-01-12"] {
        api.ok(
            "POST",
            "/api/v1/stock/issues",
            Some(
                json!({ "item": "H1", "warehouse": "K1", "date": day, "qty": "5",
            "memo": "" }),
            ),
        )
        .await;
    }
    let c = close_check(&api, "2026-01", "PC-13").await;
    assert_eq!(
        (&c["level"], &c["outcome"]),
        (&json!("block"), &json!("fail")),
        "{c}"
    );
    assert!(
        c["message"]
            .as_str()
            .unwrap()
            .starts_with("Còn 3 phiếu xuất chưa tính giá vốn trong tháng 01/2026."),
        "{c}"
    );
    assert!(c["details"][0].as_str().unwrap().contains("H1"), "{c}");
    let (s, e) = lock(&api, "2026-01", json!({ "reason": "đã xem" })).await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::CONFLICT, Some("pre_close_blocked")),
        "{e}"
    );
    assert!(
        e["message_vi"]
            .as_str()
            .unwrap()
            .contains("Còn 3 phiếu xuất chưa tính giá vốn"),
        "{e}"
    );
    api.ok(
        "POST",
        "/api/v1/stock/costing",
        Some(json!({ "to": "2026-01-31" })),
    )
    .await;
    assert_eq!(close_check(&api, "2026-01", "PC-13").await["outcome"], "ok");
    assert_eq!(close_check(&api, "2026-01", "PC-14").await["outcome"], "ok");
    post(&api, "PKT", "2026-01-20", vec![line("156", "111", 77_000)]).await;
    let c = close_check(&api, "2026-01", "PC-14").await;
    assert_eq!(
        (&c["level"], &c["outcome"]),
        (&json!("warn"), &json!("fail")),
        "{c}"
    );
    assert!(
        c["details"][0]
            .as_str()
            .unwrap()
            .contains("lệch 77.000 đồng"),
        "{c}"
    );
    api.ok(
        "POST",
        "/api/v1/stock/transfers",
        Some(
            json!({ "item": "H1", "from_warehouse": "K1", "to_warehouse": "K2",
        "date": "2026-02-06", "qty": "8", "memo": "" }),
        ),
    )
    .await;
    let c = close_check(&api, "2026-02", "PC-13").await;
    assert_eq!(c["outcome"], "fail", "{c}");
    assert!(c["message"].as_str().unwrap().contains("chuyển kho"), "{c}");
}

#[tokio::test]
async fn gl_018_019_asset_004_the_new_checks_only_warn() {
    let api = Api::setup("pgv05-kiem").await;
    post(
        &api,
        "PKT",
        "2026-02-02",
        vec![line("111", "4118", 90_000_000)],
    )
    .await;
    for code in ["PC-15", "PC-16", "PC-17", "PC-18", "PC-19"] {
        assert_eq!(
            close_check(&api, "2026-01", code).await["outcome"],
            "ok",
            "{code}"
        );
    }
    let c = close_check(&api, "2026-03", "PC-15").await;
    assert_eq!(
        (&c["level"], &c["outcome"], &c["details"][0]),
        (
            &json!("warn"),
            &json!("fail"),
            &json!("Tháng 01/2026 chưa khóa")
        ),
        "{c}"
    );
    api.ok(
        "POST",
        "/api/v1/assets",
        Some(
            json!({ "code": "TS1", "name": "Máy", "kind": "fixed", "cost_account": "211",
        "credit_account": "2141", "expense_account": "6428", "cost": 60_000_000, "life_months": 60,
        "in_service": "2026-01-05" }),
        ),
    )
    .await;
    let c = close_check(&api, "2026-02", "PC-18").await;
    assert_eq!(c["details"], json!(["TS1: 1.000.000 đồng"]), "{c}");
    api.ok(
        "POST",
        "/api/v1/assets/runs",
        Some(json!({ "month": "2026-02" })),
    )
    .await;
    assert_eq!(close_check(&api, "2026-02", "PC-18").await["outcome"], "ok");
    employee(&api, "NV1", "Tran Binh", PAY_BINH).await;
    let c = close_check(&api, "2026-02", "PC-19").await;
    assert_eq!(
        (&c["level"], &c["outcome"]),
        (&json!("warn"), &json!("fail")),
        "{c}"
    );
    let run = api
        .ok(
            "POST",
            "/api/v1/payroll/runs",
            Some(json!({ "month": "2026-02", "note": "" })),
        )
        .await["id"]
        .as_i64()
        .unwrap();
    assert!(
        close_check(&api, "2026-02", "PC-19").await["message"]
            .as_str()
            .unwrap()
            .contains("nháp")
    );
    api.ok(
        "POST",
        &format!("/api/v1/payroll/runs/{run}/post"),
        Some(json!({})),
    )
    .await;
    assert_eq!(close_check(&api, "2026-02", "PC-19").await["outcome"], "ok");
}

#[tokio::test]
async fn gl_005_a_balance_left_on_911_blocks_the_last_period() {
    let api = Api::setup("pgv05-911").await;
    post(
        &api,
        "PKT",
        "2026-12-05",
        vec![line("111", "511", 1_000_000)],
    )
    .await;
    post(
        &api,
        "PKT",
        "2026-12-31",
        vec![line("511", "911", 1_000_000)],
    )
    .await;
    let c = close_check(&api, "2026-12", "PC-08").await;
    assert_eq!(c["outcome"], "fail", "{c}");
    assert!(
        c["message"]
            .as_str()
            .unwrap()
            .contains("TK 911 còn số dư Có 1.000.000 đồng"),
        "{c}"
    );
    post(
        &api,
        "PKT",
        "2026-12-31",
        vec![line("911", "4212", 1_000_000)],
    )
    .await;
    assert_eq!(close_check(&api, "2026-12", "PC-08").await["outcome"], "ok");
}

#[tokio::test]
async fn gl_021_a_rate_of_another_day_is_reported() {
    let api = Api::setup("pgv05-tygiaky").await;
    api.ok(
        "PUT",
        "/api/v1/company",
        Some(
            json!({ "name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
        "foreign_enabled": true }),
        ),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/currencies",
        Some(json!({ "code": "USD", "name": "Đô la Mỹ", "minor_units": 2 })),
    )
    .await;
    api.ok(
        "PUT",
        "/api/v1/exchange-rates",
        Some(json!({ "currency": "USD", "date": "2026-03-02", "rate": "25000" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(json!({ "voucher_type": "BC", "voucher_date": "2026-03-02",
        "posting_date": "2026-03-02", "memo": "usd", "currency": "USD",
        "lines": [{ "debit_code": "112", "credit_code": "711", "original": 10_000 }] })),
    )
    .await;
    let c = close_check(&api, "2026-03", "PC-07").await;
    assert_eq!(
        (&c["level"], &c["outcome"]),
        (&json!("warn"), &json!("fail")),
        "{c}"
    );
    assert!(
        c.to_string()
            .contains("USD: tỷ giá đang dùng là của ngày 02/03/2026"),
        "{c}"
    );
    api.ok(
        "PUT",
        "/api/v1/exchange-rates",
        Some(json!({ "currency": "USD", "date": "2026-03-31", "rate": "25000" })),
    )
    .await;
    assert_eq!(close_check(&api, "2026-03", "PC-07").await["outcome"], "ok");
}

#[tokio::test]
async fn web_012_warnings_must_be_acknowledged_before_locking() {
    let api = Api::setup("pgv05-khoa").await;
    let (s, e) = lock(&api, "2026-01", json!({})).await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::CONFLICT, Some("pre_close_warnings")),
        "{e}"
    );
    assert!(
        e["details"]["warnings"]
            .as_array()
            .is_some_and(|w| !w.is_empty() && w[0]["code"].is_string()),
        "{e}"
    );
    let (s, e) = lock(&api, "2026-01", json!({ "acknowledged": true })).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    let (s, e) = lock(&api, "2026-02", json!({ "reason": "Đã xem các cảnh báo" })).await;
    assert_eq!(s, StatusCode::OK, "{e}");
}

#[tokio::test]
async fn api_003_the_voucher_list_says_when_it_is_cut() {
    let api = Api::setup("pgv05-cat").await;
    for i in 0..5 {
        post(
            &api,
            "PKT",
            "2026-01-05",
            vec![line("111", "511", 1000 + i)],
        )
        .await;
    }
    for (q, total, cut) in [
        ("limit=3", "5", true),
        ("limit=3&offset=3", "5", false),
        ("limit=2&offset=1", "5", true),
        ("", "5", false),
    ] {
        let (s, _, h) = api
            .bytes("GET", &format!("/api/v1/vouchers?{q}"), None)
            .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(
            (total_count(&h), h.contains_key("x-truncated")),
            (Some(total), cut),
            "{q}"
        );
    }
}

#[tokio::test]
async fn perf_001_the_page_read_in_sql_equals_the_page_cut_in_memory() {
    let api = Api::setup("pgv05-luoi").await;
    for (i, (ty, dr, cr)) in [
        ("PT", "111", "511"),
        ("PC", "6428", "111"),
        ("PKT", "131", "511"),
        ("BN", "6428", "112"),
    ]
    .iter()
    .cycle()
    .take(37)
    .enumerate()
    {
        let day = format!("2026-0{}-{:02}", 1 + i % 3, 1 + (i * 7) % 28);
        let mut lines = vec![line(dr, cr, 1000 * (1 + (i as i64 * 13) % 9))];
        if *dr == "131" {
            if i == 2 {
                customer(&api).await;
            }
            lines[0]["debit_object"] = json!(object(&api, "KH1").await);
        }
        if i % 5 == 0 {
            lines.push(line(dr, cr, 77));
            if *dr == "131" {
                lines[1] = line("111", "511", 77);
            }
        }
        let path = if i % 4 == 3 {
            "/api/v1/vouchers"
        } else {
            "/api/v1/vouchers/save-and-post"
        };
        api.ok(
            "POST",
            path,
            Some(
                json!({ "voucher_type": ty, "voucher_date": day, "posting_date": day,
            "memo": format!("phiếu {i}"), "lines": lines }),
            ),
        )
        .await;
    }
    let always =
        "filter=%5B%7B%22field%22%3A%22total%22%2C%22op%22%3A%22gte%22%2C%22value%22%3A0%7D%5D";
    for q in [
        "limit=10",
        "limit=10&offset=10",
        "limit=10&offset=30",
        "limit=10&offset=100",
        "limit=7&sort=voucher_no:asc",
        "limit=7&sort=total:desc,voucher_no:desc",
        "limit=7&offset=7&sort=total:asc",
        "limit=9&sort=voucher_type:desc,posting_date:asc",
        "limit=9&status=waiting",
        "limit=9&status=posted&offset=9",
        "limit=9&status=draft",
        "limit=9&types=PC,BN",
        "limit=9&from=2026-02-01&to=2026-02-28",
        "limit=9&sort=status:asc,voucher_date:desc",
        "limit=5&types=KHONG",
    ] {
        let fast = api
            .ok("GET", &format!("/api/v1/vouchers/grid?{q}"), None)
            .await;
        let slow = api
            .ok("GET", &format!("/api/v1/vouchers/grid?{q}&{always}"), None)
            .await;
        assert_eq!(fast, slow, "{q}");
    }
}

#[tokio::test]
async fn trade_026_expired_rates_come_with_their_last_day() {
    let api = Api::setup("pgv05-thue").await;
    let day = "date=2030-01-01";
    let now = api
        .ok("GET", &format!("/api/v1/vat-rates?{day}"), None)
        .await;
    let all = api
        .ok(
            "GET",
            &format!("/api/v1/vat-rates?{day}&with_expired=1"),
            None,
        )
        .await;
    let (now, all) = (now.as_array().unwrap(), all.as_array().unwrap());
    assert!(now.iter().all(|r| r.get("valid_to").is_none()));
    assert_eq!(&all[..now.len()], &now[..]);
    let gone = &all[now.len()..];
    assert!(
        gone.iter()
            .any(|r| r["code"] == "8" && r["valid_to"].as_str().unwrap() < "2030-01-01"),
        "{gone:?}"
    );
}

#[tokio::test]
async fn gov_001_every_file_says_how_far_its_form_was_checked() {
    let api = Api::setup("pgv05-muc").await;
    api.ok("POST", "/api/v1/bank-accounts",
        Some(json!({ "code": "NH1", "bank_name": "Ngân hàng", "number": "123", "gl_account": "112" }))).await;
    let bank = api.ok("GET", "/api/v1/bank-accounts", None).await[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for kind in KINDS {
        let (s, body, _) = api
            .bytes(
                "GET",
                &format!(
                    "/api/v1/reports/export/{kind}?from=2026-01-01&to=2026-03-31&account=111\
            &gl_account=111&bank_account={bank}&kind=department"
                ),
                None,
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{kind}");
        let text = readable(&body);
        assert!(
            ["DRAFT", "đối chiếu ngày", "hưa đối chiếu"]
                .iter()
                .any(|m| text.contains(m)),
            "{kind} không ghi mức đối chiếu"
        );
    }
}
