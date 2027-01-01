use time::macros::date;
use vab_app::stock::*;
use vab_testkit::*;

fn count(code: &str, counted: &str, gain: Option<i64>) -> StocktakeInput {
    StocktakeInput {
        item: code.into(),
        warehouse: "K1".into(),
        date: date!(2026 - 05 - 31),
        counted_qty: counted.into(),
        loss_account: None,
        gain_account: None,
        gain_amount: gain,
        memo: String::new(),
        inventory_account: None,
    }
}

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    let a = &env.admin;
    let st = env.db.stock();
    st.add_warehouse(
        a,
        &NewWarehouseInput {
            code: "K1".into(),
            name: "Kho 1".into(),
        },
    )
    .await
    .unwrap();
    for code in ["H1", "H2", "H3"] {
        st.add_stock_item(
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
        .unwrap();
        st.stock_receipt(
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
        .unwrap();
    }
    env
}

#[tokio::test]
async fn a_whole_warehouse_count_posts_every_line_or_none() {
    let env = setup().await;
    let a = &env.admin;
    let st = env.db.stock();
    let bad = StocktakeBatchInput {
        lines: vec![
            count("H1", "8", None),
            count("H2", "12", None),
            count("H3", "10", None),
        ],
    };
    let e = st.stock_stocktake_batch(a, &bad).await.unwrap_err();
    assert!(e.message_vi.starts_with("Dòng 2 (H2)"), "{}", e.message_vi);
    assert!(
        st.stock_stocktakes(a).await.unwrap().is_empty(),
        "nothing saved"
    );

    let mut other = count("H3", "10", None);
    other.warehouse = "K2".into();
    let mixed = StocktakeBatchInput {
        lines: vec![count("H1", "8", None), other],
    };
    assert_eq!(
        st.stock_stocktake_batch(a, &mixed).await.unwrap_err().code,
        "invalid_input"
    );
    let twice = StocktakeBatchInput {
        lines: vec![count("H1", "8", None), count("H1", "9", None)],
    };
    assert_eq!(
        st.stock_stocktake_batch(a, &twice).await.unwrap_err().code,
        "invalid_input"
    );
    let empty = StocktakeBatchInput { lines: vec![] };
    assert!(st.stock_stocktake_batch(a, &empty).await.is_err());

    let good = StocktakeBatchInput {
        lines: vec![
            count("H1", "8", None),
            count("H2", "12", Some(200_000)),
            count("H3", "10", None),
        ],
    };
    let done = st.stock_stocktake_batch(a, &good).await.unwrap();
    let diffs: Vec<_> = done
        .iter()
        .map(|t| (t.item.as_str(), t.diff_qty.as_str()))
        .collect();
    assert_eq!(diffs, vec![("H1", "-2"), ("H2", "2"), ("H3", "0")]);
    assert!(done[0].move_id.is_some() && done[1].move_id.is_some() && done[2].move_id.is_none());
    assert_eq!(st.stock_stocktakes(a).await.unwrap().len(), 3);
    let n = env.nets().await;
    assert_eq!(
        n["156"],
        3_000_000 + 200_000,
        "surplus booked now, shortage waits for costing"
    );
    assert_eq!(n["3381"], -200_000);
    env.verify_clean().await;
}
