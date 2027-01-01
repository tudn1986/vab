use time::macros::date;
use vab_app::prodcost::*;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn out(code: &str, qty: &str, coef: Option<&str>) -> ProdOutputInput {
    ProdOutputInput {
        code: code.into(),
        qty: qty.into(),
        coef: coef.map(str::to_owned),
        warehouse: None,
    }
}

fn input(month: &str, wip_close: i64, outputs: Vec<ProdOutputInput>) -> ProdCostInput {
    ProdCostInput {
        month: month.into(),
        wip_close,
        acct_wip: None,
        acct_finished: None,
        outputs,
    }
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

#[tokio::test]
async fn two_months_of_costing_with_coefficients_and_ordered_cancel() {
    let env = env().await;
    let a = &env.admin;

    post(&env, date!(2026 - 01 - 10), "621", "111", 10_000_000).await;
    post(&env, date!(2026 - 01 - 12), "622", "111", 5_000_000).await;
    post(&env, date!(2026 - 01 - 20), "6271", "111", 3_000_000).await;
    let jan = input(
        "2026-01",
        3_000_000,
        vec![out("A", "100", None), out("B", "50", Some("2"))],
    );
    let pv = env.db.prodcost().prodcost_preview(a, &jan).await.unwrap();
    assert_eq!(
        (pv.wip_balance, pv.pool, pv.total_cost, pv.finished),
        (0, 18_000_000, 18_000_000, 15_000_000)
    );
    assert_eq!(pv.lines.len(), 3);
    assert_eq!(
        (pv.outputs[0].total, pv.outputs[0].unit),
        (7_500_000, 75_000)
    );
    assert_eq!(
        (pv.outputs[1].total, pv.outputs[1].unit),
        (7_500_000, 150_000)
    );

    let j = env.db.prodcost().prodcost_post(a, &jan).await.unwrap();
    assert_eq!(j.status, "posted");
    assert!(j.voucher_no.is_some());
    let nets = env.nets().await;
    assert_eq!(nets.get("155").copied().unwrap_or(0), 15_000_000);
    assert_eq!(nets.get("154").copied().unwrap_or(0), 3_000_000);
    assert_eq!(nets.get("621").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("6271").copied().unwrap_or(0), 0);
    let e = env.db.prodcost().prodcost_post(a, &jan).await.unwrap_err();
    assert_eq!(e.code, "prodcost_month_posted");

    post(&env, date!(2026 - 02 - 10), "621", "111", 7_000_000).await;
    let feb = input("2026-02", 2_000_000, vec![out("C", "80", None)]);
    let f = env.db.prodcost().prodcost_post(a, &feb).await.unwrap();
    assert_eq!(
        (f.wip_balance, f.pool, f.finished, f.outputs[0].unit),
        (3_000_000, 7_000_000, 8_000_000, 100_000)
    );
    let nets = env.nets().await;
    assert_eq!(nets.get("155").copied().unwrap_or(0), 23_000_000);
    assert_eq!(nets.get("154").copied().unwrap_or(0), 2_000_000);

    let c = |_d: time::Date| StockCancelInput {
        reason: "Sửa số liệu".into(),
        date: None,
    };
    let e = env
        .db
        .prodcost()
        .prodcost_cancel(a, j.id, &c(date!(2026 - 03 - 01)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_latest_prodcost");
    env.db
        .prodcost()
        .prodcost_cancel(a, f.id, &c(date!(2026 - 03 - 01)))
        .await
        .unwrap();
    env.db
        .prodcost()
        .prodcost_cancel(a, j.id, &c(date!(2026 - 03 - 02)))
        .await
        .unwrap();
    let nets = env.nets().await;
    assert_eq!(nets.get("155").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("154").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("621").copied().unwrap_or(0), 17_000_000);
    assert!(env.db.prodcost().prodcost_preview(a, &jan).await.is_ok());
    assert_eq!(
        env.db
            .prodcost()
            .prodcost_runs(a, 2026)
            .await
            .unwrap()
            .len(),
        2
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn rejects_bad_inputs() {
    let env = env().await;
    let a = &env.admin;
    post(&env, date!(2026 - 01 - 10), "621", "111", 1_000_000).await;
    let e = env
        .db
        .prodcost()
        .prodcost_preview(a, &input("2026-01", 2_000_000, vec![out("A", "1", None)]))
        .await
        .unwrap_err();
    assert_eq!(e.code, "prodcost_wip_over");
    assert!(
        env.db
            .prodcost()
            .prodcost_preview(a, &input("2026-01", 0, vec![]))
            .await
            .is_err()
    );
    assert!(
        env.db
            .prodcost()
            .prodcost_preview(a, &input("2026-01", 0, vec![out("A", "0", None)]))
            .await
            .is_err()
    );
    assert!(
        env.db
            .prodcost()
            .prodcost_preview(a, &input("2026/01", 0, vec![out("A", "1", None)]))
            .await
            .is_err()
    );
    let e = env
        .db
        .prodcost()
        .prodcost_post(a, &input("2026-03", 0, vec![out("A", "1", None)]))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("không có chi phí"));
}

#[tokio::test]
async fn finished_goods_are_received_into_stock_and_cancelled_with_the_run() {
    let env = env().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &vab_app::stock::NewWarehouseInput {
                code: "K1".into(),
                name: "Kho chính".into(),
            },
        )
        .await
        .unwrap();
    env.db
        .stock()
        .add_stock_item(
            a,
            &vab_app::stock::NewStockItemInput {
                code: "A".into(),
                name: "Thành phẩm A".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "155".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();

    post(&env, date!(2026 - 01 - 10), "621", "111", 9_000_000).await;
    let mut a_out = out("A", "60", None);
    a_out.warehouse = Some("K1".into());
    let jan = input("2026-01", 0, vec![a_out, out("B", "30", None)]);
    let r = env.db.prodcost().prodcost_post(a, &jan).await.unwrap();
    assert_eq!(r.outputs[0].total, 6_000_000);
    assert_eq!(r.outputs[0].warehouse.as_deref(), Some("K1"));
    assert!(r.outputs[0].receipt_move_id.is_some());
    assert!(r.outputs[1].receipt_move_id.is_none());
    let nets = env.nets().await;
    assert_eq!(nets.get("155").copied().unwrap_or(0), 9_000_000);
    assert_eq!(nets.get("154").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("621").copied().unwrap_or(0), 0);

    post(&env, date!(2026 - 02 - 10), "621", "111", 1_000_000).await;
    let mut z = out("Z", "1", None);
    z.warehouse = Some("K1".into());
    assert!(
        env.db
            .prodcost()
            .prodcost_post(a, &input("2026-02", 0, vec![z]))
            .await
            .is_err()
    );
    assert_eq!(env.nets().await.get("621").copied().unwrap_or(0), 1_000_000);

    env.db
        .prodcost()
        .prodcost_cancel(
            a,
            r.id,
            &StockCancelInput {
                reason: "Sửa số liệu".into(),
                date: None,
            },
        )
        .await
        .unwrap();
    let nets = env.nets().await;
    assert_eq!(nets.get("155").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("621").copied().unwrap_or(0), 10_000_000);
    env.verify_clean().await;
}
