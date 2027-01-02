use time::Date;
use time::macros::date;
use vab_app::dimensions::NewDimensionInput;
use vab_app::input::VoucherLineInput;
use vab_app::jobcost::JobCostInput;
use vab_app::overhead::*;
use vab_app::stagecost::*;
use vab_app::stock::{NewStockItemInput, NewWarehouseInput, StockCancelInput};
use vab_domain::{DimId, DimKind, Dims};
use vab_testkit::*;

const M: i64 = 1_000_000;

async fn dim(env: &TestEnv, kind: DimKind, code: &str) -> DimId {
    env.db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind,
                code: code.into(),
                name: format!("Đối tượng {code}"),
                note: String::new(),
            },
        )
        .await
        .unwrap()
        .id
}

async fn post(env: &TestEnv, d: Date, debit: &str, amount: i64, dims: Dims) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                d,
                vec![VoucherLineInput {
                    dims,
                    ..line(debit, "111", amount)
                }],
            ),
            None,
        )
        .await
        .unwrap();
}

fn project(id: DimId) -> Dims {
    Dims {
        project: Some(id),
        ..Dims::default()
    }
}

fn stage(id: DimId) -> Dims {
    Dims {
        cost_object: Some(id),
        ..Dims::default()
    }
}

fn why() -> StockCancelInput {
    StockCancelInput {
        reason: "tính lại".into(),
        date: None,
    }
}

fn job(kind: &str, code: &str, d: Date) -> JobCostInput {
    JobCostInput {
        kind: kind.into(),
        code: code.into(),
        date: d,
        wip_close: 0,
        acct_wip: None,
        acct_finished: None,
        qty: None,
        memo: String::new(),
        outputs: Vec::new(),
    }
}

fn overhead(basis: &str) -> OverheadInput {
    OverheadInput {
        from: date!(2026 - 03 - 01),
        to: date!(2026 - 03 - 31),
        kind: "project".into(),
        basis: basis.into(),
        accounts: Vec::new(),
        targets: Vec::new(),
        fixed_accounts: Vec::new(),
        capacity: String::new(),
        acct_wip: String::new(),
        acct_idle: String::new(),
        memo: String::new(),
    }
}

#[tokio::test]
async fn shared_overhead_is_spread_over_projects_and_reaches_their_cost() {
    let env = env().await;
    let a = &env.admin;
    let (ct1, ct2) = (
        dim(&env, DimKind::Project, "CT01").await,
        dim(&env, DimKind::Project, "CT02").await,
    );
    dim(&env, DimKind::Project, "CT03").await;
    let d = date!(2026 - 03 - 10);
    post(&env, d, "621", 10 * M, project(ct1)).await;
    post(&env, d, "621", 30 * M, project(ct2)).await;
    post(&env, d, "6271", M, project(ct1)).await;
    post(&env, d, "6271", 8 * M, Dims::default()).await;
    post(&env, d, "6274", 4 * M, Dims::default()).await;
    let o = env.db.overheads();
    let mut input = overhead("material");
    input.fixed_accounts = vec!["6274".into()];
    input.capacity = "75".into();
    let v = o.overhead_preview(a, &input).await.unwrap();
    assert_eq!((v.total, v.idle, v.allocated), (12 * M, M, 11 * M));
    let shares: Vec<(&str, i64)> = v
        .targets
        .iter()
        .map(|t| (t.code.as_str(), t.amount))
        .collect();
    assert_eq!(shares, vec![("CT01", 2_750_000), ("CT02", 8_250_000)]);
    let run = o.overhead_post(a, &input).await.unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n["154"], n["632"], n["6271"], n["6274"]),
        (11 * M, M, M, 0)
    );
    assert!(
        o.overhead_sources(a, input.from, input.to)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(o.overhead_post(a, &overhead("material")).await.is_err());

    let jc = env.db.jobcost();
    let s = jc
        .jobcost_summary(a, "project", date!(2026 - 03 - 31))
        .await
        .unwrap();
    let r = s.rows.iter().find(|r| r.code == "CT01").unwrap();
    assert_eq!(
        (r.material, r.overhead, r.direct_wip, r.total_cost),
        (10 * M, 3_750_000, 0, 13_750_000)
    );
    crate::drill::job_costs_equal_their_lines(&env, "project", date!(2026 - 03 - 31)).await;
    let p = jc
        .jobcost_preview(a, &job("project", "CT01", date!(2026 - 03 - 31)))
        .await
        .unwrap();
    assert_eq!(
        (p.wip_balance, p.pool, p.finished),
        (2_750_000, 11 * M, 13_750_000)
    );
    let j = jc
        .jobcost_post(a, &job("project", "CT01", date!(2026 - 03 - 31)))
        .await
        .unwrap();
    let n = env.nets().await;
    assert_eq!((n["154"], n["632"], n["6271"]), (8_250_000, 14_750_000, 0));
    let s = jc
        .jobcost_summary(a, "project", date!(2026 - 03 - 31))
        .await
        .unwrap();
    let r = s.rows.iter().find(|r| r.code == "CT01").unwrap();
    assert_eq!(
        (r.overhead, r.direct_wip, r.total_cost, r.wip_balance),
        (3_750_000, 0, 13_750_000, 0)
    );

    crate::drill::job_costs_equal_their_lines(&env, "project", date!(2026 - 03 - 31)).await;

    let e = o.overhead_cancel(a, run.id, &why()).await.unwrap_err();
    assert_eq!(e.code, "overhead_used");
    jc.jobcost_cancel(a, j.id, &why()).await.unwrap();
    o.overhead_cancel(a, run.id, &why()).await.unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n["154"], n["632"], n["6271"], n["6274"]),
        (0, 0, 9 * M, 4 * M)
    );

    let mut by_hand = overhead("manual");
    assert!(o.overhead_preview(a, &by_hand).await.is_err());
    by_hand.accounts = vec!["6271".into()];
    by_hand.targets = [("CT01", "1.5"), ("CT03", "0.5")]
        .map(|(code, weight)| OverheadWeight {
            code: code.into(),
            weight: weight.into(),
        })
        .to_vec();
    let v = o.overhead_post(a, &by_hand).await.unwrap();
    assert_eq!(
        v.targets.iter().map(|t| t.amount).collect::<Vec<_>>(),
        vec![6 * M, 2 * M]
    );
    env.verify_clean().await;
}

fn step(name: &str, object: &str, item: &str) -> StageStepInput {
    StageStepInput {
        name: name.into(),
        cost_object: object.into(),
        item: item.into(),
        material_at: String::new(),
    }
}

fn qty(step_id: i64, completed: &str, wip: &str, percent: &str) -> StageQtyInput {
    StageQtyInput {
        step_id,
        completed: completed.into(),
        wip_qty: wip.into(),
        wip_percent: percent.into(),
        ..StageQtyInput::default()
    }
}

#[tokio::test]
async fn a_two_stage_route_carries_semi_finished_goods_month_after_month() {
    let env = env().await;
    let a = &env.admin;
    let (cd1, cd2) = (
        dim(&env, DimKind::CostObject, "CD1").await,
        dim(&env, DimKind::CostObject, "CD2").await,
    );
    let st = env.db.stock();
    st.add_warehouse(
        a,
        &NewWarehouseInput {
            code: "K1".into(),
            name: "Kho chính".into(),
        },
    )
    .await
    .unwrap();
    for code in ["BTP", "TP"] {
        st.add_stock_item(
            a,
            &NewStockItemInput {
                code: code.into(),
                name: code.into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "155".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();
    }
    let sc = env.db.stagecosts();
    let mut route = StageRouteInput {
        code: "QT1".into(),
        name: "Cắt rồi may".into(),
        active: true,
        steps: vec![step("Cắt", "CD1", "BTP"), step("May", "CD1", "TP")],
        ..StageRouteInput::default()
    };
    assert!(
        sc.create_stage_route(a, &route).await.is_err(),
        "một đối tượng cho hai công đoạn"
    );
    route.steps[1].cost_object = "CD2".into();
    let r = sc.create_stage_route(a, &route).await.unwrap();
    let (s1, s2) = (r.steps[0].id, r.steps[1].id);

    let d = date!(2026 - 03 - 10);
    post(&env, d, "621", 1_200_000, stage(cd1)).await;
    post(&env, d, "622", 330_000, stage(cd1)).await;
    post(&env, d, "6271", 110_000, stage(cd1)).await;
    post(&env, d, "622", 280_000, stage(cd2)).await;
    let mut cut = qty(s1, "100", "20", "50");
    cut.stocked_qty = "25".into();
    cut.warehouse = "K1".into();
    let mut sew = qty(s2, "60", "15", "40");
    sew.warehouse = "K1".into();
    let march = StageRunInput {
        route_id: r.id,
        month: "2026-03".into(),
        steps: vec![cut, sew],
        ..StageRunInput::default()
    };
    let p = sc.stage_preview(a, &march).await.unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let done: Vec<(i64, i64, Option<i64>)> = p
        .steps
        .iter()
        .map(|s| (s.wip, s.finished, s.unit_cost))
        .collect();
    assert_eq!(
        done,
        vec![
            (240_000, 1_400_000, Some(14_000)),
            (235_455, 1_094_545, Some(18_242))
        ]
    );
    assert_eq!(
        (p.steps[1].received, p.steps[1].received_qty.as_str()),
        (1_050_000, "75")
    );
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    crate::drill::stage_costs_equal_their_lines(&env, &p, from, to).await;
    let run = sc.stage_post(a, &march).await.unwrap();
    crate::drill::stage_costs_equal_their_lines(&env, &run, from, to).await;
    assert_eq!(
        run.steps
            .iter()
            .map(|s| (s.wip, s.finished, s.unit_cost))
            .collect::<Vec<_>>(),
        done
    );
    let n = env.nets().await;
    assert_eq!(
        (n["155"], n["154"], n["621"], n["622"], n["6271"]),
        (1_444_545, 475_455, 0, 0, 0)
    );
    let cell = |s: &StageRunStep, o: i64, e: &str| {
        s.cells
            .iter()
            .find(|c| c.origin == o && c.element == e)
            .unwrap()
            .clone()
    };
    assert_eq!(cell(&run.steps[1], 1, "material").stocked, 600_000);
    let e = st
        .stock_cancel_receipt(a, run.steps[1].receipt_move_id.unwrap(), &why())
        .await
        .unwrap_err();
    assert_eq!(e.code, "owned_by_stagecost");
    let e = env
        .db
        .jobcost()
        .jobcost_preview(a, &job("cost_object", "CD1", date!(2026 - 03 - 31)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "jobcost_is_stage");

    post(&env, date!(2026 - 04 - 10), "154", 10_000, stage(cd2)).await;
    let mut sew = qty(s2, "35", "", "");
    sew.warehouse = "K1".into();
    let april = StageRunInput {
        month: "2026-04".into(),
        steps: vec![qty(s1, "20", "", ""), sew],
        ..march.clone()
    };
    let next = sc.stage_post(a, &april).await.unwrap();
    assert_eq!(
        (
            next.steps[1].opening,
            next.steps[1].received,
            next.steps[1].direct_wip
        ),
        (235_455, 240_000, 10_000)
    );
    assert_eq!(
        (next.steps[1].finished, next.steps[1].wip_open_qty.as_str()),
        (485_455, "15")
    );
    let n = env.nets().await;
    assert_eq!((n["154"], n["155"]), (0, 1_930_000));

    route.steps.swap(0, 1);
    assert_eq!(
        sc.update_stage_route(a, r.id, &route)
            .await
            .unwrap_err()
            .code,
        "stage_route_in_use"
    );
    assert_eq!(
        sc.stage_cancel(a, run.id, &why()).await.unwrap_err().code,
        "not_latest_stagecost"
    );
    sc.stage_cancel(a, next.id, &why()).await.unwrap();
    sc.stage_cancel(a, run.id, &why()).await.unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n["154"], n["155"], n["621"], n["622"]),
        (10_000, 0, 1_200_000, 610_000)
    );
    assert_eq!(sc.stage_runs(a, r.id).await.unwrap().len(), 2);
    let again = sc.stage_post(a, &march).await.unwrap();
    assert_eq!(again.steps[1].finished, 1_094_545);
    env.verify_clean().await;
}
