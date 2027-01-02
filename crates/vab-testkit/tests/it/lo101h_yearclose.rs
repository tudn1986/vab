use time::Date;
use time::macros::date;
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
use vab_testkit::*;

async fn post(env: &TestEnv, d: Date, dr: &str, cr: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(dr, cr, amount)]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("{d} {dr}/{cr}: {e:?}"));
}

fn val(r: &vab_reports::statements::StatementResult, code: &str) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("mã {code}"))
        .values[0]
}

#[tokio::test]
async fn twelve_monthly_closings_then_the_year_close_and_the_next_year() {
    let env = env().await;
    let a = &env.admin;
    let periods = env.db.catalog_ops().list_periods(a).await.unwrap();
    let year1: Vec<_> = periods
        .iter()
        .filter(|p| p.start.year() == 2026)
        .cloned()
        .collect();
    assert_eq!(year1.len(), 12, "năm 2026 có 12 kỳ");
    post(&env, date!(2026 - 01 - 02), "112", "4118", 50_000_000).await;
    for p in &year1 {
        let mid = p.start.replace_day(15).unwrap();
        post(&env, mid, "112", "511", 10_000_000).await;
        post(&env, mid, "6422", "112", 4_000_000).await;
        env.db
            .closing_ops()
            .closing_post(a, p.start, p.end)
            .await
            .unwrap_or_else(|e| panic!("kết chuyển kỳ {}: {e:?}", p.number));
        env.db
            .catalog_ops()
            .lock_period(a, p.id)
            .await
            .unwrap_or_else(|e| panic!("khóa kỳ {}: {e:?}", p.number));
        let e = env
            .db
            .save_and_post(a, &voucher("PKT", mid, vec![line("6422", "112", 1)]), None)
            .await
            .unwrap_err();
        assert!(
            matches!(e.code, "period_locked" | "period_closed"),
            "kỳ {}: {}",
            p.number,
            e.code
        );
    }
    let nets = env.nets().await;
    assert_eq!(nets["511"], 0);
    assert_eq!(nets["6422"], 0);
    assert_eq!(nets["911"], 0);
    assert_eq!(nets["4212"], -72_000_000);

    let cat = Catalog::tt99().unwrap();
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    let b02 = run_statement(&env.db, &cat, "B02", from, to).await.unwrap();
    assert_eq!(
        (val(&b02, "10"), val(&b02, "26"), val(&b02, "60")),
        (120_000_000, 48_000_000, 72_000_000)
    );
    let b01 = run_statement(&env.db, &cat, "B01", from, to).await.unwrap();
    assert_eq!(val(&b01, "280"), val(&b01, "440"));

    let y = env.db.closing_ops().list_years(a).await.unwrap()[0].clone();
    let r = env
        .db
        .closing_ops()
        .close_year(a, y.id)
        .await
        .expect("khóa năm");
    assert_eq!(
        (r.closed_year.as_str(), r.next_year.as_str(), r.carried),
        ("2026", "2027", 72_000_000)
    );
    assert_eq!(
        env.db
            .closing_ops()
            .close_year(a, y.id)
            .await
            .unwrap_err()
            .code,
        "year_not_ready"
    );
    let nets = env.nets().await;
    assert_eq!((nets["4211"], nets["4212"]), (-72_000_000, 0));
    assert_eq!(nets["112"], 50_000_000 + 72_000_000);

    post(&env, date!(2027 - 01 - 10), "112", "511", 5_000_000).await;
    post(&env, date!(2027 - 01 - 20), "6422", "112", 1_000_000).await;
    env.db
        .closing_ops()
        .closing_post(a, date!(2027 - 01 - 01), date!(2027 - 01 - 31))
        .await
        .expect("kết chuyển 01/2027");
    let nets = env.nets().await;
    assert_eq!((nets["4211"], nets["4212"]), (-72_000_000, -4_000_000));
    let b01b = run_statement(
        &env.db,
        &cat,
        "B01",
        date!(2027 - 01 - 01),
        date!(2027 - 01 - 31),
    )
    .await
    .unwrap();
    let col = |r: &vab_reports::statements::StatementResult, code: &str, i: usize| {
        r.rows
            .iter()
            .find(|x| x.code == code)
            .unwrap()
            .values
            .get(i)
            .copied()
            .unwrap_or(0)
    };
    for code in ["110", "280", "420", "440"] {
        assert_eq!(col(&b01b, code, 1), val(&b01, code), "số đầu năm mã {code}");
    }
    assert_eq!(val(&b01b, "280"), 50_000_000 + 72_000_000 + 4_000_000);
    let y2 = env
        .db
        .closing_ops()
        .list_years(a)
        .await
        .unwrap()
        .into_iter()
        .find(|y| y.code == "2027")
        .unwrap();
    assert_eq!(
        env.db
            .closing_ops()
            .close_year(a, y2.id)
            .await
            .unwrap_err()
            .code,
        "year_not_ready"
    );
    env.verify_clean().await;
}
