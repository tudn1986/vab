use time::macros::date;
use vab_app::stock::*;
use vab_testkit::*;

fn item(code: &str, method: &str) -> NewStockItemInput {
    NewStockItemInput {
        code: code.into(),
        name: format!("Hàng {code}"),
        unit: "cái".into(),
        method: method.into(),
        inventory_account: "156".into(),
        cogs_account: "632".into(),
    }
}

fn receipt(code: &str, d: time::Date, qty: &str, amount: i64) -> StockReceiptInput {
    StockReceiptInput {
        item: code.into(),
        warehouse: "K1".into(),
        date: d,
        qty: qty.into(),
        amount,
        counter_account: "111".into(),
        object_code: None,
        memo: String::new(),
        inventory_account: None,
    }
}

fn issue(code: &str, d: time::Date, qty: &str, lots: Vec<(i64, &str)>) -> StockIssueInput {
    StockIssueInput {
        item: code.into(),
        warehouse: "K1".into(),
        date: d,
        qty: qty.into(),
        memo: String::new(),
        lots: lots
            .into_iter()
            .map(|(id, q)| IssueLotInput {
                receipt_move_id: id,
                qty: q.into(),
            })
            .collect(),
        inventory_account: None,
        debit_account: None,
    }
}

async fn setup() -> TestEnv {
    let env = env_with(false).await;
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
        .expect("warehouse");
    env
}

#[tokio::test]
async fn an_issue_costs_exactly_the_lots_it_names() {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_stock_item(a, &item("D1", "specific"))
        .await
        .expect("item");
    let la = env
        .db
        .stock()
        .stock_receipt(
            a,
            &receipt("D1", date!(2026 - 06 - 01), "2", 1_000_000),
            None,
        )
        .await
        .unwrap();
    let lb = env
        .db
        .stock()
        .stock_receipt(a, &receipt("D1", date!(2026 - 06 - 02), "3", 300_000), None)
        .await
        .unwrap();

    let lots = env.db.stock().stock_lots(a, "D1", "K1").await.unwrap();
    assert_eq!(lots.len(), 2);
    assert_eq!(lots[0].remaining_qty, "2");

    let err = env
        .db
        .stock()
        .stock_issue(a, &issue("D1", date!(2026 - 06 - 05), "1", vec![]))
        .await
        .expect_err("no lots");
    assert_eq!(err.code, "invalid_input");
    let err = env
        .db
        .stock()
        .stock_issue(
            a,
            &issue("D1", date!(2026 - 06 - 05), "2", vec![(la.id, "1")]),
        )
        .await
        .expect_err("sum");
    assert_eq!(err.code, "invalid_input");
    let err = env
        .db
        .stock()
        .stock_issue(
            a,
            &issue("D1", date!(2026 - 06 - 05), "3", vec![(la.id, "3")]),
        )
        .await
        .expect_err("over lot");
    assert_eq!(err.code, "insufficient_lot");

    let i1 = env
        .db
        .stock()
        .stock_issue(
            a,
            &issue(
                "D1",
                date!(2026 - 06 - 05),
                "3",
                vec![(la.id, "1"), (lb.id, "2")],
            ),
        )
        .await
        .expect("issue");
    let rem: Vec<String> = env
        .db
        .stock()
        .stock_lots(a, "D1", "K1")
        .await
        .unwrap()
        .into_iter()
        .map(|l| l.remaining_qty)
        .collect();
    assert_eq!(rem, vec!["1", "1"]);
    let err = env
        .db
        .stock()
        .stock_cancel_receipt(
            a,
            la.id,
            &StockCancelInput {
                reason: "x".into(),
                date: None,
            },
        )
        .await
        .expect_err("in use");
    assert_eq!(err.code, "receipt_in_use");

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 06 - 30))
        .await
        .expect("post");
    assert_eq!(run.total_cost, 700_000);
    assert_eq!(env.nets().await.get("632").copied().unwrap_or(0), 700_000);

    env.db
        .stock()
        .stock_issue(
            a,
            &issue("D1", date!(2026 - 07 - 01), "1", vec![(la.id, "1")]),
        )
        .await
        .expect("issue 2");
    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 07 - 31))
        .await
        .expect("post 2");
    assert_eq!(run.total_cost, 500_000);

    let i3 = env
        .db
        .stock()
        .stock_issue(
            a,
            &issue("D1", date!(2026 - 08 - 01), "1", vec![(lb.id, "1")]),
        )
        .await
        .expect("issue 3");
    env.db
        .stock()
        .stock_cancel_issue(a, i3.id)
        .await
        .expect("cancel");
    assert_eq!(
        env.db
            .stock()
            .stock_lots(a, "D1", "K1")
            .await
            .unwrap()
            .len(),
        1
    );
    let _ = i1;
    env.verify_clean().await;
}

#[tokio::test]
async fn other_methods_refuse_lots_and_specific_refuses_unsupported_flows() {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_stock_item(a, &item("N1", "moving_average"))
        .await
        .unwrap();
    env.db
        .stock()
        .add_stock_item(a, &item("D2", "specific"))
        .await
        .unwrap();
    let r = env
        .db
        .stock()
        .stock_receipt(a, &receipt("N1", date!(2026 - 06 - 01), "5", 500_000), None)
        .await
        .unwrap();
    env.db
        .stock()
        .stock_receipt(a, &receipt("D2", date!(2026 - 06 - 01), "5", 500_000), None)
        .await
        .unwrap();

    let err = env
        .db
        .stock()
        .stock_issue(
            a,
            &issue("N1", date!(2026 - 06 - 05), "1", vec![(r.id, "1")]),
        )
        .await
        .expect_err("lots on avg");
    assert_eq!(err.code, "invalid_input");

    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K2".into(),
                name: "Kho 2".into(),
            },
        )
        .await
        .unwrap();
    let err = env
        .db
        .stock()
        .stock_transfer(
            a,
            &StockTransferInput {
                item: "D2".into(),
                from_warehouse: "K1".into(),
                to_warehouse: "K2".into(),
                date: date!(2026 - 06 - 05),
                qty: "1".into(),
                memo: String::new(),
                inventory_account: None,
            },
        )
        .await
        .expect_err("transfer");
    assert_eq!(err.code, "invalid_input");

    let err = env
        .db
        .stock()
        .stock_stocktake(
            a,
            &StocktakeInput {
                item: "D2".into(),
                warehouse: "K1".into(),
                date: date!(2026 - 06 - 30),
                counted_qty: "4".into(),
                loss_account: None,
                gain_account: None,
                gain_amount: None,
                memo: String::new(),
                inventory_account: None,
            },
        )
        .await
        .expect_err("stocktake loss");
    assert_eq!(err.code, "invalid_input");
}

#[tokio::test]
async fn migration_0008_keeps_existing_stock_rows() {
    use vab_store_sqlite::Db;
    let dir = temp_dir("mig8");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let path = data.join("old.vab");
    let db = Db::create_file_at_version(&path, 7).await.expect("v7");
    {
        let mut c = db.write_conn().await.unwrap();
        for sql in [
            "INSERT INTO app_user (id, username, display_name, password_hash, created_at) VALUES (x'01', 'u', 'U', 'x', '2026-01-01')",
            "INSERT INTO warehouse (id, code, name) VALUES (x'02', 'K1', 'Kho 1')",
            "INSERT INTO stock_item (id, code, name, unit, method, inventory_account, cogs_account) VALUES (x'03', 'H1', 'Hàng 1', 'cái', 'fifo', '156', '632')",
            "INSERT INTO stock_move (item_id, warehouse_id, move_date, kind, qty, amount, created_by, created_at) VALUES (x'03', x'02', '2026-01-02', 'receipt', '5', 500000, x'01', '2026-01-02')",
            "INSERT INTO stocktake (stocktake_date, item_id, warehouse_id, book_qty, counted_qty, diff_qty, move_id, memo, created_by, created_at) VALUES ('2026-01-31', x'03', x'02', '5', '5', '0', 1, '', x'01', '2026-01-31')",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
                .execute(&mut *c)
                .await
                .expect(sql);
        }
    }
    db.close().await;
    let db = Db::open_file(&path)
        .await
        .expect("migrates v7 → v8 with rows");
    let mut c = db.write_conn().await.unwrap();
    let n: (i64,) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM stock_item) * 100 + (SELECT COUNT(*) FROM stock_move) * 10 + (SELECT COUNT(*) FROM stocktake)")
        .fetch_one(&mut *c).await.unwrap();
    assert_eq!(n.0, 111);
    let bad: Vec<(String,)> = sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
        .fetch_all(&mut *c)
        .await
        .unwrap();
    assert!(bad.is_empty(), "khóa ngoại hỏng: {bad:?}");
    let v: (String,) = sqlx::query_as("SELECT value FROM meta WHERE key = 'schema_version'")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(v.0, vab_store_sqlite::SCHEMA_VERSION.to_string());
    sqlx::query("INSERT INTO stock_item (id, code, name, unit, method, inventory_account, cogs_account) VALUES (x'04', 'H2', 'Hàng 2', 'cái', 'specific', '156', '632')")
        .execute(&mut *c).await.expect("specific allowed");
}
