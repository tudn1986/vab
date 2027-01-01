use time::macros::date;
use vab_app::deferred::*;
use vab_app::input::OpeningLineInput;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn inp(code: &str, revenue: &str, amount: i64, months: u32, start: &str) -> DeferredRevenueInput {
    DeferredRevenueInput {
        code: code.into(),
        name: format!("Doanh thu nhận trước {code}"),
        object_code: String::new(),
        deferred_account: String::new(),
        revenue_account: revenue.into(),
        amount,
        months,
        start_month: start.into(),
        note: String::new(),
        expected_version: None,
    }
}

fn stop(month: &str) -> DeferredStatusInput {
    DeferredStatusInput {
        status: "stopped".into(),
        month: month.into(),
    }
}

fn cancel() -> StockCancelInput {
    StockCancelInput {
        reason: "Ghi sai".into(),
        date: Some(date!(2026 - 04 - 30)),
    }
}

async fn ol(env: &TestEnv, code: &str, side: &str, amount: i64) -> OpeningLineInput {
    OpeningLineInput {
        account: env.account(code).await,
        side: side.into(),
        amount,
        object_id: None,
        currency: None,
        original: None,
        rate: None,
    }
}

#[tokio::test]
async fn deferred_revenue_is_released_month_by_month_and_reconciles_with_3387() {
    let env = env().await;
    let a = &env.admin;
    let d = env.db.deferred();
    env.db
        .closing_ops()
        .set_opening(
            a,
            &[
                ol(&env, "3387", "credit", 600_000).await,
                ol(&env, "111", "debit", 600_000).await,
            ],
        )
        .await
        .expect("opening");

    for bad in [
        inp("X1", "3387", 1_000, 3, "2026-02"),
        inp("X1", "511", 1_000, 0, "2026-02"),
        inp("X1", "511", 0, 3, "2026-02"),
        inp("X1", "511", 1_000, 3, "2026-13"),
        inp("X 1", "511", 1_000, 3, "2026-02"),
        DeferredRevenueInput {
            object_code: "KHONGCO".into(),
            ..inp("X1", "511", 1_000, 3, "2026-02")
        },
    ] {
        assert!(d.create_deferred_revenue(a, &bad).await.is_err(), "{bad:?}");
    }

    let t = d
        .create_deferred_revenue(a, &inp("THUE01", "511", 1_200_000, 12, "2025-07"))
        .await
        .expect("thue01");
    assert_eq!(t.deferred_account, "3387");
    assert_eq!(
        (t.before_books, t.posted, t.remaining),
        (600_000, 0, 600_000)
    );
    assert_eq!(t.schedule.len(), 12);
    assert_eq!(
        (t.schedule[5].state.as_str(), t.schedule[6].state.as_str()),
        ("before_books", "due")
    );
    let ck = d.deferred_check(a, date!(2026 - 01 - 31)).await.unwrap();
    assert_eq!(
        ck,
        vec![DeferredCheck {
            account: "3387".into(),
            schedule: 600_000,
            ledger: 600_000,
            difference: 0
        }]
    );

    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 02 - 01),
                vec![line("111", "3387", 1_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let p = d
        .create_deferred_revenue(a, &inp("PHI01", "511", 1_000, 3, "2026-02"))
        .await
        .expect("phi01");
    assert_eq!(
        p.schedule.iter().map(|m| m.amount).collect::<Vec<_>>(),
        vec![333, 333, 334]
    );
    let e = d
        .create_deferred_revenue(a, &inp("phi01", "511", 1_000, 3, "2026-02"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "deferred_exists");

    let pv = d.deferred_run_preview(a, "2026-02").await.unwrap();
    assert_eq!((pv.lines.len(), pv.total), (3, 200_333));
    assert!(pv.vouchers.is_empty());
    let r = d.deferred_run_post(a, "2026-02").await.expect("run 02");
    assert_eq!((r.total, r.vouchers.len()), (200_333, 1));
    let n = env.nets().await;
    assert_eq!((n["3387"], n["511"]), (-400_667, -200_333));
    assert_eq!(
        d.deferred_run_post(a, "2026-01").await.unwrap_err().code,
        "deferred_month_order"
    );
    let again = d.deferred_run_post(a, "2026-02").await.unwrap();
    assert!(again.lines.is_empty() && again.vouchers.is_empty());

    assert_eq!(
        d.update_deferred_revenue(a, p.id, &inp("", "511", 2_000, 3, "2026-02"))
            .await
            .unwrap_err()
            .code,
        "deferred_has_runs"
    );
    let p2 = d
        .update_deferred_revenue(
            a,
            p.id,
            &DeferredRevenueInput {
                name: "Phí dịch vụ quý 1".into(),
                ..inp("", "511", 1_000, 3, "2026-02")
            },
        )
        .await
        .unwrap();
    assert_eq!((p2.name.as_str(), p2.posted), ("Phí dịch vụ quý 1", 333));
    assert_eq!(
        d.delete_deferred_revenue(a, p.id).await.unwrap_err().code,
        "deferred_has_runs"
    );

    assert!(
        d.set_deferred_status(a, t.id, &stop("2026-02"))
            .await
            .is_err()
    );
    let ts = d
        .set_deferred_status(a, t.id, &stop("2026-04"))
        .await
        .unwrap();
    assert_eq!(
        (ts.status.as_str(), ts.stopped_month.as_str()),
        ("stopped", "2026-04")
    );
    let r = d.deferred_run_post(a, "2026-04").await.expect("run 04");
    assert_eq!((r.lines.len(), r.total), (3, 100_667));
    let ck = d.deferred_check(a, date!(2026 - 04 - 30)).await.unwrap();
    assert_eq!(
        (ck[0].schedule, ck[0].ledger, ck[0].difference),
        (0, 300_000, 300_000)
    );
    let runs = d.deferred_runs(a).await.unwrap();
    assert_eq!(
        runs.iter()
            .map(|r| (r.month.as_str(), r.items, r.total))
            .collect::<Vec<_>>(),
        vec![("2026-04", 3, 100_667), ("2026-02", 3, 200_333)]
    );

    assert_eq!(
        d.deferred_run_cancel(a, "2026-02", &cancel())
            .await
            .unwrap_err()
            .code,
        "not_latest_run"
    );
    d.deferred_run_cancel(a, "2026-04", &cancel())
        .await
        .expect("cancel");
    assert_eq!(env.nets().await["3387"], -400_667);
    d.set_deferred_status(
        a,
        t.id,
        &DeferredStatusInput {
            status: "active".into(),
            month: String::new(),
        },
    )
    .await
    .unwrap();
    let r = d
        .deferred_run_post(a, "2026-04")
        .await
        .expect("run 04 again");
    assert_eq!(r.total, 200_667);
    let ck = d.deferred_check(a, date!(2026 - 04 - 30)).await.unwrap();
    assert_eq!((ck[0].schedule, ck[0].difference), (200_000, 0));
    let t = d.deferred_revenue(a, t.id).await.unwrap();
    assert_eq!((t.posted, t.remaining), (400_000, 200_000));

    let c = d
        .create_deferred_revenue(a, &inp("XOA", "511", 500, 2, "2026-06"))
        .await
        .unwrap();
    d.delete_deferred_revenue(a, c.id).await.expect("delete");
    assert_eq!(d.list_deferred_revenues(a).await.unwrap().len(), 2);
    env.verify_clean().await;
}
