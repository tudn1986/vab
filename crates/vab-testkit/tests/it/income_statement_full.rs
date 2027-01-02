use time::macros::date;
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);
const D: time::Date = date!(2026 - 03 - 10);

async fn pair(env: &TestEnv, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", D, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

fn value(r: &StatementResult, code: &str) -> i64 {
    r.rows.iter().find(|x| x.code == code).unwrap().values[0]
}

fn hidden(r: &StatementResult, code: &str) -> bool {
    r.rows.iter().find(|x| x.code == code).unwrap().hidden
}

async fn year() -> TestEnv {
    let env = env_with(false).await;
    pair(&env, "112", "41111", 1_000_000_000).await;
    pair(&env, "112", "511", 100_000_000).await;
    pair(&env, "521", "112", 3_000_000).await;
    pair(&env, "632", "112", 40_000_000).await;
    pair(&env, "112", "515", 2_000_000).await;
    pair(&env, "6358", "112", 1_500_000).await;
    pair(&env, "6411", "112", 5_000_000).await;
    pair(&env, "6421", "112", 8_000_000).await;
    pair(&env, "112", "711", 4_000_000).await;
    pair(&env, "811", "112", 1_000_000).await;
    pair(&env, "82111", "112", 5_000_000).await;
    pair(&env, "82112", "112", 1_000_000).await;
    pair(&env, "8212", "112", 500_000).await;
    env
}

#[tokio::test]
async fn b02_has_every_indicator_of_the_tt99_form_and_matches_hand_figures() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    let b02 = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();

    let codes: Vec<&str> = b02.rows.iter().map(|r| r.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "01", "02", "10", "11", "20", "21", "22", "23", "24", "25", "26", "30", "31", "32",
            "40", "50", "51", "52", "60", "70", "71"
        ]
    );

    for (code, want) in [
        ("01", 100_000_000),
        ("02", 3_000_000),
        ("10", 97_000_000),
        ("11", 40_000_000),
        ("20", 57_000_000),
        ("21", 0),
        ("22", 2_000_000),
        ("23", 1_500_000),
        ("24", 0),
        ("25", 5_000_000),
        ("26", 8_000_000),
        ("30", 44_500_000),
        ("31", 4_000_000),
        ("32", 1_000_000),
        ("40", 3_000_000),
        ("50", 47_500_000),
        ("51", 6_000_000),
        ("52", 500_000),
        ("60", 41_000_000),
        ("70", 0),
        ("71", 0),
    ] {
        assert_eq!(value(&b02, code), want, "chỉ tiêu {code}");
    }

    for code in ["21", "24", "70", "71"] {
        assert!(hidden(&b02, code), "{code} ẩn khi không có số");
    }
    for code in [
        "01", "02", "10", "11", "20", "22", "23", "25", "26", "30", "50", "51", "52", "60",
    ] {
        assert!(!hidden(&b02, code), "{code} luôn hiện");
    }
    let b03g = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    assert_eq!(value(&b03g, "01"), value(&b02, "50"));
}

#[tokio::test]
async fn b02_is_unchanged_by_closing_and_stays_equal_to_the_profit_carried_to_equity() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    let before = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
    env.db
        .closing_ops()
        .closing_post(&env.admin, FROM, TO)
        .await
        .unwrap();
    let after = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
    for r in &before.rows {
        assert_eq!(
            value(&after, &r.code),
            r.values[0],
            "chỉ tiêu {} không đổi sau kết chuyển",
            r.code
        );
    }
    let nets = env.nets().await;
    assert_eq!(nets["4212"], -value(&after, "60"));
    let b01 = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    assert!(b01.checks.iter().all(|c| c.ok), "{:?}", b01.checks);
}

#[tokio::test]
async fn b02_shows_a_loss_and_deferred_tax_income_as_negative_numbers() {
    let env = env_with(false).await;
    pair(&env, "112", "41111", 100_000_000).await;
    pair(&env, "112", "511", 10_000_000).await;
    pair(&env, "632", "112", 6_000_000).await;
    pair(&env, "6421", "112", 9_000_000).await;
    pair(&env, "82111", "112", 300_000).await;
    pair(&env, "112", "8212", 200_000).await;
    let cat = Catalog::tt99().unwrap();
    let b02 = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
    assert_eq!(value(&b02, "20"), 4_000_000);
    assert_eq!(value(&b02, "30"), -5_000_000);
    assert_eq!(value(&b02, "50"), -5_000_000);
    assert_eq!(value(&b02, "51"), 300_000);
    assert_eq!(value(&b02, "52"), -200_000);
    assert_eq!(value(&b02, "60"), -5_100_000);
    assert!(!hidden(&b02, "02"));
    assert!(hidden(&b02, "21") && hidden(&b02, "70"));
    assert!(!hidden(&b02, "52"), "thuế hoãn lại có số (âm) nên hiện");
}
