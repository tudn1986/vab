use time::macros::date;
use vab_app::assembly::*;
use vab_app::stock::*;
use vab_domain::VoucherId;
use vab_testkit::*;

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    let a = &env.admin;
    for code in ["K1", "K2"] {
        env.db
            .stock()
            .add_warehouse(
                a,
                &NewWarehouseInput {
                    code: code.into(),
                    name: format!("Kho {code}"),
                },
            )
            .await
            .unwrap();
    }
    for (code, inv) in [
        ("LK1", "152"),
        ("LK2", "152"),
        ("TP", "155"),
        ("TP2", "155"),
        ("CA", "152"),
        ("CB", "156"),
    ] {
        env.db
            .stock()
            .add_stock_item(
                a,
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
            .unwrap();
    }
    env
}

async fn receipt(env: &TestEnv, item: &str, qty: &str, amount: i64) {
    env.db
        .stock()
        .stock_receipt(
            &env.admin,
            &StockReceiptInput {
                item: item.into(),
                warehouse: "K1".into(),
                date: date!(2026 - 05 - 01),
                qty: qty.into(),
                amount,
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

fn l(item: &str, qty: &str, weight: Option<&str>) -> AssemblyLineInput {
    AssemblyLineInput {
        item: item.into(),
        warehouse: "K1".into(),
        qty: qty.into(),
        weight: weight.map(Into::into),
    }
}

fn input(
    kind: &str,
    inputs: Vec<AssemblyLineInput>,
    outputs: Vec<AssemblyLineInput>,
) -> AssemblyInput {
    AssemblyInput {
        kind: kind.into(),
        date: date!(2026 - 05 - 10),
        inputs,
        outputs,
        transit_account: None,
        extra_cost: 0,
        extra_account: None,
        extra_object: None,
        memo: String::new(),
    }
}

fn cancel(reason: &str, _d: time::Date) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

async fn cost_to(env: &TestEnv, d: time::Date) -> VoucherId {
    let run = env
        .db
        .stock()
        .stock_costing_post(&env.admin, d)
        .await
        .unwrap();
    VoucherId::from_uuid(run.voucher_id.expect("voucher").parse().expect("uuid"))
}

async fn moves(env: &TestEnv) -> i64 {
    let mut c = env.db.write_conn().await.unwrap();
    sqlx::query_scalar("SELECT COUNT(*) FROM stock_move")
        .fetch_one(&mut *c)
        .await
        .unwrap()
}

#[tokio::test]
async fn assembling_costs_the_components_through_154_and_receives_the_product() {
    let env = setup().await;
    let a = &env.admin;
    receipt(&env, "LK1", "10", 1_000_000).await;
    receipt(&env, "LK2", "20", 2_000_000).await;
    let mut inp = input(
        "assemble",
        vec![l("LK1", "2", None), l("LK2", "5", None)],
        vec![l("TP", "1", None)],
    );
    inp.extra_cost = 50_000;
    inp.extra_account = Some("111".into());
    let v = env.db.assembly().add_assembly(a, &inp).await.unwrap();
    assert_eq!(v.doc_no, "LR2026-0001");
    assert_eq!(
        (v.status.as_str(), v.transit_account.as_str()),
        ("open", "154")
    );
    assert!(!v.costed && v.input_cost.is_none());
    assert!(
        v.inputs
            .iter()
            .all(|i| i.move_id.is_some() && i.amount.is_none())
    );
    assert!(v.outputs[0].move_id.is_none() && v.outputs[0].amount.is_none());

    let err = env
        .db
        .assembly()
        .complete_assembly(a, v.id, &AssemblyCompleteInput { date: None })
        .await
        .unwrap_err();
    assert_eq!(err.code, "assembly_not_costed");

    let costing = cost_to(&env, date!(2026 - 05 - 31)).await;
    let n = env.nets().await;
    assert_eq!(n.get("154").copied().unwrap_or(0), 700_000);
    assert_eq!(n.get("632").copied().unwrap_or(0), 0);
    let v = env.db.assembly().get_assembly(a, v.id).await.unwrap();
    assert!(v.costed);
    assert_eq!(v.input_cost, Some(700_000));
    assert_eq!(v.outputs[0].amount, Some(750_000));
    assert!(v.total_cost.is_none());

    let done = env
        .db
        .assembly()
        .complete_assembly(a, v.id, &AssemblyCompleteInput { date: None })
        .await
        .unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(done.total_cost, Some(750_000));
    assert!(done.voucher_no.is_some());
    assert!(done.outputs[0].move_id.is_some());
    let n = env.nets().await;
    assert_eq!(n.get("154").copied().unwrap_or(0), 0);
    assert_eq!(n.get("155").copied().unwrap_or(0), 750_000);
    assert_eq!(n.get("152").copied().unwrap_or(0), 3_000_000 - 700_000);
    let card = env
        .db
        .stock()
        .stock_card(a, "TP", Some("K1"))
        .await
        .unwrap();
    assert_eq!(card.len(), 1);
    assert_eq!(
        (card[0].running_qty.as_str(), card[0].movement.amount),
        ("1", Some(750_000))
    );
    for r in env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 05 - 31))
        .await
        .unwrap()
    {
        assert_eq!(r.difference, 0, "{r:?}");
    }
    env.verify_clean().await;

    let out_move = done.outputs[0].move_id.unwrap();
    let e = env
        .db
        .stock()
        .stock_cancel_receipt(a, out_move, &cancel("x", date!(2026 - 06 - 01)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "owned_by_assembly");
    let e = env
        .db
        .stock()
        .stock_cancel_issue(a, done.inputs[0].move_id.unwrap())
        .await
        .unwrap_err();
    assert_eq!(e.code, "owned_by_assembly");
    let e = env
        .db
        .stock()
        .stock_cancel_costing(a, costing, &cancel("x", date!(2026 - 06 - 01)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "assembly_completed");
    let e = env
        .db
        .assembly()
        .cancel_assembly(a, done.id, &cancel("x", date!(2026 - 06 - 01)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "assembly_not_open");

    let e = env
        .db
        .assembly()
        .reopen_assembly(a, done.id, &cancel("  ", date!(2026 - 06 - 01)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "reason_required");
    let re = env
        .db
        .assembly()
        .reopen_assembly(a, done.id, &cancel("nhập nhầm ngày", date!(2026 - 06 - 01)))
        .await
        .unwrap();
    assert_eq!(re.status, "open");
    assert!(re.costed && re.outputs[0].move_id.is_none());
    let n = env.nets().await;
    assert_eq!(n.get("155").copied().unwrap_or(0), 0);
    assert_eq!(n.get("154").copied().unwrap_or(0), 700_000);
    assert!(
        env.db
            .stock()
            .stock_card(a, "TP", Some("K1"))
            .await
            .unwrap()
            .is_empty()
    );

    let again = env
        .db
        .assembly()
        .complete_assembly(
            a,
            re.id,
            &AssemblyCompleteInput {
                date: Some(date!(2026 - 05 - 31)),
            },
        )
        .await
        .unwrap();
    assert_eq!(again.completed_date.as_deref(), Some("2026-05-31"));
    env.db
        .assembly()
        .reopen_assembly(a, again.id, &cancel("làm lại", date!(2026 - 06 - 02)))
        .await
        .unwrap();
    let e = env
        .db
        .assembly()
        .cancel_assembly(a, again.id, &cancel("hủy", date!(2026 - 06 - 02)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "assembly_costed");
    env.db
        .stock()
        .stock_cancel_costing(a, costing, &cancel("tính lại", date!(2026 - 06 - 02)))
        .await
        .unwrap();
    let c = env
        .db
        .assembly()
        .cancel_assembly(a, again.id, &cancel("không lắp nữa", date!(2026 - 06 - 02)))
        .await
        .unwrap();
    assert_eq!(c.status, "cancelled");
    assert_eq!(c.cancel_reason, "không lắp nữa");
    assert_eq!(moves(&env).await, 2);
    let n = env.nets().await;
    assert_eq!(n.get("154").copied().unwrap_or(0), 0);
    assert_eq!(n.get("111").copied().unwrap_or(0), -3_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn disassembling_splits_the_cost_by_weight() {
    let env = setup().await;
    let a = &env.admin;
    receipt(&env, "TP", "4", 4_000_000).await;
    let v = env
        .db
        .assembly()
        .add_assembly(
            a,
            &input(
                "disassemble",
                vec![l("TP", "2", None)],
                vec![l("CA", "3", Some("1")), l("CB", "1", Some("3"))],
            ),
        )
        .await
        .unwrap();
    assert_eq!(v.doc_no, "TD2026-0001");
    cost_to(&env, date!(2026 - 05 - 31)).await;
    let v = env.db.assembly().get_assembly(a, v.id).await.unwrap();
    assert_eq!(v.input_cost, Some(2_000_000));
    let done = env
        .db
        .assembly()
        .complete_assembly(a, v.id, &AssemblyCompleteInput { date: None })
        .await
        .unwrap();
    assert_eq!(
        (done.outputs[0].amount, done.outputs[1].amount),
        (Some(500_000), Some(1_500_000))
    );
    let n = env.nets().await;
    assert_eq!(n.get("155").copied().unwrap_or(0), 2_000_000);
    assert_eq!(n.get("152").copied().unwrap_or(0), 500_000);
    assert_eq!(n.get("156").copied().unwrap_or(0), 1_500_000);
    assert_eq!(n.get("154").copied().unwrap_or(0), 0);
    let ca = env
        .db
        .stock()
        .stock_card(a, "CA", Some("K1"))
        .await
        .unwrap();
    assert_eq!(
        (ca[0].running_qty.as_str(), ca[0].movement.amount),
        ("3", Some(500_000))
    );
    for r in env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 05 - 31))
        .await
        .unwrap()
    {
        assert_eq!(r.difference, 0, "{r:?}");
    }
    env.verify_clean().await;
}

#[tokio::test]
#[allow(clippy::vec_init_then_push)]
async fn bad_documents_are_refused_before_anything_is_written() {
    let env = setup().await;
    env.account_rules("block").await;
    let a = &env.admin;
    receipt(&env, "LK1", "5", 500_000).await;
    let before = moves(&env).await;
    let mut cases: Vec<(&str, AssemblyInput)> = Vec::new();
    cases.push((
        "kind",
        input("merge", vec![l("LK1", "1", None)], vec![l("TP", "1", None)]),
    ));
    cases.push((
        "two outputs to assemble",
        input(
            "assemble",
            vec![l("LK1", "1", None)],
            vec![l("TP", "1", None), l("TP2", "1", None)],
        ),
    ));
    cases.push((
        "no inputs",
        input("assemble", vec![], vec![l("TP", "1", None)]),
    ));
    cases.push((
        "two inputs to disassemble",
        input(
            "disassemble",
            vec![l("LK1", "1", None), l("LK2", "1", None)],
            vec![l("CA", "1", Some("1"))],
        ),
    ));
    cases.push((
        "weight missing",
        input(
            "disassemble",
            vec![l("LK1", "1", None)],
            vec![l("CA", "1", None), l("CB", "1", None)],
        ),
    ));
    cases.push((
        "weight zero",
        input(
            "disassemble",
            vec![l("LK1", "1", None)],
            vec![l("CA", "1", Some("0")), l("CB", "1", Some("1"))],
        ),
    ));
    cases.push((
        "same item both sides",
        input(
            "assemble",
            vec![l("LK1", "1", None)],
            vec![l("LK1", "1", None)],
        ),
    ));
    cases.push((
        "bad qty",
        input(
            "assemble",
            vec![l("LK1", "0", None)],
            vec![l("TP", "1", None)],
        ),
    ));
    let mut transit = input(
        "assemble",
        vec![l("LK1", "1", None)],
        vec![l("TP", "1", None)],
    );
    transit.transit_account = Some("152".into());
    cases.push(("transit equals the item account", transit));
    let mut extra = input(
        "assemble",
        vec![l("LK1", "1", None)],
        vec![l("TP", "1", None)],
    );
    extra.extra_cost = 10_000;
    cases.push(("extra without account", extra));
    for (name, c) in cases {
        let e = env.db.assembly().add_assembly(a, &c).await;
        assert!(e.is_err(), "{name} should be refused");
    }
    let e = env
        .db
        .assembly()
        .add_assembly(
            a,
            &input(
                "assemble",
                vec![l("LK1", "6", None)],
                vec![l("TP", "1", None)],
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "insufficient_stock");
    let e = env
        .db
        .assembly()
        .add_assembly(
            a,
            &input(
                "assemble",
                vec![l("LK1", "3", None), l("LK1", "3", None)],
                vec![l("TP", "1", None)],
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "insufficient_stock");
    assert_eq!(moves(&env).await, before);
    assert!(
        env.db
            .assembly()
            .list_assemblies(a, None, None, None, None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn listing_filters_and_rights() {
    let env = setup().await;
    let a = &env.admin;
    receipt(&env, "LK1", "10", 1_000_000).await;
    let v1 = env
        .db
        .assembly()
        .add_assembly(
            a,
            &input(
                "assemble",
                vec![l("LK1", "1", None)],
                vec![l("TP", "1", None)],
            ),
        )
        .await
        .unwrap();
    let v2 = env
        .db
        .assembly()
        .add_assembly(
            a,
            &input(
                "assemble",
                vec![l("LK1", "2", None)],
                vec![l("TP", "1", None)],
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (v1.doc_no.as_str(), v2.doc_no.as_str()),
        ("LR2026-0001", "LR2026-0002")
    );
    env.db
        .assembly()
        .cancel_assembly(a, v2.id, &cancel("trùng", date!(2026 - 05 - 11)))
        .await
        .unwrap();
    let open = env
        .db
        .assembly()
        .list_assemblies(a, Some("assemble"), Some("open"), None, None)
        .await
        .unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].id, v1.id);
    let none = env
        .db
        .assembly()
        .list_assemblies(a, Some("disassemble"), None, None, None)
        .await
        .unwrap();
    assert!(none.is_empty());
    let viewer = env.user("xem-lr", &["XEM"], false).await;
    assert!(
        env.db
            .assembly()
            .list_assemblies(&viewer, None, None, None, None)
            .await
            .is_err()
            || env.db.assembly().get_assembly(&viewer, v1.id).await.is_ok()
    );
    let e = env
        .db
        .assembly()
        .add_assembly(
            &viewer,
            &input(
                "assemble",
                vec![l("LK1", "1", None)],
                vec![l("TP", "1", None)],
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
    let e = env
        .db
        .assembly()
        .complete_assembly(&viewer, v1.id, &AssemblyCompleteInput { date: None })
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
}
