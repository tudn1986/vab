use time::macros::date;
use vab_app::assets::*;
use vab_app::stock::StockCancelInput;
use vab_app::trade::TradeInvoice;
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

fn val(r: &StatementResult, code: &str) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("{code}"))
        .values[0]
}

fn deal(partner: &str, amount: i64, series: &str) -> AssetDisposeDeal {
    AssetDisposeDeal {
        partner: partner.into(),
        invoice: Some(TradeInvoice {
            form_no: "1".into(),
            series: series.into(),
            number: "7".into(),
            date: date!(2026 - 06 - 20),
            kind: String::new(),
        }),
        amount,
        vat_code: Some("10".into()),
        settlement: "cash".into(),
        account: None,
        description: String::new(),
    }
}

#[tokio::test]
async fn disposal_cash_goes_to_b03_22_net_and_leaves_operating_codes() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    for l in [
        line("211", "112", 120_000_000),
        line("111", "711", 5_000_000),
    ] {
        env.db
            .save_and_post(a, &voucher("PKT", date!(2026 - 03 - 10), vec![l]), None)
            .await
            .unwrap();
    }
    let card = env
        .db
        .assets()
        .add_asset(
            a,
            &NewAssetInput {
                code: "M1".into(),
                name: "Máy M1".into(),
                kind: "fixed".into(),
                cost_account: String::new(),
                credit_account: String::new(),
                expense_account: "6424".into(),
                cost: 120_000_000,
                salvage: 0,
                life_months: 120,
                in_service: date!(2026 - 03 - 15),
                start_rule: String::new(),
                depreciated_before: None,
                method: String::new(),
                total_units: 0,
                note: String::new(),
            },
        )
        .await
        .unwrap();
    for m in ["2026-04", "2026-05", "2026-06"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    env.db
        .assets()
        .dispose_asset(
            a,
            card.id,
            &AssetDisposeInput {
                date: date!(2026 - 06 - 20),
                reason: "Bán máy cũ".into(),
                loss_account: String::new(),
                sale: Some(deal("KH1", 100_000_000, "C26TAA")),
                expense: Some(deal("NCC1", 2_000_000, "C26TBB")),
            },
        )
        .await
        .unwrap();
    let cat = Catalog::tt99().unwrap();
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    let b03 = run_statement(&env.db, &cat, "B03", from, to).await.unwrap();
    assert_eq!(val(&b03, "22"), 107_800_000);
    assert_eq!(val(&b03, "21"), -120_000_000);
    for code in ["01", "02", "07"] {
        assert_eq!(val(&b03, code), 0, "{code}");
    }
    assert_eq!(val(&b03, "06"), 5_000_000);
    assert_eq!(val(&b03, "45"), 0);
    assert_eq!(val(&b03, "50"), -7_200_000);

    env.db
        .assets()
        .undispose_asset(
            a,
            card.id,
            &StockCancelInput {
                reason: "Nhầm".into(),
                date: None,
            },
        )
        .await
        .unwrap();
    let b03 = run_statement(&env.db, &cat, "B03", from, to).await.unwrap();
    for code in ["01", "02", "07", "22", "45"] {
        assert_eq!(val(&b03, code), 0, "{code} sau hủy");
    }
    assert_eq!(val(&b03, "50"), -115_000_000);
    env.verify_clean().await;
}
