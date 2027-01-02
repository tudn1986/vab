use crate::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::Date;
use time::macros::date;
use vab_app::branch::{BranchInput, BranchPick};
use vab_app::cash_item::{CashItemInput, CashItemPick};
use vab_app::dimensions::NewDimensionInput;
use vab_app::drill::{DetailQuery, NONE};
use vab_app::input::{UpdateAccountInput, VoucherLineInput};
use vab_domain::{DimKind, Dims, VoucherId};
use vab_reports::books::{ObjectBook, object_books};
use vab_reports::dimension::by_dimension;
use vab_reports::drill::detail_report;
use vab_reports::management::{cross, two_way};
use vab_testkit::*;

const FROM: Date = date!(2026 - 03 - 01);
const TO: Date = date!(2026 - 03 - 31);

fn some(s: &str) -> Option<String> {
    Some(if s.is_empty() { NONE } else { s }.to_owned())
}

async fn post(env: &TestEnv, ty: &str, d: Date, l: VoucherLineInput) -> VoucherId {
    env.db
        .save_and_post(&env.admin, &voucher(ty, d, vec![l]), None)
        .await
        .expect("post")
        .voucher
        .id
}

async fn dim(env: &TestEnv, kind: DimKind, code: &str) -> vab_domain::DimId {
    env.db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind,
                code: code.into(),
                name: format!("Tên {code}"),
                note: String::new(),
            },
        )
        .await
        .expect("dimension")
        .id
}

async fn books(env: &TestEnv, q: &DetailQuery) -> Vec<ObjectBook> {
    object_books(env.db.detail_lines(q, true).await.expect("lines"), q.from)
}

fn sums(b: &ObjectBook) -> (i64, i64, i64, i64) {
    (
        b.opening,
        b.rows.iter().map(|r| r.debit).sum(),
        b.rows.iter().map(|r| r.credit).sum(),
        b.closing,
    )
}

async fn debts(env: &TestEnv) {
    let id = env.account("131").await;
    env.db
        .catalog_ops()
        .update_account(
            &env.admin,
            id,
            &UpdateAccountInput {
                name: "Phải thu của khách hàng".into(),
                nature: "both".into(),
                is_contra: false,
                object_kind: None,
                track_fx: false,
                dim_required: vec![],
            },
        )
        .await
        .expect("131");
    let k1 = env.object("KH1", "customer").await;
    let k2 = env.object("KH2", "customer").await;
    let hd = dim(env, DimKind::Contract, "HD1").await;
    let sale = |o, d, amt, dims: Dims| {
        let mut l = line("131", "511", amt);
        l.debit_object = o;
        l.dims = dims;
        (d, l)
    };
    let with = Dims {
        contract: Some(hd),
        ..Default::default()
    };
    for (d, l) in [
        sale(Some(k1), date!(2026 - 01 - 05), 1_000_000, Dims::default()),
        sale(Some(k1), date!(2026 - 03 - 05), 500_000, with),
        sale(Some(k2), date!(2026 - 03 - 08), 700_000, with),
        sale(None, date!(2026 - 03 - 09), 40_000, Dims::default()),
    ] {
        post(env, "PKT", d, l).await;
    }
    let mut pay = line("112", "131", 1_200_000);
    pay.credit_object = Some(k1);
    post(env, "PKT", date!(2026 - 03 - 20), pay).await;
    let mut ahead = line("112", "131", 900_000);
    ahead.credit_object = Some(k2);
    post(env, "PKT", date!(2026 - 03 - 21), ahead).await;
}

#[tokio::test]
async fn every_debt_summary_row_equals_the_detail_behind_it() {
    let env = env_with(false).await;
    let a = &env.admin;
    debts(&env).await;
    let base = DetailQuery::new(vec!["131".into()], FROM, TO);
    let all = env.db.partner_balances(a, "131", FROM, TO).await.unwrap();
    let detail = books(&env, &base).await;
    assert_eq!(all.rows.len(), 3);
    assert_eq!(detail.len(), 3, "kể cả phần chưa gắn đối tượng");
    let mut checked = 0;
    for group in [
        None,
        Some("contract"),
        Some("project"),
        Some("order"),
        Some("buyer"),
    ] {
        let sum = env
            .db
            .partner_balances_by(a, "131", FROM, TO, group)
            .await
            .unwrap();
        for r in &sum.rows {
            let mut q = base.clone();
            q.object = some(&r.object_code);
            match group {
                Some("contract") => q.contract = some(&r.group_code),
                Some("project") => q.project = some(&r.group_code),
                Some("order") => q.order = some(&r.group_code),
                Some("buyer") => q.buyer = some(&r.group_code),
                _ => {}
            }
            let b = books(&env, &q).await;
            assert_eq!(b.len(), 1, "{group:?} {r:?}");
            assert_eq!(
                sums(&b[0]),
                (
                    r.opening_debit - r.opening_credit,
                    r.debit,
                    r.credit,
                    r.closing_debit - r.closing_credit
                ),
                "{group:?} {}",
                r.object_code
            );
            checked += 1;
        }
    }
    assert!(checked >= 14, "{checked}");
    let snap = env.db.ledger_snapshot().await.unwrap();
    let two = two_way(&snap, FROM, TO, false).await.unwrap();
    let k1 = two.rows.iter().find(|r| r.object_code == "KH1").unwrap();
    assert_eq!(k1.receivable_close, 300_000);
}

#[tokio::test]
async fn ageing_equals_the_open_invoices_and_reports_what_has_no_partner() {
    let env = env_with(false).await;
    let a = &env.admin;
    debts(&env).await;
    let aging = env
        .db
        .partner_aging(a, "131", TO, None, None)
        .await
        .unwrap();
    let inv = env.db.debt_invoices("131", TO, None).await.unwrap();
    for r in &aging.rows {
        let open: i64 = inv
            .rows
            .iter()
            .filter(|x| x.partner == r.object_code)
            .map(|x| x.open)
            .sum();
        let ahead: i64 = inv
            .prepaid
            .iter()
            .filter(|x| x.partner == r.object_code)
            .map(|x| x.amount)
            .sum();
        assert_eq!((open, ahead), (r.open, r.unapplied), "{}", r.object_code);
        let one = env
            .db
            .debt_invoices("131", TO, Some(&r.object_code))
            .await
            .unwrap();
        assert_eq!((one.total_open, one.total_prepaid), (open, ahead));
    }
    assert_eq!(
        (inv.total_open, inv.total_prepaid),
        (aging.total.open, aging.total.unapplied)
    );
    assert_eq!(aging.unassigned, 40_000);
    let k1: Vec<_> = inv.rows.iter().filter(|x| x.partner == "KH1").collect();
    assert_eq!(k1.len(), 1);
    assert_eq!(
        (k1[0].amount, k1[0].paid, k1[0].open, k1[0].date.as_str()),
        (500_000, 200_000, 300_000, "2026-03-05")
    );
    assert!(k1[0].voucher_id.is_some());
    assert_eq!(
        env.db
            .debt_invoices("111", TO, None)
            .await
            .expect_err("account")
            .code,
        "invalid_input"
    );
}

#[tokio::test]
async fn debts_follow_the_branch_being_viewed() {
    let env = env_with(false).await;
    let a = &env.admin;
    let k = env.object("KH1", "customer").await;
    env.db
        .branch()
        .save_branch(
            a,
            &BranchInput {
                id: None,
                code: "CN1".into(),
                name: "Chi nhánh 1".into(),
                parent: String::new(),
                independent: false,
                tax_code: String::new(),
                address: String::new(),
                note: String::new(),
                active: true,
            },
        )
        .await
        .unwrap();
    let sale = |amt| {
        let mut l = line("131", "511", amt);
        l.debit_object = Some(k);
        l
    };
    post(&env, "PKT", date!(2026 - 03 - 05), sale(100_000)).await;
    env.db
        .set_current_branch(
            a,
            &BranchPick {
                branch: "CN1".into(),
            },
        )
        .await
        .unwrap();
    post(&env, "PKT", date!(2026 - 03 - 06), sale(250_000)).await;
    let scoped = env.db.with_branch("CN1", true).await.unwrap();
    for (db, want) in [(&env.db, 350_000), (&scoped, 250_000)] {
        let sum = db.partner_balances(a, "131", FROM, TO).await.unwrap();
        let by = db
            .partner_balances_by(a, "131", FROM, TO, Some("contract"))
            .await
            .unwrap();
        let aging = db.partner_aging(a, "131", TO, None, None).await.unwrap();
        let inv = db.debt_invoices("131", TO, None).await.unwrap();
        let q = DetailQuery::new(vec!["131".into()], FROM, TO);
        let det = object_books(db.detail_lines(&q, true).await.unwrap(), FROM);
        assert_eq!(
            [
                sum.total.closing_debit,
                by.total.closing_debit,
                aging.total.open,
                inv.total_open,
                det[0].closing
            ],
            [want; 5]
        );
    }
}

#[tokio::test]
async fn dimension_reports_equal_the_lines_behind_them_without_the_closing() {
    let env = env_with(false).await;
    let a = &env.admin;
    let kt = dim(&env, DimKind::Department, "KT").await;
    let kd = dim(&env, DimKind::Department, "KD").await;
    let ct = dim(&env, DimKind::Project, "CT1").await;
    for (d, amt, department, project) in [
        (date!(2026 - 02 - 10), 11_000, Some(kt), None),
        (date!(2026 - 03 - 10), 300_000, Some(kt), Some(ct)),
        (date!(2026 - 03 - 11), 200_000, Some(kd), None),
        (date!(2026 - 03 - 12), 50_000, None, Some(ct)),
    ] {
        let mut l = line("6428", "111", amt);
        l.dims = Dims {
            department,
            project,
            ..Default::default()
        };
        post(&env, "PC", d, l).await;
    }
    env.db
        .closing_ops()
        .closing_post(a, date!(2026 - 01 - 01), TO)
        .await
        .expect("closing");
    let snap = env.db.ledger_snapshot().await.unwrap();
    let rep = by_dimension(&snap, DimKind::Department, "6", FROM, TO)
        .await
        .unwrap();
    let x = cross(
        &snap,
        DimKind::Department,
        DimKind::Project,
        "6",
        "debit",
        FROM,
        TO,
    )
    .await
    .unwrap();
    drop(snap);
    let mut q = DetailQuery::new(vec!["6".into()], FROM, TO);
    q.turnover_only = true;
    assert_eq!(rep.groups.len(), 3);
    for g in &rep.groups {
        let mut q = q.clone();
        q.department = some(&g.code);
        let r = detail_report(&q, env.db.detail_lines(&q, false).await.unwrap());
        assert_eq!((r.debit, r.credit, r.opening), (g.debit, g.credit, 0));
        for acc in &g.rows {
            let mut q = q.clone();
            q.accounts = vec![acc.account_code.clone()];
            let r = detail_report(&q, env.db.detail_lines(&q, false).await.unwrap());
            assert_eq!((r.debit, r.credit), (acc.debit, acc.credit));
        }
    }
    let mut cells = 0;
    for row in &x.rows {
        for (col, v) in x.cols.iter().zip(&row.cells) {
            let mut q = q.clone();
            q.department = some(&row.code);
            q.project = some(&col.code);
            let r = detail_report(&q, env.db.detail_lines(&q, false).await.unwrap());
            assert_eq!(r.debit - r.credit, *v, "{} {}", row.code, col.code);
            cells += 1;
        }
    }
    assert!(cells >= 6, "{cells}");
}

#[tokio::test]
async fn cash_item_totals_equal_their_vouchers() {
    let env = env_with(false).await;
    let a = &env.admin;
    let svc = env.db.cash_items();
    svc.save_cash_item(
        a,
        &CashItemInput {
            id: None,
            code: "CHI98".into(),
            name: "Điện nước".into(),
            kind: "chi".into(),
            b03: String::new(),
            note: String::new(),
            active: true,
        },
    )
    .await
    .expect("item");
    let d = date!(2026 - 03 - 10);
    let p1 = env
        .db
        .save_voucher(
            a,
            None,
            &voucher("PC", d, vec![line("6428", "111", 300_000)]),
            None,
        )
        .await
        .expect("draft")
        .voucher
        .id;
    post(&env, "PC", d, line("6428", "111", 70_000)).await;
    post(&env, "PT", d, line("111", "3388", 200_000)).await;
    post(&env, "PKT", d, line("112", "111", 900_000)).await;
    svc.set_voucher_cash_item(
        a,
        p1,
        &CashItemPick {
            item: "CHI98".into(),
        },
    )
    .await
    .expect("pick");
    env.db
        .voucher_action(
            a,
            p1,
            vab_domain::workflow::WorkflowAction::SelfPost,
            "",
            None,
        )
        .await
        .expect("post");
    let sum = svc.cash_item_summary(a, FROM, TO).await.unwrap();
    assert!(sum.len() >= 2, "{sum:?}");
    let mut seen = 0;
    for r in &sum {
        let mut q = DetailQuery::new(vec!["111".into(), "112".into()], FROM, TO);
        q.turnover_only = true;
        q.cash_item = some(&r.code);
        let rep = detail_report(&q, env.db.detail_lines(&q, false).await.unwrap());
        assert_eq!((rep.debit, rep.credit), (r.receipts, r.payments), "{r:?}");
        seen += rep.rows.len();
    }
    assert_eq!(seen, 3);
}

#[tokio::test]
async fn the_endpoints_answer_and_refuse_bad_filters() {
    let api = Api::setup("drill").await;
    let accounts = api.ok("GET", "/api/v1/accounts", None).await;
    let id = accounts
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["code"] == "131")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let free = json!({ "name": "Phải thu của khách hàng", "nature": "both", "is_contra": false, "track_fx": false });
    api.ok("PUT", &format!("/api/v1/accounts/{id}"), Some(free))
        .await;
    let v = json!({
        "voucher_type": "PKT", "voucher_date": "2026-03-05", "posting_date": "2026-03-05", "memo": "Bán hàng",
        "lines": [{ "debit_code": "131", "credit_code": "511", "amount": 40000, "memo": "Bán hàng" }]
    });
    let (s, r) = api
        .json("POST", "/api/v1/vouchers/save-and-post", Some(v))
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let range = "from=2026-03-01&to=2026-03-31";
    let b = api
        .ok(
            "GET",
            &format!("/api/v1/reports/debt-detail?account=131&{range}"),
            None,
        )
        .await;
    assert_eq!(b[0]["object_code"], "");
    assert_eq!(b[0]["object_name"], "Chưa gắn đối tượng");
    assert_eq!(b[0]["closing"], 40000);
    let l = api
        .ok(
            "GET",
            &format!("/api/v1/reports/detail-lines?account=131,511&{range}"),
            None,
        )
        .await;
    assert_eq!(
        (l["debit"].as_i64(), l["closing"].as_i64()),
        (Some(40000), Some(0))
    );
    let i = api
        .ok(
            "GET",
            "/api/v1/reports/debt-invoices?account=131&as_of=2026-03-31",
            None,
        )
        .await;
    assert_eq!(i["total_open"], 0);
    api.ok(
        "GET",
        &format!("/api/v1/cash-items/lines?cash_item=CHI02&{range}"),
        None,
    )
    .await;
    for bad in [
        format!("/api/v1/reports/debt-detail?account=111&{range}"),
        format!("/api/v1/reports/debt-detail?{range}"),
        format!("/api/v1/reports/detail-lines?account=1%25&{range}"),
        "/api/v1/reports/detail-lines?from=2026-04-01&to=2026-03-31".to_owned(),
        format!("/api/v1/cash-items/lines?{range}"),
    ] {
        let (s, e) = api.json("GET", &bad, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad} {e}");
    }
}

#[tokio::test]
async fn every_month_of_the_income_report_equals_its_lines() {
    let env = env_with(false).await;
    let a = &env.admin;
    for (d, debit, credit, amt) in [
        (date!(2026 - 01 - 10), "111", "511", 5_000_000),
        (date!(2026 - 01 - 12), "521", "111", 200_000),
        (date!(2026 - 01 - 15), "632", "111", 2_000_000),
        (date!(2026 - 02 - 10), "111", "515", 90_000),
        (date!(2026 - 02 - 11), "6358", "111", 40_000),
        (date!(2026 - 02 - 12), "6418", "111", 300_000),
        (date!(2026 - 03 - 12), "6428", "111", 400_000),
        (date!(2026 - 03 - 13), "111", "711", 70_000),
        (date!(2026 - 03 - 14), "811", "111", 30_000),
        (date!(2026 - 03 - 15), "82111", "111", 100_000),
    ] {
        post(&env, "PKT", d, line(debit, credit, amt)).await;
    }
    env.db
        .closing_ops()
        .closing_post(a, date!(2026 - 01 - 01), TO)
        .await
        .expect("closing");
    let snap = env.db.ledger_snapshot().await.unwrap();
    let pnl = vab_reports::management::monthly_pnl(&snap, date!(2026 - 01 - 01), TO)
        .await
        .unwrap();
    drop(snap);
    let ends = [31, 28, 31];
    let mut checked = 0;
    for r in pnl.rows.iter().filter(|r| !r.percent) {
        assert!(!r.accounts.is_empty(), "{}", r.code);
        for (i, v) in r.values.iter().enumerate() {
            let month = time::Month::try_from(u8::try_from(i + 1).unwrap()).unwrap();
            let day = |d| Date::from_calendar_date(2026, month, d).unwrap();
            let mut q = DetailQuery::new(r.accounts.clone(), day(1), day(ends[i]));
            q.turnover_only = true;
            let rep = detail_report(&q, env.db.detail_lines(&q, false).await.unwrap());
            let net = if r.credit {
                rep.credit - rep.debit
            } else {
                rep.debit - rep.credit
            };
            assert_eq!(net, *v, "{} tháng {}", r.code, i + 1);
            checked += usize::from(net != 0);
        }
    }
    assert!(checked >= 20, "{checked}");
}

#[tokio::test]
async fn every_column_of_the_job_costing_equals_its_lines_after_the_costing_run() {
    let env = env().await;
    let a = &env.admin;
    let ct = dim(&env, DimKind::Project, "CT01").await;
    let other = dim(&env, DimKind::Project, "CT02").await;
    for (d, dr, cr, amt, p) in [
        (date!(2026 - 01 - 10), "621", "111", 700_000, ct),
        (date!(2026 - 03 - 05), "621", "111", 10_000_000, ct),
        (date!(2026 - 03 - 06), "622", "111", 2_000_000, ct),
        (date!(2026 - 03 - 07), "6271", "111", 3_000_000, ct),
        (date!(2026 - 03 - 08), "154", "111", 400_000, ct),
        (date!(2026 - 03 - 25), "111", "511", 30_000_000, ct),
        (date!(2026 - 03 - 09), "621", "111", 5_000_000, other),
    ] {
        let mut l = line(dr, cr, amt);
        l.dims = Dims {
            project: Some(p),
            ..Default::default()
        };
        post(&env, "PKT", d, l).await;
    }
    env.db
        .jobcost()
        .jobcost_post(
            a,
            &vab_app::jobcost::JobCostInput {
                kind: "project".into(),
                code: "CT01".into(),
                date: TO,
                wip_close: 4_000_000,
                acct_wip: None,
                acct_finished: None,
                qty: None,
                memo: String::new(),
                outputs: Vec::new(),
            },
        )
        .await
        .expect("costing");
    let rows = job_costs_equal_their_lines(&env, "project", TO).await;
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|r| r.code == "CT01" && r.total_cost == 16_100_000)
    );
}

pub(crate) async fn job_costs_equal_their_lines(
    env: &TestEnv,
    kind: &str,
    to: Date,
) -> Vec<vab_app::jobcost::JobCostRow> {
    let s = env
        .db
        .jobcost()
        .jobcost_summary(&env.admin, kind, to)
        .await
        .unwrap();
    for r in &s.rows {
        let cost = async |accounts: &[&str], incurred: bool| {
            let mut q = DetailQuery::new(
                accounts.iter().map(|x| (*x).to_owned()).collect(),
                date!(2000 - 01 - 01),
                to,
            );
            match kind {
                "project" => q.project = some(&r.code),
                "contract" => q.contract = some(&r.code),
                _ => q.cost_object = some(&r.code),
            }
            q.turnover_only = true;
            q.cost_incurred = incurred;
            let d = detail_report(&q, env.db.detail_lines(&q, false).await.unwrap());
            d.debit - d.credit
        };
        assert_eq!(cost(&["621"], true).await, r.material, "{}", r.code);
        assert_eq!(cost(&["622"], true).await, r.labor, "{}", r.code);
        assert_eq!(cost(&["627"], true).await, r.overhead, "{}", r.code);
        let all = cost(&["621", "622", "623", "627", "154"], true).await;
        assert_eq!(all, r.total_cost, "{}", r.code);
        assert_eq!(cost(&["154"], false).await, r.wip_balance, "{}", r.code);
        assert_eq!(-cost(&["511", "512"], true).await, r.revenue, "{}", r.code);
    }
    s.rows
}

pub(crate) async fn stage_costs_equal_their_lines(
    env: &TestEnv,
    run: &vab_app::stagecost::StageRunView,
    from: Date,
    to: Date,
) {
    for s in &run.steps {
        let mut q = DetailQuery::new(
            ["621", "622", "623", "627"].map(str::to_owned).to_vec(),
            from,
            to,
        );
        q.cost_object = some(&s.cost_object);
        q.turnover_only = true;
        q.cost_incurred = true;
        let d = detail_report(&q, env.db.detail_lines(&q, false).await.unwrap());
        assert_eq!(
            d.debit - d.credit,
            s.lines.iter().map(|l| l.amount).sum::<i64>(),
            "{}",
            s.name
        );
    }
}

#[tokio::test]
async fn the_partner_book_gives_the_document_date_besides_the_posting_date() {
    let env = env().await;
    let kh = env.object("KH1", "customer").await;
    let mut l = line("131", "511", 1_000_000);
    l.debit_object = Some(kh);
    let mut v = voucher("PKT", date!(2026 - 03 - 10), vec![l]);
    v.voucher_date = date!(2026 - 03 - 05);
    env.db
        .save_and_post(&env.admin, &v, None)
        .await
        .expect("post");

    let q = DetailQuery::new(vec!["131".into()], FROM, TO);
    let b = books(&env, &q).await;
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].rows[0].posting_date, "2026-03-10");
    assert_eq!(b[0].rows[0].voucher_date.as_deref(), Some("2026-03-05"));
}
