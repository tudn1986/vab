use time::macros::date;
use vab_app::input::OpeningLineInput;
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);

async fn post(env: &TestEnv, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 05 - 10),
                vec![line(debit, credit, amount)],
            ),
            None,
        )
        .await
        .expect("voucher");
}

fn v(r: &StatementResult, code: &str) -> i64 {
    r.rows.iter().find(|x| x.code == code).unwrap().values[0]
}

async fn year() -> TestEnv {
    let env = env().await;
    let (a112, a4118) = (env.account("112").await, env.account("4118").await);
    let op = |account, side: &str| OpeningLineInput {
        account,
        side: side.into(),
        amount: 100_000_000,
        object_id: None,
        currency: None,
        original: None,
        rate: None,
    };
    env.db
        .closing_ops()
        .set_opening(&env.admin, &[op(a112, "debit"), op(a4118, "credit")])
        .await
        .unwrap();
    post(&env, "112", "511", 20_000_000).await;
    post(&env, "152", "112", 5_000_000).await;
    post(&env, "6421", "112", 2_000_000).await;
    post(&env, "121", "112", 8_000_000).await;
    post(&env, "112", "121", 3_000_000).await;
    post(&env, "211", "112", 30_000_000).await;
    post(&env, "112", "211", 4_000_000).await;
    post(&env, "1283", "112", 10_000_000).await;
    post(&env, "112", "1283", 3_000_000).await;
    post(&env, "2281", "112", 6_000_000).await;
    post(&env, "112", "2281", 2_000_000).await;
    post(&env, "112", "515", 1_000_000).await;
    post(&env, "112", "41111", 50_000_000).await;
    post(&env, "41111", "112", 4_000_000).await;
    post(&env, "112", "3411", 20_000_000).await;
    post(&env, "3411", "112", 5_000_000).await;
    post(&env, "3412", "112", 2_000_000).await;
    post(&env, "4211", "112", 1_000_000).await;
    env
}

#[tokio::test]
async fn direct_cash_flow_has_the_codes_of_the_tt99_form_and_hand_figures() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    let b03 = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    let codes: Vec<&str> = b03.rows.iter().map(|r| r.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "01", "02", "03", "04", "05", "06", "07", "20", "21", "22", "23", "24", "25", "26",
            "27", "30", "31", "32", "33", "34", "35", "36", "40", "45", "50", "60", "61", "70"
        ]
    );
    for (code, want) in [
        ("01", 20_000_000),
        ("02", -7_000_000),
        ("03", 0),
        ("04", 0),
        ("05", 0),
        ("06", 3_000_000),
        ("07", -8_000_000),
        ("20", 8_000_000),
        ("21", -30_000_000),
        ("22", 4_000_000),
        ("23", -10_000_000),
        ("24", 3_000_000),
        ("25", -6_000_000),
        ("26", 2_000_000),
        ("27", 1_000_000),
        ("30", -36_000_000),
        ("31", 50_000_000),
        ("32", -4_000_000),
        ("33", 20_000_000),
        ("34", -5_000_000),
        ("35", -2_000_000),
        ("36", -1_000_000),
        ("40", 58_000_000),
        ("45", 0),
        ("50", 30_000_000),
        ("60", 100_000_000),
        ("61", 0),
        ("70", 130_000_000),
    ] {
        assert_eq!(v(&b03, code), want, "chỉ tiêu {code}");
    }
    assert!(
        b03.checks.iter().all(|c| c.ok),
        "mọi dòng tiền đã phân loại"
    );
    assert!(b03.rows.iter().find(|r| r.code == "61").unwrap().hidden);
    assert!(!b03.rows.iter().find(|r| r.code == "35").unwrap().hidden);
}

#[tokio::test]
async fn indirect_cash_flow_has_the_codes_of_the_tt99_form_and_agrees_with_the_direct_method() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    let b03 = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    let g = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    let codes: Vec<&str> = g.rows.iter().map(|r| r.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14",
            "15", "16", "17", "20", "21", "22", "23", "24", "25", "26", "27", "30", "31", "32",
            "33", "34", "35", "36", "40", "45", "50", "60", "61", "70"
        ]
    );
    assert_eq!(v(&g, "01"), 19_000_000);
    assert_eq!(v(&g, "05"), -1_000_000);
    assert_eq!(v(&g, "08"), 18_000_000);
    assert_eq!(v(&g, "10"), -5_000_000);
    assert_eq!(v(&g, "13"), -5_000_000);
    assert_eq!(v(&g, "20"), 8_000_000);
    assert_eq!(v(&g, "34"), -5_000_000);
    assert_eq!(v(&g, "35"), -2_000_000);
    assert_eq!(v(&g, "45"), 0);
    assert_eq!(v(&g, "70"), 130_000_000);
    for code in ["20", "30", "40", "50", "60", "70"] {
        assert_eq!(
            v(&g, code),
            v(&b03, code),
            "chỉ tiêu {code} của hai phương pháp"
        );
    }
    for code in ["07", "16", "61"] {
        assert!(
            g.rows.iter().find(|r| r.code == code).unwrap().hidden,
            "{code}"
        );
    }
}
