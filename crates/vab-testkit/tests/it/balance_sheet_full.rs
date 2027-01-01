use time::macros::date;
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
use vab_testkit::*;

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);
const D: time::Date = date!(2026 - 03 - 10);

async fn post(env: &TestEnv, lines: Vec<vab_app::input::VoucherLineInput>) {
    env.db
        .save_and_post(&env.admin, &voucher("PKT", D, lines), None)
        .await
        .expect("voucher");
}

async fn pair(env: &TestEnv, debit: &str, credit: &str, amount: i64) {
    post(env, vec![line(debit, credit, amount)]).await;
}

async fn company() -> TestEnv {
    let env = env_with(false).await;
    let (kh1, kh2) = (
        env.object("KH1", "customer").await,
        env.object("KH2", "customer").await,
    );
    let (ncc1, ncc2) = (
        env.object("NCC1", "supplier").await,
        env.object("NCC2", "supplier").await,
    );
    let nv = env.object("NV1", "employee").await;

    for (acct, v) in [
        ("41111", 500_000_000),
        ("4112", 10_000_000),
        ("4118", 2_000_000),
        ("414", 5_000_000),
        ("4211", 4_000_000),
    ] {
        pair(&env, "112", acct, v).await;
    }
    pair(&env, "111", "112", 20_000_000).await;
    pair(&env, "419", "112", 3_000_000).await;
    for (acct, v) in [
        ("211", 120_000_000),
        ("213", 12_000_000),
        ("217", 60_000_000),
        ("2412", 8_000_000),
    ] {
        pair(&env, acct, "112", v).await;
    }
    for (acct, v) in [
        ("2141", 3_000_000),
        ("2143", 2_000_000),
        ("2147", 6_000_000),
    ] {
        pair(&env, "6424", acct, v).await;
    }
    let mut buy = line("156", "331", 40_000_000);
    buy.credit_object = Some(ncc1);
    post(&env, vec![buy]).await;
    let mut prepay = line("331", "112", 5_000_000);
    prepay.debit_object = Some(ncc2);
    post(&env, vec![prepay]).await;
    let mut sale = line("131", "511", 30_000_000);
    sale.debit_object = Some(kh1);
    post(&env, vec![sale]).await;
    let mut adv = line("112", "131", 8_000_000);
    adv.credit_object = Some(kh2);
    post(&env, vec![adv]).await;
    pair(&env, "1331", "112", 2_000_000).await;
    pair(&env, "3334", "112", 1_500_000).await;
    pair(&env, "6428", "3335", 2_500_000).await;
    pair(&env, "242", "112", 6_000_000).await;
    pair(&env, "243", "112", 1_200_000).await;
    pair(&env, "112", "347", 900_000).await;
    pair(&env, "112", "3411", 50_000_000).await;
    pair(&env, "112", "3431", 30_000_000).await;
    pair(&env, "121", "112", 10_000_000).await;
    pair(&env, "6426", "2291", 1_000_000).await;
    pair(&env, "221", "112", 25_000_000).await;
    pair(&env, "2281", "112", 15_000_000).await;
    pair(&env, "1368", "112", 4_000_000).await;
    pair(&env, "1361", "112", 7_000_000).await;
    pair(&env, "6427", "335", 3_500_000).await;
    let mut pay = line("6421", "334", 9_000_000);
    pay.credit_object = Some(nv);
    post(&env, vec![pay]).await;
    let mut adv = line("141", "112", 2_000_000);
    adv.debit_object = Some(nv);
    post(&env, vec![adv]).await;
    pair(&env, "112", "3532", 1_000_000).await;
    pair(&env, "6426", "3521", 2_000_000).await;
    pair(&env, "112", "3561", 600_000).await;
    pair(&env, "112", "3387", 3_600_000).await;
    pair(&env, "112", "3388", 1_400_000).await;
    pair(&env, "112", "344", 500_000).await;
    env
}

#[tokio::test]
async fn every_group_of_the_balance_sheet_has_its_own_figures_and_the_two_sides_agree() {
    let env = company().await;
    let cat = Catalog::tt99().unwrap();
    let b01 = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    let v = |code: &str| {
        b01.rows
            .iter()
            .find(|r| r.code == code)
            .unwrap_or_else(|| panic!("chỉ tiêu {code}"))
            .values[0]
    };
    assert_eq!((v("111"), v("110")), (335_300_000, 335_300_000));
    assert_eq!(
        (v("121"), v("122"), v("120")),
        (10_000_000, -1_000_000, 9_000_000)
    );
    assert_eq!(
        (v("131"), v("132"), v("133"), v("135"), v("130")),
        (30_000_000, 5_000_000, 4_000_000, 2_000_000, 41_000_000)
    );
    assert_eq!((v("141"), v("140")), (40_000_000, 40_000_000));
    assert_eq!(
        (v("161"), v("162"), v("163"), v("160")),
        (6_000_000, 2_000_000, 1_500_000, 9_500_000)
    );
    assert_eq!(
        v("100"),
        335_300_000 + 9_000_000 + 41_000_000 + 40_000_000 + 9_500_000
    );
    assert_eq!((v("213"), v("210")), (7_000_000, 7_000_000));
    assert_eq!(
        (v("222"), v("223"), v("221")),
        (120_000_000, -3_000_000, 117_000_000)
    );
    assert_eq!(
        (v("228"), v("229"), v("227"), v("220")),
        (12_000_000, -2_000_000, 10_000_000, 127_000_000)
    );
    assert_eq!(
        (v("241"), v("242"), v("240")),
        (60_000_000, -6_000_000, 54_000_000)
    );
    assert_eq!((v("252"), v("250")), (8_000_000, 8_000_000));
    assert_eq!(
        (v("261"), v("263"), v("260")),
        (25_000_000, 15_000_000, 40_000_000)
    );
    assert_eq!((v("272"), v("270")), (1_200_000, 1_200_000));
    assert_eq!(
        v("200"),
        7_000_000 + 127_000_000 + 54_000_000 + 8_000_000 + 40_000_000 + 1_200_000
    );
    assert_eq!(v("280"), 672_000_000);

    assert_eq!(
        (v("311"), v("312"), v("314"), v("315"), v("316")),
        (40_000_000, 8_000_000, 2_500_000, 9_000_000, 3_500_000)
    );
    assert_eq!(
        (v("319"), v("320"), v("321"), v("322"), v("323")),
        (3_600_000, 1_900_000, 50_000_000, 2_000_000, 1_000_000)
    );
    assert_eq!(v("310"), 121_500_000);
    assert_eq!(
        (v("339"), v("342"), v("344"), v("330")),
        (30_000_000, 900_000, 600_000, 31_500_000)
    );
    assert_eq!(v("300"), 153_000_000);
    assert_eq!(
        (v("411"), v("411a"), v("411b"), v("412")),
        (500_000_000, 500_000_000, 0, 10_000_000)
    );
    assert_eq!(
        (v("414"), v("415"), v("418")),
        (2_000_000, -3_000_000, 5_000_000)
    );
    assert_eq!(
        (v("420a"), v("420b"), v("420")),
        (4_000_000, 1_000_000, 5_000_000)
    );
    assert_eq!(v("400"), 519_000_000);
    assert_eq!((v("440"), v("280")), (672_000_000, 672_000_000));
    assert!(b01.checks.iter().all(|c| c.ok), "{:?}", b01.checks);

    let hidden = |code: &str| b01.rows.iter().find(|r| r.code == code).unwrap().hidden;
    for code in [
        "112", "124", "150", "211", "251", "265", "271", "325", "331", "341",
    ] {
        assert!(hidden(code), "{code} phải ẩn");
    }
    for code in ["111", "122", "223", "311", "420a"] {
        assert!(!hidden(code), "{code} phải hiện");
    }
    let codes: Vec<&str> = b01.rows.iter().map(|r| r.code.as_str()).collect();
    let pos = |c: &str| codes.iter().position(|x| *x == c).unwrap();
    assert!(pos("100") < pos("110") && pos("200") < pos("210") && pos("280") < pos("300"));
    assert!(pos("300") < pos("310") && pos("400") < pos("411") && pos("411") < pos("411a"));
    assert_eq!(codes.last().copied(), Some("440"));
    env.verify_clean().await;
}

#[tokio::test]
async fn closing_the_result_does_not_change_the_two_sides_or_the_split_of_420() {
    let env = company().await;
    let cat = Catalog::tt99().unwrap();
    env.db
        .closing_ops()
        .closing_post(&env.admin, FROM, TO)
        .await
        .expect("closing");
    let b01 = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    let v = |code: &str| b01.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(
        (v("420a"), v("420b"), v("420")),
        (4_000_000, 1_000_000, 5_000_000)
    );
    assert_eq!((v("280"), v("440")), (672_000_000, 672_000_000));
    assert!(b01.checks.iter().all(|c| c.ok));
    assert_eq!(
        b01.rows.iter().find(|r| r.code == "280").unwrap().values[1],
        0
    );
    env.verify_clean().await;
}
