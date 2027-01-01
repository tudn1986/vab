use time::macros::date;
use vab_app::input::VoucherLineInput;
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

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

fn val(r: &StatementResult, code: &str) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("{code}"))
        .values[0]
}

#[tokio::test]
async fn revaluation_through_413_nets_into_515_and_shows_on_b03_61() {
    let env = env().await;
    let a = &env.admin;
    for (d, r) in [
        (date!(2026 - 06 - 10), "25000"),
        (date!(2026 - 12 - 31), "25500"),
    ] {
        env.db
            .catalog_ops()
            .set_exchange_rate(a, "USD", d, r)
            .await
            .unwrap();
    }
    let supp = env.object("NCC-US", "supplier").await;
    env.db
        .save_and_post(
            a,
            &usd_voucher("BC", date!(2026 - 06 - 10), vec![usd("112", "711", 10_000)]),
            None,
        )
        .await
        .unwrap();
    let mut buy = usd("156", "331", 5_000);
    buy.credit_object = Some(supp);
    env.db
        .save_and_post(
            a,
            &usd_voucher("PKT", date!(2026 - 06 - 10), vec![buy]),
            None,
        )
        .await
        .unwrap();
    let done = env
        .db
        .closing_ops()
        .fx_revaluation_post_413(a, date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert_eq!((done.gain, done.loss), (50_000, 25_000));
    let n = env.nets().await;
    assert_eq!(n["112"], 100 * 25_500);
    assert_eq!(n["331"], -(50 * 25_500));
    assert_eq!(
        n.get("413").copied().unwrap_or(0),
        0,
        "413 được kết chuyển hết"
    );
    assert_eq!(n["515"], -25_000, "chỉ ghi chênh lệch thuần");
    for tk in ["635", "6351", "6358"] {
        assert_eq!(n.get(tk).copied().unwrap_or(0), 0, "{tk}");
    }
    assert!(
        env.db
            .closing_ops()
            .fx_revaluation_post_413(a, date!(2026 - 12 - 31))
            .await
            .is_err()
    );
    let cat = Catalog::tt99().unwrap();
    let b03 = run_statement(
        &env.db,
        &cat,
        "B03",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    assert_eq!(
        val(&b03, "61"),
        50_000,
        "đánh giá lại tiền gửi ngoại tệ vào mã 61"
    );
    for ma in ["04", "07", "27", "45", "60"] {
        assert_eq!(val(&b03, ma), 0, "mã {ma}");
    }
    assert_eq!(val(&b03, "50"), 2_500_000);
    assert_eq!(val(&b03, "70"), 2_550_000);
    env.verify_clean().await;
}
