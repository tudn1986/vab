use time::macros::date;
use vab_app::input::OpeningLineInput;
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
use vab_testkit::*;

fn opening(
    account: vab_domain::AccountId,
    side: &str,
    amount: i64,
    object: Option<vab_domain::ObjectId>,
) -> OpeningLineInput {
    OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id: object,
        currency: None,
        original: None,
        rate: None,
    }
}

async fn trading_year(env: &TestEnv) {
    let a = env.object("KH-A", "customer").await;
    let (a111, a4118) = (env.account("111").await, env.account("4118").await);
    env.db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                opening(a111, "debit", 5_000_000, None),
                opening(a4118, "credit", 5_000_000, None),
            ],
        )
        .await
        .unwrap();
    let mut sale = line("131", "511", 3_000_000);
    sale.debit_object = Some(a);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 05), vec![sale]),
            None,
        )
        .await
        .unwrap();
    let mut allowance = line("521", "131", 200_000);
    allowance.credit_object = Some(a);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 20), vec![allowance]),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PC",
                date!(2026 - 04 - 09),
                vec![line("6428", "111", 500_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 04 - 10),
                vec![line("632", "111", 1_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
}

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);

#[tokio::test]
async fn b01_balances_and_b02_matches_hand_figures_before_and_after_closing() {
    let env = env().await;
    trading_year(&env).await;
    let cat = Catalog::tt99().unwrap();

    let b02 = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
    let v = |code: &str| b02.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(v("01"), 3_000_000);
    assert_eq!(v("02"), 200_000);
    assert_eq!(v("10"), 2_800_000);
    assert_eq!(v("11"), 1_000_000);
    assert_eq!(v("20"), 1_800_000);
    assert_eq!(v("26"), 500_000);
    assert_eq!(v("60"), 1_300_000);

    let b01 = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    assert!(
        b01.checks.iter().all(|c| c.ok),
        "total assets = total capital: {:?}",
        b01.checks
    );
    let a = |code: &str| b01.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(a("280"), 5_000_000 - 500_000 - 1_000_000 + 2_800_000);
    assert_eq!((a("420a"), a("420b"), a("420")), (0, 1_300_000, 1_300_000));

    let preview = env
        .db
        .closing_ops()
        .closing_preview(&env.admin, FROM, TO)
        .await
        .unwrap();
    assert_eq!(preview.profit, 1_300_000);
    assert_eq!(
        preview
            .lines
            .first()
            .map(|l| (l.debit_code.as_str(), l.credit_code.as_str())),
        Some(("511", "521"))
    );
    let posted = env
        .db
        .closing_ops()
        .closing_post(&env.admin, FROM, TO)
        .await
        .unwrap();
    assert!(posted.entry_no.is_some());
    let nets = env.nets().await;
    for code in ["511", "521", "632", "6428", "911"] {
        assert_eq!(nets.get(code).copied().unwrap_or(0), 0, "{code} is closed");
    }
    assert_eq!(nets["4212"], -1_300_000);
    assert_eq!(
        env.db
            .closing_ops()
            .closing_post(&env.admin, FROM, TO)
            .await
            .unwrap_err()
            .code,
        "nothing_to_do"
    );

    let after = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
    assert_eq!(
        after.rows.iter().find(|r| r.code == "60").unwrap().values[0],
        1_300_000
    );
    assert_eq!(
        after.rows.iter().find(|r| r.code == "02").unwrap().values[0],
        200_000
    );
    let b01b = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    assert!(b01b.checks.iter().all(|c| c.ok));
    let rb = |code: &str| b01b.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(
        (rb("420a"), rb("420b"), rb("420")),
        (0, 1_300_000, 1_300_000)
    );
    assert_eq!(rb("440"), a("440"));
    assert_eq!(
        b01b.rows.iter().find(|r| r.code == "280").unwrap().values[0],
        a("280")
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn statement_runs_are_kept_and_survive_package_changes() {
    let env = env().await;
    trading_year(&env).await;
    let cat = Catalog::tt99().unwrap();
    let r = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
    let json = serde_json::to_string(&r).unwrap();
    let id = env
        .db
        .save_statement_run(
            env.admin.user_id,
            &env.admin.username,
            "B02",
            "{\"from\":\"2026-01-01\"}",
            &cat.version,
            &json,
        )
        .await
        .unwrap();
    let (info, saved) = env.db.get_statement_run(&id).await.unwrap();
    assert_eq!(info.rule_package_version, cat.version);
    let back: vab_reports::statements::StatementResult = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        back.rows.iter().find(|x| x.code == "60").unwrap().values,
        r.rows.iter().find(|x| x.code == "60").unwrap().values
    );
}

#[tokio::test]
async fn year_close_carries_4212_to_4211_and_blocks_the_old_year() {
    let env = env().await;
    trading_year(&env).await;
    let years = env.db.closing_ops().list_years(&env.admin).await.unwrap();
    let y = years[0].clone();
    assert_eq!(
        env.db
            .closing_ops()
            .close_year(&env.admin, y.id)
            .await
            .unwrap_err()
            .code,
        "year_not_ready"
    );
    env.db
        .closing_ops()
        .closing_post(&env.admin, FROM, TO)
        .await
        .unwrap();
    assert_eq!(
        env.db
            .closing_ops()
            .close_year(&env.admin, y.id)
            .await
            .unwrap_err()
            .code,
        "year_not_ready",
        "periods are not locked"
    );
    for p in env.db.catalog_ops().list_periods(&env.admin).await.unwrap() {
        env.db
            .catalog_ops()
            .lock_period(&env.admin, p.id)
            .await
            .unwrap();
    }
    let r = env
        .db
        .closing_ops()
        .close_year(&env.admin, y.id)
        .await
        .unwrap();
    assert_eq!(
        (r.closed_year.as_str(), r.next_year.as_str(), r.carried),
        ("2026", "2027", 1_300_000)
    );
    let nets = env.nets().await;
    assert_eq!(nets["4211"], -1_300_000);
    assert_eq!(nets["4212"], 0);
    let e = env
        .db
        .save_and_post(
            &env.admin,
            &voucher("PC", date!(2026 - 12 - 01), vec![line("6428", "111", 1)]),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "period_closed");
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PC",
                date!(2027 - 01 - 15),
                vec![line("6428", "111", 100_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let cat = Catalog::tt99().unwrap();
    let b26 = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    let b27 = run_statement(
        &env.db,
        &cat,
        "B01",
        date!(2027 - 01 - 01),
        date!(2027 - 12 - 31),
    )
    .await
    .unwrap();
    let total = |s: &vab_reports::statements::StatementResult, col: usize| {
        s.rows.iter().find(|r| r.code == "280").unwrap().values[col]
    };
    assert_eq!(
        total(&b27, 1),
        total(&b26, 0),
        "opening of the new year = closing of the old year"
    );
    env.verify_clean().await;
}
