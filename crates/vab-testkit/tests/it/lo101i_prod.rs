use time::macros::date;
use vab_app::input::{OpeningLineInput, VoucherLineInput};
use vab_app::jobcost::JobCostInput;
use vab_app::prodcost::ProdOutputInput;
use vab_app::production::*;
use vab_app::stock::*;
use vab_domain::{DimId, Dims};
use vab_testkit::*;

async fn item(env: &TestEnv, code: &str, inv: &str) {
    env.db
        .stock()
        .add_stock_item(
            &env.admin,
            &NewStockItemInput {
                code: code.into(),
                name: format!("Hàng {code}"),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: inv.into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .expect("item");
}

fn pl(item: &str, qty: &str, coef: &str, wh: &str) -> ProductionLine {
    ProductionLine {
        item: item.into(),
        item_name: String::new(),
        qty: qty.into(),
        coef: coef.into(),
        warehouse: wh.into(),
    }
}

fn order(code: &str, lines: Vec<ProductionLine>) -> ProductionOrderInput {
    ProductionOrderInput {
        code: code.into(),
        name: "Sản xuất lô bàn ghế".into(),
        date: date!(2026 - 03 - 01),
        due_date: "2026-03-31".into(),
        note: String::new(),
        lines,
    }
}

fn wip(code: &str, material: i64, labor: i64) -> OpeningWipLine {
    OpeningWipLine {
        kind: "cost_object".into(),
        code: code.into(),
        name: String::new(),
        account: String::new(),
        material,
        labor,
        machine: 0,
        overhead: 0,
    }
}

fn job(outputs: Vec<ProdOutputInput>) -> JobCostInput {
    JobCostInput {
        kind: "cost_object".into(),
        code: "LSX01".into(),
        date: date!(2026 - 03 - 31),
        wip_close: 0,
        acct_wip: None,
        acct_finished: Some("155".into()),
        qty: None,
        memo: String::new(),
        outputs,
    }
}

fn out(code: &str, qty: &str, coef: Option<&str>, wh: Option<&str>) -> ProdOutputInput {
    ProdOutputInput {
        code: code.into(),
        qty: qty.into(),
        coef: coef.map(Into::into),
        warehouse: wh.map(Into::into),
    }
}

#[tokio::test]
async fn a_production_order_collects_its_costs_and_receives_its_products_at_cost() {
    let env = env().await;
    let a = &env.admin;
    let st = env.db.stock();
    let p = env.db.production();
    st.add_warehouse(
        a,
        &NewWarehouseInput {
            code: "K1".into(),
            name: "Kho chính".into(),
        },
    )
    .await
    .unwrap();
    item(&env, "NVL1", "152").await;
    item(&env, "TP1", "155").await;
    item(&env, "TP2", "155").await;

    assert!(
        p.create_production_order(a, &order("LSX01", vec![]))
            .await
            .is_err()
    );
    assert!(
        p.create_production_order(a, &order("LSX01", vec![pl("XX", "1", "", "")]))
            .await
            .is_err()
    );
    let o = p
        .create_production_order(
            a,
            &order(
                "LSX01",
                vec![pl("tp1", "10", "", "k1"), pl("TP2", "5", "2", "")],
            ),
        )
        .await
        .expect("order");
    assert_eq!(
        (
            o.status.as_str(),
            o.lines[0].item.as_str(),
            o.lines[0].warehouse.as_str()
        ),
        ("open", "TP1", "K1")
    );
    let e = p
        .create_production_order(a, &order("lsx01", vec![pl("TP1", "1", "", "")]))
        .await
        .unwrap_err();
    assert_eq!(e.code, "dimension_exists");
    let lsx: DimId = o.dim_id.parse().unwrap();

    env.db
        .closing_ops()
        .set_opening(
            a,
            &[
                OpeningLineInput {
                    account: env.account("154").await,
                    side: "debit".into(),
                    amount: 200_000,
                    object_id: None,
                    currency: None,
                    original: None,
                    rate: None,
                },
                OpeningLineInput {
                    account: env.account("4118").await,
                    side: "credit".into(),
                    amount: 200_000,
                    object_id: None,
                    currency: None,
                    original: None,
                    rate: None,
                },
            ],
        )
        .await
        .expect("opening");
    st.stock_receipt(
        a,
        &StockReceiptInput {
            item: "NVL1".into(),
            warehouse: "K1".into(),
            date: date!(2026 - 03 - 02),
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
    assert!(
        p.set_opening_wip(
            a,
            &OpeningWipInput {
                lines: vec![wip("LSX01", -1, 0)]
            }
        )
        .await
        .is_err()
    );
    assert!(
        p.set_opening_wip(
            a,
            &OpeningWipInput {
                lines: vec![wip("KHONGCO", 1, 0)]
            }
        )
        .await
        .is_err()
    );
    let w = p
        .set_opening_wip(
            a,
            &OpeningWipInput {
                lines: vec![wip("LSX01", 150_000, 50_000), wip("LSX01", 0, 0)],
            },
        )
        .await
        .expect("wip");
    assert_eq!(w.lines.len(), 1);
    assert_eq!(
        w.checks,
        vec![OpeningWipCheck {
            account: "154".into(),
            detail: 200_000,
            opening: 200_000
        }]
    );

    let dims = Dims {
        cost_object: Some(lsx),
        ..Dims::default()
    };
    st.stock_issue_slip(
        a,
        &StockIssueSlipInput {
            warehouse: "K1".into(),
            date: date!(2026 - 03 - 05),
            memo: "Xuất NVL cho LSX01".into(),
            debit_account: Some("621".into()),
            lines: vec![StockSlipLineInput {
                item: "NVL1".into(),
                qty: "4".into(),
                amount: None,
                memo: String::new(),
                lots: vec![],
                inventory_account: None,
                debit_account: None,
            }],
            dims,
        },
        None,
    )
    .await
    .expect("issue");
    st.stock_costing_post(a, date!(2026 - 03 - 31))
        .await
        .expect("costing");
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 03 - 20),
                vec![VoucherLineInput {
                    dims,
                    ..line("622", "3388", 100_000)
                }],
            ),
            None,
        )
        .await
        .unwrap();
    let o = p.production_order(a, o.id).await.unwrap();
    assert_eq!((o.opening_wip, o.cost, o.finished), (200_000, 500_000, 0));

    let jc = env.db.jobcost();
    let inp = job(vec![
        out("TP1", "10", None, Some("K1")),
        out("TP2", "5", Some("2"), None),
    ]);
    let pv = jc.jobcost_preview(a, &inp).await.unwrap();
    assert_eq!(
        (pv.wip_balance, pv.pool, pv.finished),
        (200_000, 500_000, 700_000)
    );
    assert_eq!(
        pv.outputs
            .iter()
            .map(|o| (o.total, o.unit))
            .collect::<Vec<_>>(),
        [(350_000, 35_000), (350_000, 70_000)]
    );
    let run = jc.jobcost_post(a, &inp).await.expect("post");
    assert!(run.outputs[0].receipt_move_id.is_some());
    assert!(run.outputs[1].receipt_move_id.is_none());
    let card = st.stock_card(a, "TP1", Some("K1")).await.unwrap();
    assert_eq!(
        (
            card.len(),
            card[0].movement.amount,
            card[0].running_qty.as_str()
        ),
        (1, Some(350_000), "10")
    );
    let n = env.nets().await;
    assert_eq!(n.get("155").copied().unwrap_or(0), 700_000);
    assert_eq!(n.get("154").copied().unwrap_or(0), 0);
    assert_eq!(n.get("621").copied().unwrap_or(0), 0);
    let o = p.production_order(a, o.id).await.unwrap();
    assert_eq!((o.cost, o.finished, o.runs), (500_000, 700_000, 1));

    let e = p
        .set_opening_wip(a, &OpeningWipInput { lines: vec![] })
        .await
        .unwrap_err();
    assert_eq!(e.code, "opening_wip_used");
    let e = p
        .set_production_status(
            a,
            o.id,
            &ProductionStatusInput {
                status: "cancelled".into(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "production_order_has_cost");
    let done = p
        .set_production_status(
            a,
            o.id,
            &ProductionStatusInput {
                status: "done".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(done.status, "done");
    assert!(
        p.update_production_order(a, o.id, &order("", vec![pl("TP1", "1", "", "")]))
            .await
            .is_err()
    );
    assert_eq!(
        p.list_production_orders(a, Some("done"))
            .await
            .unwrap()
            .len(),
        1
    );

    jc.jobcost_cancel(
        a,
        run.id,
        &StockCancelInput {
            reason: "Tính lại".into(),
            date: None,
        },
    )
    .await
    .expect("cancel");
    let n = env.nets().await;
    assert_eq!(n.get("155").copied().unwrap_or(0), 0);
    assert_eq!(n.get("621").copied().unwrap_or(0), 400_000);
    assert_eq!(n.get("154").copied().unwrap_or(0), 200_000);
    assert!(
        jc.jobcost_runs(a, None, None).await.unwrap()[0]
            .outputs
            .len()
            == 2
    );
    p.set_opening_wip(
        a,
        &OpeningWipInput {
            lines: vec![wip("LSX01", 200_000, 0)],
        },
    )
    .await
    .expect("wip again");
    env.verify_clean().await;
}

#[tokio::test]
async fn a_new_order_without_cost_can_be_cancelled_and_reopened() {
    let env = env().await;
    let a = &env.admin;
    item(&env, "TP1", "155").await;
    let p = env.db.production();
    let o = p
        .create_production_order(a, &order("LSX09", vec![pl("TP1", "1", "", "")]))
        .await
        .unwrap();
    assert!(
        p.set_production_status(
            a,
            o.id,
            &ProductionStatusInput {
                status: "xx".into()
            }
        )
        .await
        .is_err()
    );
    let c = p
        .set_production_status(
            a,
            o.id,
            &ProductionStatusInput {
                status: "cancelled".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(c.status, "cancelled");
    let r = p
        .set_production_status(
            a,
            o.id,
            &ProductionStatusInput {
                status: "open".into(),
            },
        )
        .await
        .unwrap();
    let u = p
        .update_production_order(
            a,
            r.id,
            &ProductionOrderInput {
                name: "Đổi tên".into(),
                ..order("", vec![pl("TP1", "3", "", "")])
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (u.code.as_str(), u.name.as_str(), u.lines[0].qty.as_str()),
        ("LSX09", "Đổi tên", "3")
    );
    env.verify_clean().await;
}
