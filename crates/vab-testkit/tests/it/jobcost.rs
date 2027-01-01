use time::macros::date;
use vab_app::dimensions::NewDimensionInput;
use vab_app::input::VoucherLineInput;
use vab_app::jobcost::*;
use vab_app::orders::*;
use vab_app::stock::StockCancelInput;
use vab_domain::{DimId, DimKind, Dims};
use vab_testkit::*;

async fn dim(env: &TestEnv, kind: DimKind, code: &str, name: &str) -> DimId {
    env.db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind,
                code: code.into(),
                name: name.into(),
                note: String::new(),
            },
        )
        .await
        .unwrap()
        .id
}

fn project(id: DimId) -> Dims {
    Dims {
        project: Some(id),
        ..Dims::default()
    }
}

fn contract(id: DimId) -> Dims {
    Dims {
        contract: Some(id),
        ..Dims::default()
    }
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64, dims: Dims) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                d,
                vec![VoucherLineInput {
                    dims,
                    ..line(debit, credit, amount)
                }],
            ),
            None,
        )
        .await
        .unwrap();
}

fn job(kind: &str, code: &str, d: time::Date, wip_close: i64) -> JobCostInput {
    JobCostInput {
        kind: kind.into(),
        code: code.into(),
        date: d,
        wip_close,
        acct_wip: None,
        acct_finished: None,
        qty: None,
        memo: String::new(),
        outputs: Vec::new(),
    }
}

fn cancel(reason: &str, _d: time::Date) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

#[tokio::test]
async fn a_project_is_costed_in_two_rounds_and_the_latest_round_cancels_first() {
    let env = env().await;
    let a = &env.admin;
    let ct1 = dim(&env, DimKind::Project, "CT01", "Công trình A").await;
    let ct2 = dim(&env, DimKind::Project, "CT02", "Công trình B").await;
    post(
        &env,
        date!(2026 - 03 - 05),
        "621",
        "111",
        10_000_000,
        project(ct1),
    )
    .await;
    post(
        &env,
        date!(2026 - 03 - 20),
        "6271",
        "111",
        3_000_000,
        project(ct1),
    )
    .await;
    post(
        &env,
        date!(2026 - 03 - 08),
        "621",
        "111",
        5_000_000,
        project(ct2),
    )
    .await;
    post(
        &env,
        date!(2026 - 03 - 09),
        "622",
        "111",
        1_000_000,
        Dims::default(),
    )
    .await;
    post(
        &env,
        date!(2026 - 03 - 25),
        "111",
        "511",
        30_000_000,
        project(ct1),
    )
    .await;

    let mut inp = job("project", "CT01", date!(2026 - 03 - 31), 4_000_000);
    inp.qty = Some("3".into());
    let pv = env.db.jobcost().jobcost_preview(a, &inp).await.unwrap();
    assert_eq!(
        (
            pv.wip_balance,
            pv.pool,
            pv.total_cost,
            pv.finished,
            pv.status.as_str()
        ),
        (0, 13_000_000, 13_000_000, 9_000_000, "preview")
    );
    assert_eq!(pv.unit_cost, Some(3_000_000));
    assert_eq!(pv.lines.len(), 2);
    assert_eq!(
        (pv.acct_wip.as_str(), pv.acct_finished.as_str()),
        ("154", "632")
    );

    let r1 = env.db.jobcost().jobcost_post(a, &inp).await.unwrap();
    assert_eq!(r1.status, "posted");
    assert!(r1.voucher_no.is_some());
    let n = env.nets().await;
    assert_eq!(n.get("154").copied().unwrap_or(0), 4_000_000);
    assert_eq!(n.get("632").copied().unwrap_or(0), 9_000_000);
    assert_eq!(n.get("621").copied().unwrap_or(0), 5_000_000);
    assert_eq!(n.get("622").copied().unwrap_or(0), 1_000_000);
    assert_eq!(n.get("6271").copied().unwrap_or(0), 0);
    env.verify_clean().await;

    let s = env
        .db
        .jobcost()
        .jobcost_summary(a, "project", date!(2026 - 03 - 31))
        .await
        .unwrap();
    let c1 = s.rows.iter().find(|r| r.code == "CT01").unwrap();
    assert_eq!(
        (
            c1.material,
            c1.labor,
            c1.overhead,
            c1.total_cost,
            c1.wip_balance,
            c1.finished
        ),
        (10_000_000, 0, 3_000_000, 13_000_000, 4_000_000, 9_000_000)
    );
    assert_eq!((c1.revenue, c1.margin), (30_000_000, 17_000_000));
    assert_eq!(c1.direct_wip, 0);
    let c2 = s.rows.iter().find(|r| r.code == "CT02").unwrap();
    assert_eq!(
        (c2.total_cost, c2.wip_balance, c2.finished),
        (5_000_000, 0, 0)
    );

    post(
        &env,
        date!(2026 - 04 - 10),
        "622",
        "111",
        2_000_000,
        project(ct1),
    )
    .await;
    let e = env
        .db
        .jobcost()
        .jobcost_post(a, &job("project", "CT01", date!(2026 - 03 - 15), 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "jobcost_date_before_last");
    let e = env
        .db
        .jobcost()
        .jobcost_post(a, &job("project", "CT01", date!(2026 - 04 - 30), 9_000_000))
        .await
        .unwrap_err();
    assert_eq!(e.code, "jobcost_wip_over");
    let r2 = env
        .db
        .jobcost()
        .jobcost_post(a, &job("project", "CT01", date!(2026 - 04 - 30), 0))
        .await
        .unwrap();
    assert_eq!(
        (r2.wip_balance, r2.pool, r2.total_cost, r2.finished),
        (4_000_000, 2_000_000, 6_000_000, 6_000_000)
    );
    let n = env.nets().await;
    assert_eq!(n.get("154").copied().unwrap_or(0), 0);
    assert_eq!(n.get("632").copied().unwrap_or(0), 15_000_000);
    let s = env
        .db
        .jobcost()
        .jobcost_summary(a, "project", date!(2026 - 04 - 30))
        .await
        .unwrap();
    let c1 = s.rows.iter().find(|r| r.code == "CT01").unwrap();
    assert_eq!(
        (
            c1.total_cost,
            c1.labor,
            c1.wip_balance,
            c1.finished,
            c1.margin
        ),
        (15_000_000, 2_000_000, 0, 15_000_000, 15_000_000)
    );

    let e = env
        .db
        .jobcost()
        .jobcost_post(a, &job("project", "CT01", date!(2026 - 05 - 31), 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");

    let e = env
        .db
        .jobcost()
        .jobcost_cancel(a, r1.id, &cancel("x", date!(2026 - 05 - 02)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_latest_jobcost");
    let c = env
        .db
        .jobcost()
        .jobcost_cancel(a, r2.id, &cancel("tính lại", date!(2026 - 05 - 02)))
        .await
        .unwrap();
    assert_eq!(c.status, "cancelled");
    assert_eq!(c.cancel_reason, "tính lại");
    let n = env.nets().await;
    assert_eq!(n.get("154").copied().unwrap_or(0), 4_000_000);
    assert_eq!(n.get("632").copied().unwrap_or(0), 9_000_000);
    let runs = env
        .db
        .jobcost()
        .jobcost_runs(a, Some("project"), Some("ct01"))
        .await
        .unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].status, "cancelled");
    env.db
        .jobcost()
        .jobcost_cancel(a, r1.id, &cancel("tính lại", date!(2026 - 05 - 02)))
        .await
        .unwrap();
    let n = env.nets().await;
    assert_eq!(n.get("154").copied().unwrap_or(0), 0);
    assert_eq!(n.get("621").copied().unwrap_or(0), 15_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_contract_matches_its_sales_order_and_unknown_targets_are_refused() {
    let env = env().await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    let order = env
        .db
        .orders()
        .add_order(
            a,
            &OrderInput {
                kind: "sales_order".into(),
                date: date!(2026 - 03 - 01),
                due_date: None,
                partner: "KH1".into(),
                lines: vec![OrderLineInput {
                    description: "Gia công lô 1".into(),
                    item: None,
                    qty: "1".into(),
                    unit_price: 20_000_000,
                    vat_code: None,
                }],
                memo: String::new(),
                terms: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(order.order_no, "DB2026-0001");
    let hd = dim(&env, DimKind::Contract, "DB2026-0001", "Đơn gia công lô 1").await;
    post(
        &env,
        date!(2026 - 03 - 10),
        "621",
        "111",
        8_000_000,
        contract(hd),
    )
    .await;
    post(
        &env,
        date!(2026 - 03 - 12),
        "622",
        "111",
        2_000_000,
        contract(hd),
    )
    .await;
    post(
        &env,
        date!(2026 - 03 - 28),
        "111",
        "511",
        20_000_000,
        contract(hd),
    )
    .await;
    let mut inp = job("contract", "db2026-0001", date!(2026 - 03 - 31), 0);
    inp.acct_finished = Some("155".into());
    let r = env.db.jobcost().jobcost_post(a, &inp).await.unwrap();
    assert_eq!((r.code.as_str(), r.finished), ("DB2026-0001", 10_000_000));
    let n = env.nets().await;
    assert_eq!(n.get("155").copied().unwrap_or(0), 10_000_000);
    assert_eq!(n.get("154").copied().unwrap_or(0), 0);
    let s = env
        .db
        .jobcost()
        .jobcost_summary(a, "contract", date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(s.rows.len(), 1);
    let row = &s.rows[0];
    assert_eq!(row.order_no.as_deref(), Some("DB2026-0001"));
    assert_eq!(row.order_amount, Some(20_000_000));
    assert_eq!(
        (row.total_cost, row.revenue, row.margin),
        (10_000_000, 20_000_000, 10_000_000)
    );
    let s = env
        .db
        .jobcost()
        .jobcost_summary(a, "project", date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert!(s.rows.is_empty());

    let e = env
        .db
        .jobcost()
        .jobcost_preview(a, &job("project", "KHONGCO", date!(2026 - 03 - 31), 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_found");
    let e = env
        .db
        .jobcost()
        .jobcost_preview(a, &job("project", "DB2026-0001", date!(2026 - 03 - 31), 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_found");
    let e = env
        .db
        .jobcost()
        .jobcost_preview(a, &job("department", "X", date!(2026 - 03 - 31), 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    let mut same = job("contract", "DB2026-0001", date!(2026 - 04 - 30), 0);
    same.acct_finished = Some("154".into());
    assert!(env.db.jobcost().jobcost_preview(a, &same).await.is_err());
    let viewer = env.user("xem-gt", &["XEM"], false).await;
    let e = env
        .db
        .jobcost()
        .jobcost_post(
            &viewer,
            &job("contract", "DB2026-0001", date!(2026 - 04 - 30), 0),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
}
