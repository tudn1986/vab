use time::macros::date;
use vab_app::ext101h::CurrencyInput;
use vab_testkit::*;

fn inp(code: &str, name: &str, mu: u8, active: bool) -> CurrencyInput {
    CurrencyInput {
        code: code.into(),
        name: name.into(),
        minor_units: mu,
        conversion: None,
        active,
    }
}

#[tokio::test]
async fn a_new_currency_can_be_added_renamed_and_rated() {
    let env = env().await;
    let x = env.db.ext101h();
    let c = x
        .save_currency(&env.admin, &inp("KRW", "Won Hàn Quốc", 0, true))
        .await
        .expect("add");
    assert_eq!(c.code.as_str(), "KRW");
    let list = env
        .db
        .catalog_ops()
        .list_currencies(&env.admin)
        .await
        .expect("list");
    assert!(
        list.iter()
            .any(|c| c.code.as_str() == "KRW" && c.minor_units == 0 && c.active)
    );
    x.save_currency(&env.admin, &inp("KRW", "Won  Hàn  Quốc (KRW)", 2, true))
        .await
        .expect("edit");
    let list = env
        .db
        .catalog_ops()
        .list_currencies(&env.admin)
        .await
        .expect("list");
    let k = list.iter().find(|c| c.code.as_str() == "KRW").expect("krw");
    assert_eq!((k.name.as_str(), k.minor_units), ("Won Hàn Quốc (KRW)", 2));
    env.db
        .catalog_ops()
        .set_exchange_rate(&env.admin, "KRW", date!(2026 - 03 - 01), "17.5")
        .await
        .expect("rate");
    for bad in [
        inp("kr", "x", 0, true),
        inp("KRW", " ", 0, true),
        inp("KRW", "x", 7, true),
    ] {
        let e = x.save_currency(&env.admin, &bad).await.expect_err("bad");
        assert_eq!(e.code, "invalid_input");
    }
    let e = x
        .save_currency(&env.admin, &inp("VND", "Đồng", 0, false))
        .await
        .expect_err("vnd");
    assert_eq!(e.code, "invalid_input");
    x.save_currency(&env.admin, &inp("KRW", "Won", 2, false))
        .await
        .expect("off");
    assert!(
        env.db
            .catalog_ops()
            .set_exchange_rate(&env.admin, "KRW", date!(2026 - 03 - 02), "17")
            .await
            .is_err()
    );
    let u = env.user("xem", &["XEM"], false).await;
    let e = x
        .save_currency(&u, &inp("THB", "Baht", 2, true))
        .await
        .expect_err("rights");
    assert_eq!(e.code, "forbidden");
}
