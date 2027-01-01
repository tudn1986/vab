use time::macros::date;
use vab_app::input::{OpeningLineInput, OpeningSaveInput};
use vab_app::stock::*;
use vab_testkit::*;

fn op(account: vab_domain::AccountId, side: &str, amount: i64) -> OpeningLineInput {
    OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id: None,
        currency: None,
        original: None,
        rate: None,
    }
}

fn save(replace: Option<&str>, reason: Option<&str>, preview: bool) -> OpeningSaveInput {
    let mut s = OpeningSaveInput::new();
    s.replace = replace.map(Into::into);
    s.reason = reason.map(Into::into);
    s.preview = preview;
    s
}

fn amount_of(v: &vab_app::closing::OpeningView, code: &str) -> i64 {
    v.lines
        .iter()
        .filter(|l| l.account_code == code && !l.balancing)
        .map(|l| l.amount)
        .sum()
}

#[tokio::test]
async fn replacing_part_of_the_opening_keeps_the_rest_and_a_preview_writes_nothing() {
    let env = env().await;
    let (a111, a112, a4118) = (
        env.account("111").await,
        env.account("112").await,
        env.account("4118").await,
    );
    let svc = env.db.closing_ops();
    svc.set_opening(
        &env.admin,
        &[
            op(a111, "debit", 10_000_000),
            op(a112, "debit", 5_000_000),
            op(a4118, "credit", 15_000_000),
        ],
    )
    .await
    .unwrap();
    let v = svc.get_opening(&env.admin).await.unwrap();
    assert_eq!((v.debit_total, v.credit_total), (15_000_000, 15_000_000));
    assert!(!v.has_postings);
    assert_eq!(v.date, "2026-01-01");

    let part = [
        op(a112, "debit", 7_000_000),
        op(a4118, "credit", 17_000_000),
    ];
    let e = svc
        .save_opening(&env.admin, &part, &save(None, None, false))
        .await
        .unwrap_err();
    assert_eq!(e.code, "opening_exists", "{e:?}");
    let p = svc
        .save_opening(&env.admin, &part, &save(Some("accounts"), None, true))
        .await
        .unwrap();
    assert!(p.preview);
    assert_eq!(p.kept_lines, 1);
    assert_eq!(
        amount_of(&svc.get_opening(&env.admin).await.unwrap(), "112"),
        5_000_000
    );
    let r = svc
        .save_opening(&env.admin, &part, &save(Some("accounts"), None, false))
        .await
        .unwrap();
    assert!(!r.preview);
    let v = svc.get_opening(&env.admin).await.unwrap();
    assert_eq!(amount_of(&v, "111"), 10_000_000);
    assert_eq!(amount_of(&v, "112"), 7_000_000);
    assert_eq!(amount_of(&v, "4118"), 17_000_000);
    assert_eq!(v.debit_total, 17_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn changing_the_opening_after_postings_needs_a_reason() {
    let env = env().await;
    let (a111, a4118) = (env.account("111").await, env.account("4118").await);
    let svc = env.db.closing_ops();
    svc.set_opening(
        &env.admin,
        &[
            op(a111, "debit", 10_000_000),
            op(a4118, "credit", 10_000_000),
        ],
    )
    .await
    .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("6422", "111", 1_000)],
            ),
            None,
        )
        .await
        .unwrap();
    assert!(svc.get_opening(&env.admin).await.unwrap().has_postings);
    let lines = [
        op(a111, "debit", 12_000_000),
        op(a4118, "credit", 12_000_000),
    ];
    let e = svc
        .save_opening(&env.admin, &lines, &save(Some("all"), None, false))
        .await
        .unwrap_err();
    assert_eq!(e.code, "opening_reason_required", "{e:?}");
    svc.save_opening(
        &env.admin,
        &lines,
        &save(Some("all"), Some("Sửa theo biên bản kiểm kê quỹ"), false),
    )
    .await
    .unwrap();
    assert_eq!(
        amount_of(&svc.get_opening(&env.admin).await.unwrap(), "111"),
        12_000_000
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn accounts_of_classes_5_to_9_have_no_opening_balance() {
    let env = env().await;
    let (a111, a511) = (env.account("111").await, env.account("511").await);
    let e = env
        .db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[op(a111, "debit", 1_000_000), op(a511, "credit", 1_000_000)],
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "opening_account_class", "{e:?}");
}

async fn stock_env() -> TestEnv {
    let env = env().await;
    env.db
        .stock()
        .add_warehouse(
            &env.admin,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho 1".into(),
            },
        )
        .await
        .unwrap();
    for code in ["H1", "H2"] {
        env.db
            .stock()
            .add_stock_item(
                &env.admin,
                &NewStockItemInput {
                    code: code.into(),
                    name: format!("Hàng {code}"),
                    unit: "cái".into(),
                    method: "moving_average".into(),
                    inventory_account: "156".into(),
                    cogs_account: "632".into(),
                },
            )
            .await
            .unwrap();
    }
    env
}

fn opening(item: &str, d: time::Date, qty: &str, amount: i64, replace: bool) -> StockOpeningInput {
    StockOpeningInput {
        item: item.into(),
        warehouse: "K1".into(),
        date: d,
        qty: qty.into(),
        amount,
        memo: String::new(),
        replace,
    }
}

#[tokio::test]
async fn stock_opening_is_once_per_item_on_the_start_date_and_can_be_cancelled_until_used() {
    let env = stock_env().await;
    let st = env.db.stock();
    let a = &env.admin;
    let start = date!(2026 - 01 - 01);
    let e = st
        .stock_opening(
            a,
            &opening("H1", date!(2026 - 02 - 01), "10", 1_000_000, false),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "stock_opening_date", "{e:?}");
    st.stock_opening(a, &opening("H1", start, "10", 1_000_000, false))
        .await
        .unwrap();
    let e = st
        .stock_opening(a, &opening("H1", start, "10", 1_000_000, false))
        .await
        .unwrap_err();
    assert_eq!(e.code, "stock_opening_exists", "{e:?}");
    st.stock_opening(a, &opening("H1", start, "12", 1_200_000, true))
        .await
        .unwrap();
    let sum = st
        .stock_summary(a, start, date!(2026 - 01 - 31), None, None)
        .await
        .unwrap();
    let h1 = sum.iter().find(|r| r.item == "H1").unwrap();
    assert_eq!(
        (h1.opening_qty.as_str(), h1.opening_amount),
        ("12", 1_200_000)
    );
    assert_eq!((h1.in_qty.as_str(), h1.in_amount), ("0", 0));

    let m = st
        .stock_opening(a, &opening("H2", start, "5", 500_000, false))
        .await
        .unwrap();
    st.stock_cancel_opening(a, m.id).await.unwrap();
    let m = st
        .stock_opening(a, &opening("H2", start, "5", 500_000, false))
        .await
        .unwrap();
    st.stock_receipt(
        a,
        &StockReceiptInput {
            item: "H2".into(),
            warehouse: "K1".into(),
            date: date!(2026 - 01 - 15),
            qty: "1".into(),
            amount: 100_000,
            counter_account: "111".into(),
            object_code: None,
            memo: String::new(),
            inventory_account: None,
        },
        None,
    )
    .await
    .unwrap();
    let e = st.stock_cancel_opening(a, m.id).await.unwrap_err();
    assert_eq!(e.code, "stock_opening_in_use", "{e:?}");
    let e = st
        .stock_opening(a, &opening("H2", start, "6", 600_000, true))
        .await
        .unwrap_err();
    assert_eq!(e.code, "stock_opening_in_use", "{e:?}");

    for p in env.db.catalog_ops().list_periods(a).await.unwrap() {
        if p.start == start {
            env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
        }
    }
    let h1_move = st.stock_card(a, "H1", Some("K1")).await.unwrap();
    assert!(!h1_move.is_empty());
    assert!(
        st.stock_opening(a, &opening("H1", start, "13", 1_300_000, true))
            .await
            .is_err()
    );
}
