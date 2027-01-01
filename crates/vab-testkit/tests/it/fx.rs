use time::macros::date;
use vab_app::input::VoucherLineInput;
use vab_testkit::*;

async fn rates(env: &TestEnv) {
    for (d, r) in [
        (date!(2026 - 03 - 05), "24000"),
        (date!(2026 - 06 - 10), "25000"),
        (date!(2026 - 12 - 31), "25500"),
    ] {
        env.db
            .catalog_ops()
            .set_exchange_rate(&env.admin, "USD", d, r)
            .await
            .unwrap();
    }
}

fn usd(debit: &str, credit: &str, cents: i64) -> VoucherLineInput {
    VoucherLineInput {
        debit_code: Some(debit.into()),
        credit_code: Some(credit.into()),
        original: Some(cents),
        ..Default::default()
    }
}

fn usd_voucher(
    ty: &str,
    d: time::Date,
    lines: Vec<VoucherLineInput>,
) -> vab_app::input::VoucherInput {
    let mut v = voucher(ty, d, lines);
    v.currency = Some("USD".into());
    v
}

#[tokio::test]
async fn sale_payment_and_revaluation_follow_tt99() {
    let env = env().await;
    rates(&env).await;
    let cust = env.object("KH-US", "customer").await;
    let supp = env.object("NCC-US", "supplier").await;

    let mut sale = usd("131", "511", 10_000);
    sale.debit_object = Some(cust);
    let v = env
        .db
        .save_and_post(
            &env.admin,
            &usd_voucher("PKT", date!(2026 - 03 - 05), vec![sale]),
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        v.voucher.exchange_rate.unwrap().to_string(),
        "24000",
        "rate comes from the table"
    );
    assert_eq!(env.nets().await["131"], 2_400_000);

    let mut pay = usd("112", "131", 10_000);
    pay.credit_object = Some(cust);
    env.db
        .save_and_post(
            &env.admin,
            &usd_voucher("BC", date!(2026 - 06 - 10), vec![pay]),
            None,
        )
        .await
        .unwrap();
    let n = env.nets().await;
    assert_eq!(n["112"], 2_500_000);
    assert_eq!(n["131"], 0);
    assert_eq!(n["515"], -100_000, "realised exchange gain");

    let mut buy = usd("156", "331", 5_000);
    buy.credit_object = Some(supp);
    env.db
        .save_and_post(
            &env.admin,
            &usd_voucher("PKT", date!(2026 - 06 - 10), vec![buy]),
            None,
        )
        .await
        .unwrap();
    assert_eq!(env.nets().await["331"], -1_250_000);

    let at = date!(2026 - 12 - 31);
    let pre = env
        .db
        .closing_ops()
        .fx_revaluation_preview(&env.admin, at)
        .await
        .unwrap();
    assert_eq!(pre.lines.len(), 2);
    let l112 = pre.lines.iter().find(|l| l.account_code == "112").unwrap();
    assert_eq!(l112.diff, 50_000, "100.00 USD * (25,500 - 25,000)");
    let l331 = pre.lines.iter().find(|l| l.account_code == "331").unwrap();
    assert_eq!(l331.diff, -25_000, "owing 50.00 USD more VND: a loss");
    assert_eq!((pre.gain, pre.loss), (50_000, 25_000));
    assert_eq!(
        l331.object.as_deref(),
        Some("NCC-US"),
        "revaluation is per debtor / creditor"
    );
    let done = env
        .db
        .closing_ops()
        .fx_revaluation_post(&env.admin, at)
        .await
        .unwrap();
    assert!(done.entry_no.is_some());
    let n = env.nets().await;
    assert_eq!(n["112"], 100 * 25_500);
    assert_eq!(n["331"], -(50 * 25_500));
    assert_eq!(n["515"], -150_000);
    assert_eq!(n["6358"], 25_000);
    assert_eq!(
        env.db
            .closing_ops()
            .fx_revaluation_post(&env.admin, at)
            .await
            .unwrap_err()
            .code,
        "nothing_to_do"
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn rate_tolerance_needs_a_reason_above_one_percent() {
    let env = env().await;
    rates(&env).await;
    let cust = env.object("KH-US", "customer").await;
    let mk = |rate: &str, reason: &str| {
        let mut l = usd("131", "511", 10_000);
        l.debit_object = Some(cust);
        let mut v = usd_voucher("PKT", date!(2026 - 03 - 05), vec![l]);
        v.exchange_rate = Some(rate.into());
        v.rate_reason = reason.into();
        v
    };
    env.db
        .save_voucher(&env.admin, None, &mk("24216", ""), None)
        .await
        .expect("0.9% is within tolerance");
    let e = env
        .db
        .save_voucher(&env.admin, None, &mk("24264", ""), None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "fx_rate_reason_required");
    assert_eq!(e.http_status(), 422);
    env.db
        .save_voucher(
            &env.admin,
            None,
            &mk("24264", "Tỷ giá ngân hàng thực tế"),
            None,
        )
        .await
        .expect("with a reason");
}

#[tokio::test]
async fn foreign_posting_needs_the_option_and_a_rate() {
    let env = env_with(false).await;
    let mut l = usd("112", "511", 100);
    l.rate = Some("25000".into());
    let mut v = usd_voucher("PKT", date!(2026 - 03 - 05), vec![l]);
    v.exchange_rate = Some("25000".into());
    assert_eq!(
        env.db
            .save_voucher(&env.admin, None, &v, None)
            .await
            .unwrap_err()
            .code,
        "fx_invalid"
    );
    let env = env_with(true).await;
    let l = usd("112", "511", 100);
    let v = usd_voucher("PKT", date!(2026 - 03 - 05), vec![l]);
    assert_eq!(
        env.db
            .save_voucher(&env.admin, None, &v, None)
            .await
            .unwrap_err()
            .code,
        "fx_invalid",
        "no table rate and none typed"
    );
}

#[tokio::test]
async fn manual_conversion_is_kept_and_flagged() {
    let env = env().await;
    rates(&env).await;
    let mut l = usd("112", "511", 10_000);
    l.amount = Some(2_399_000);
    let v = env
        .db
        .save_and_post(
            &env.admin,
            &usd_voucher("PKT", date!(2026 - 03 - 05), vec![l]),
            None,
        )
        .await
        .unwrap();
    let f = v.voucher.lines[0].amount.foreign.as_ref().unwrap();
    assert!(f.manual);
    assert_eq!(v.voucher.lines[0].amount.amount.get(), 2_399_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn exchange_differences_go_to_the_sub_accounts_of_515_and_635() {
    let env = env().await;
    rates(&env).await;
    let cust = env.object("KH-US", "customer").await;
    for (parent, code, name) in [
        ("515", "5151", "Lãi tiền gửi"),
        ("515", "5152", "Lãi chênh lệch tỷ giá"),
    ] {
        let input = vab_app::input::NewAccountInput {
            code: code.into(),
            name: name.into(),
            parent: env.account(parent).await,
            policy_note: String::new(),
            move_balance: None,
        };
        env.db
            .catalog_ops()
            .add_account(&env.admin, &input)
            .await
            .unwrap();
    }
    let mut sale = usd("131", "511", 10_000);
    sale.debit_object = Some(cust);
    let sale = usd_voucher("PKT", date!(2026 - 03 - 05), vec![sale]);
    env.db.save_and_post(&env.admin, &sale, None).await.unwrap();
    let mut pay = usd("112", "131", 10_000);
    pay.credit_object = Some(cust);
    let pay = usd_voucher("BC", date!(2026 - 06 - 10), vec![pay]);
    env.db.save_and_post(&env.admin, &pay, None).await.unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n.get("515").copied().unwrap_or(0), n["5152"]),
        (0, -100_000)
    );
    let mut c = env.db.write_conn().await.unwrap();
    for q in [
        "UPDATE meta SET value = '635' WHERE key = 'special.fx_loss'",
        "UPDATE account SET name = 'Chi phí khác về vốn' WHERE code = '6358'",
    ] {
        sqlx::query(q).execute(&mut *c).await.unwrap();
    }
    drop(c);
    let at = date!(2026 - 12 - 31);
    let e = env
        .db
        .closing_ops()
        .fx_revaluation_post(&env.admin, at)
        .await
        .unwrap_err();
    assert_eq!(e.code, "account_ambiguous");
    let v = vab_app::appsettings::AppSettingInput {
        value: r#"{"fx_loss":"6358"}"#.into(),
    };
    env.db
        .appsettings()
        .set_app_setting(&env.admin, "default_accounts", &v)
        .await
        .unwrap();
    env.db
        .closing_ops()
        .fx_revaluation_post(&env.admin, at)
        .await
        .unwrap();
    assert_eq!(env.nets().await["5152"], -150_000);
    env.verify_clean().await;
}
