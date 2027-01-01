use time::macros::date;
use vab_app::stock::*;
use vab_testkit::*;

fn count(code: &str, d: time::Date, counted: &str) -> StocktakeInput {
    StocktakeInput {
        item: code.into(),
        warehouse: "K1".into(),
        date: d,
        counted_qty: counted.into(),
        loss_account: None,
        gain_account: None,
        gain_amount: None,
        memo: String::new(),
        inventory_account: None,
    }
}

async fn setup(code: &str) -> TestEnv {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho 1".into(),
            },
        )
        .await
        .expect("warehouse");
    env.db
        .stock()
        .add_stock_item(
            a,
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
        .expect("item");
    env.db
        .stock()
        .stock_receipt(
            a,
            &StockReceiptInput {
                item: code.into(),
                warehouse: "K1".into(),
                date: date!(2026 - 05 - 01),
                qty: "10".into(),
                amount: 1_000_000,
                counter_account: "111".into(),
                object_code: None,
                memo: String::new(),
                inventory_account: None,
            },
            None,
        )
        .await
        .expect("receipt");
    env
}

#[tokio::test]
async fn a_shortage_becomes_an_issue_costed_to_1381_not_632() {
    let env = setup("H1").await;
    let a = &env.admin;

    let t = env
        .db
        .stock()
        .stock_stocktake(a, &count("H1", date!(2026 - 05 - 31), "8"))
        .await
        .expect("stocktake");
    assert_eq!((t.book_qty.as_str(), t.diff_qty.as_str()), ("10", "-2"));
    assert!(t.move_id.is_some() && t.amount.is_none());

    let card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K1"))
        .await
        .expect("card");
    assert_eq!(card.last().unwrap().running_qty, "8");

    let err = env
        .db
        .stock()
        .stock_cancel_issue(a, t.move_id.unwrap())
        .await
        .expect_err("owned");
    assert_eq!(err.code, "owned_by_stocktake");

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 05 - 31))
        .await
        .expect("post");
    assert_eq!(run.total_cost, 200_000);
    let nets = env.nets().await;
    assert_eq!(nets.get("1381").copied().unwrap_or(0), 200_000);
    assert_eq!(nets.get("632").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("156").copied().unwrap_or(0), 800_000);

    let list = env.db.stock().stock_stocktakes(a).await.expect("list");
    assert_eq!(list[0].amount, Some(200_000));

    let err = env
        .db
        .stock()
        .stock_cancel_stocktake(
            a,
            t.id,
            &StockCancelInput {
                reason: "nhầm".into(),
                date: None,
            },
        )
        .await
        .expect_err("costed");
    assert_eq!(err.code, "issue_costed");
    env.verify_clean().await;
}

#[tokio::test]
async fn a_surplus_needs_a_value_and_posts_to_3381_and_can_be_reversed() {
    let env = setup("H2").await;
    let a = &env.admin;

    let err = env
        .db
        .stock()
        .stock_stocktake(a, &count("H2", date!(2026 - 05 - 31), "12"))
        .await
        .expect_err("needs value");
    assert_eq!(err.code, "invalid_input");

    let mut input = count("H2", date!(2026 - 05 - 31), "12");
    input.gain_amount = Some(150_000);
    let t = env
        .db
        .stock()
        .stock_stocktake(a, &input)
        .await
        .expect("stocktake");
    assert_eq!(t.diff_qty, "2");
    assert_eq!(t.amount, Some(150_000));
    let nets = env.nets().await;
    assert_eq!(nets.get("156").copied().unwrap_or(0), 1_150_000);
    assert_eq!(nets.get("3381").copied().unwrap_or(0), -150_000);

    let err = env
        .db
        .stock()
        .stock_cancel_receipt(
            a,
            t.move_id.unwrap(),
            &StockCancelInput {
                reason: "x".into(),
                date: None,
            },
        )
        .await
        .expect_err("owned");
    assert_eq!(err.code, "owned_by_stocktake");

    env.db
        .stock()
        .stock_cancel_stocktake(
            a,
            t.id,
            &StockCancelInput {
                reason: "đếm nhầm".into(),
                date: Some(date!(2026 - 05 - 31)),
            },
        )
        .await
        .expect("cancel");
    assert_eq!(env.nets().await.get("3381").copied().unwrap_or(0), 0);
    assert!(
        env.db
            .stock()
            .stock_stocktakes(a)
            .await
            .expect("list")
            .is_empty()
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_match_only_records_and_a_count_before_later_movements_is_refused() {
    let env = setup("H3").await;
    let a = &env.admin;

    let t = env
        .db
        .stock()
        .stock_stocktake(a, &count("H3", date!(2026 - 05 - 31), "10"))
        .await
        .expect("match");
    assert_eq!(t.diff_qty, "0");
    assert!(t.move_id.is_none());
    env.db
        .stock()
        .stock_cancel_stocktake(
            a,
            t.id,
            &StockCancelInput {
                reason: "lập lại".into(),
                date: None,
            },
        )
        .await
        .expect("cancel a match");

    let err = env
        .db
        .stock()
        .stock_stocktake(a, &count("H3", date!(2026 - 04 - 30), "0"))
        .await
        .expect_err("later moves");
    assert_eq!(err.code, "stocktake_not_latest");

    let t = env
        .db
        .stock()
        .stock_stocktake(a, &count("H3", date!(2026 - 05 - 31), "0"))
        .await
        .expect("all missing");
    assert_eq!(t.diff_qty, "-10");
    env.db
        .stock()
        .stock_cancel_stocktake(
            a,
            t.id,
            &StockCancelInput {
                reason: "kiểm lại".into(),
                date: None,
            },
        )
        .await
        .expect("cancel shortage");
    let card = env
        .db
        .stock()
        .stock_card(a, "H3", Some("K1"))
        .await
        .expect("card");
    assert_eq!(card.last().unwrap().running_qty, "10");
    env.verify_clean().await;
}
