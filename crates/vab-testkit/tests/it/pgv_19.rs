use crate::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::Date;
use time::macros::date;
use vab_app::dimensions::NewDimensionInput;
use vab_app::input::VoucherLineInput;
use vab_app::jobcost::JobCostInput;
use vab_app::overhead::*;
use vab_app::prodcost::*;
use vab_app::production::{OpeningWipInput, OpeningWipLine};
use vab_app::stagecost::{StageRouteInput, StageRunInput};
use vab_app::stock::{NewStockItemInput, NewWarehouseInput, StockCancelInput};
use vab_domain::{DimId, DimKind, Dims};
use vab_testkit::*;

async fn dim(env: &TestEnv, kind: DimKind, code: &str) -> DimId {
    env.db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind,
                code: code.into(),
                name: code.into(),
                note: String::new(),
            },
        )
        .await
        .expect("dimension")
        .id
}

async fn post_dims(env: &TestEnv, d: Date, debit: &str, credit: &str, amount: i64, dims: Dims) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                d,
                vec![VoucherLineInput {
                    dims,
                    ..line(debit, credit, amount)
                }],
            ),
            None,
        )
        .await
        .expect("voucher");
}

async fn post(env: &TestEnv, d: Date, debit: &str, credit: &str, amount: i64) {
    post_dims(env, d, debit, credit, amount, Dims::default()).await;
}

async fn net(env: &TestEnv, account: &str) -> i64 {
    env.nets().await.get(account).copied().unwrap_or(0)
}

fn cancel_input() -> StockCancelInput {
    StockCancelInput {
        reason: "Sửa số liệu".into(),
        date: None,
    }
}

fn overhead(from: Date, to: Date) -> OverheadInput {
    serde_json::from_value(json!({
        "from": from.to_string(), "to": to.to_string(), "kind": "project", "basis": "manual",
        "targets": [{ "code": "CT1", "weight": "1" }]
    }))
    .expect("overhead input")
}

#[tokio::test]
async fn stock_006_overhead_of_a_day_is_allocated_once() {
    let env = env().await;
    let a = &env.admin;
    dim(&env, DimKind::Project, "CT1").await;
    post(&env, date!(2026 - 01 - 10), "6271", "111", 1_000_000).await;
    post(&env, date!(2026 - 01 - 20), "6271", "111", 500_000).await;
    let first_half = overhead(date!(2026 - 01 - 01), date!(2026 - 01 - 15));
    let month = overhead(date!(2026 - 01 - 01), date!(2026 - 01 - 31));
    let first = env
        .db
        .overheads()
        .overhead_post(a, &first_half)
        .await
        .unwrap();
    assert_eq!(first.total, 1_000_000);
    let second = env.db.overheads().overhead_post(a, &month).await.unwrap();
    assert_eq!(second.total, 500_000);
    for (from, to) in [
        (date!(2026 - 01 - 01), date!(2026 - 01 - 20)),
        (date!(2026 - 01 - 10), date!(2026 - 02 - 15)),
    ] {
        let e = env
            .db
            .overheads()
            .overhead_preview(a, &overhead(from, to))
            .await
            .unwrap_err();
        assert_eq!(e.code, "overhead_overlaps", "{from} {to}");
        let e = env
            .db
            .overheads()
            .overhead_post(a, &overhead(from, to))
            .await
            .unwrap_err();
        assert_eq!(e.code, "overhead_overlaps", "{from} {to}");
    }
    assert_eq!(net(&env, "6271").await, 0);
    assert_eq!(net(&env, "154").await, 1_500_000);
    for id in [second.id, first.id] {
        env.db
            .overheads()
            .overhead_cancel(a, id, &cancel_input())
            .await
            .unwrap();
    }
    let other = env
        .db
        .overheads()
        .overhead_post(a, &overhead(date!(2026 - 01 - 01), date!(2026 - 01 - 20)))
        .await
        .unwrap();
    assert_eq!(other.total, 1_500_000);
    env.verify_clean().await;
}

fn prod_input(month: &str, qty: &str, warehouse: Option<&str>) -> ProdCostInput {
    ProdCostInput {
        month: month.into(),
        wip_close: 0,
        acct_wip: None,
        acct_finished: None,
        outputs: vec![ProdOutputInput {
            code: "A".into(),
            qty: qty.into(),
            coef: None,
            warehouse: warehouse.map(str::to_owned),
        }],
    }
}

async fn stocked_product(env: &TestEnv) {
    let st = env.db.stock();
    st.add_warehouse(
        &env.admin,
        &NewWarehouseInput {
            code: "K1".into(),
            name: "Kho".into(),
        },
    )
    .await
    .expect("warehouse");
    st.add_stock_item(
        &env.admin,
        &NewStockItemInput {
            code: "A".into(),
            name: "Thành phẩm A".into(),
            unit: "cái".into(),
            method: "moving_average".into(),
            inventory_account: "155".into(),
            cogs_account: "632".into(),
        },
    )
    .await
    .expect("item");
}

#[tokio::test]
async fn stock_007_an_earlier_month_is_not_costed_after_a_later_one() {
    let env = env().await;
    let a = &env.admin;
    post(&env, date!(2026 - 01 - 10), "154", "111", 200_000).await;
    post(&env, date!(2026 - 02 - 10), "621", "111", 100_000).await;
    let jan = prod_input("2026-01", "10", None);
    let feb = prod_input("2026-02", "10", None);
    let second = env.db.prodcost().prodcost_post(a, &feb).await.unwrap();
    assert_eq!(second.finished, 300_000);
    let pv = env.db.prodcost().prodcost_preview(a, &jan).await.unwrap();
    let pv = serde_json::to_value(&pv).unwrap();
    assert!(pv["warnings"].to_string().contains("02/2026"), "{pv}");
    let e = env.db.prodcost().prodcost_post(a, &jan).await.unwrap_err();
    assert_eq!(e.code, "not_latest_prodcost");
    assert_eq!(net(&env, "154").await, 0);
    assert_eq!(net(&env, "155").await, 300_000);
    env.db
        .prodcost()
        .prodcost_cancel(a, second.id, &cancel_input())
        .await
        .unwrap();
    assert_eq!(
        env.db
            .prodcost()
            .prodcost_post(a, &jan)
            .await
            .unwrap()
            .finished,
        200_000
    );
    assert_eq!(
        env.db
            .prodcost()
            .prodcost_post(a, &feb)
            .await
            .unwrap()
            .finished,
        100_000
    );
    assert_eq!(net(&env, "154").await, 0);
    assert_eq!(net(&env, "155").await, 300_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn stock_018_finished_quantity_has_at_most_four_decimals() {
    let env = env().await;
    let a = &env.admin;
    stocked_product(&env).await;
    post(&env, date!(2026 - 01 - 10), "621", "111", 6_000_000).await;
    let long = prod_input("2026-01", "10.123456", Some("K1"));
    assert!(env.db.prodcost().prodcost_preview(a, &long).await.is_err());
    assert!(env.db.prodcost().prodcost_post(a, &long).await.is_err());
    assert_eq!(net(&env, "621").await, 6_000_000);
    let four = prod_input("2026-01", "10.1234", Some("K1"));
    assert!(env.db.prodcost().prodcost_post(a, &four).await.is_ok());
    env.verify_clean().await;
}

#[tokio::test]
async fn stock_005_a_run_whose_receipt_is_gone_can_still_be_cancelled() {
    let env = env().await;
    let a = &env.admin;
    stocked_product(&env).await;
    post(&env, date!(2026 - 01 - 10), "621", "111", 6_000_000).await;
    let run = env
        .db
        .prodcost()
        .prodcost_post(a, &prod_input("2026-01", "60", Some("K1")))
        .await
        .unwrap();
    let lost = run.outputs[0].receipt_move_id.expect("receipt");
    {
        let mut c = env.db.write_conn().await.expect("conn");
        sqlx::query("DELETE FROM stock_move WHERE id = ?1")
            .bind(lost)
            .execute(&mut *c)
            .await
            .expect("delete move");
    }
    let r = env
        .db
        .prodcost()
        .prodcost_cancel(a, run.id, &cancel_input())
        .await
        .unwrap();
    assert_eq!(r.status, "cancelled");
    let mut c = env.db.write_conn().await.expect("conn");
    let logged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_event WHERE kind = 'costing_receipt_missing'",
    )
    .fetch_one(&mut *c)
    .await
    .expect("audit");
    assert_eq!(logged, 1);
}

fn opening_wip(code: &str, material: i64, labor: i64) -> OpeningWipInput {
    OpeningWipInput {
        lines: vec![OpeningWipLine {
            kind: "cost_object".into(),
            code: code.into(),
            material,
            labor,
            ..Default::default()
        }],
    }
}

#[tokio::test]
async fn stock_010_opening_wip_of_a_locked_period_does_not_change() {
    let env = env().await;
    let a = &env.admin;
    dim(&env, DimKind::CostObject, "CD1").await;
    let p = env.db.production();
    p.set_opening_wip(a, &opening_wip("CD1", 100_000, 0))
        .await
        .unwrap();
    let january = env
        .db
        .catalog_ops()
        .list_periods(a)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.number == 1 && x.start.year() == 2026)
        .expect("period");
    env.db
        .catalog_ops()
        .lock_period(a, january.id)
        .await
        .expect("lock");
    for input in [
        OpeningWipInput { lines: vec![] },
        opening_wip("CD1", 150_000, 0),
        opening_wip("CD1", 100_000, 0),
    ] {
        let e = p.set_opening_wip(a, &input).await.unwrap_err();
        assert_eq!(e.code, "period_closed");
    }
    assert_eq!(p.opening_wip(a).await.unwrap().lines[0].material, 100_000);
}

#[tokio::test]
async fn stock_012_opening_wip_used_by_stage_costing_does_not_change() {
    let env = env().await;
    let a = &env.admin;
    dim(&env, DimKind::CostObject, "CD1").await;
    dim(&env, DimKind::CostObject, "CD2").await;
    let p = env.db.production();
    p.set_opening_wip(a, &opening_wip("CD1", 100_000, 0))
        .await
        .unwrap();
    let sc = env.db.stagecosts();
    let route: StageRouteInput = serde_json::from_value(json!({
        "code": "QT1", "name": "Hai bước",
        "steps": [{ "name": "B1", "cost_object": "CD1" }, { "name": "B2", "cost_object": "CD2" }]
    }))
    .expect("route");
    let route = sc.create_stage_route(a, &route).await.unwrap();
    let run: StageRunInput = serde_json::from_value(json!({
        "route_id": route.id, "month": "2026-01",
        "steps": route.steps.iter().map(|s| json!({ "step_id": s.id, "completed": "10" })).collect::<Vec<_>>()
    }))
    .expect("run");
    let run = sc.stage_post(a, &run).await.unwrap();
    for input in [
        opening_wip("CD1", 150_000, 0),
        opening_wip("CD1", 40_000, 60_000),
        OpeningWipInput { lines: vec![] },
    ] {
        let e = p.set_opening_wip(a, &input).await.unwrap_err();
        assert_eq!(e.code, "opening_wip_used");
        assert!(e.message_vi.contains("01/2026"), "{}", e.message_vi);
    }
    p.set_opening_wip(a, &opening_wip("CD1", 100_000, 0))
        .await
        .unwrap();
    sc.stage_cancel(a, run.id, &cancel_input()).await.unwrap();
    p.set_opening_wip(a, &opening_wip("CD1", 150_000, 0))
        .await
        .unwrap();
}

#[tokio::test]
async fn stock_010_clearing_opening_wip_needs_a_reason() {
    let t = Api::setup("p19_wip").await;
    t.ok(
        "POST",
        "/api/v1/dimensions",
        Some(json!({ "kind": "cost_object", "code": "CD1", "name": "CD1" })),
    )
    .await;
    let lines = json!([{ "kind": "cost_object", "code": "CD1", "material": 100_000 }]);
    t.ok(
        "PUT",
        "/api/v1/opening/wip",
        Some(json!({ "lines": lines })),
    )
    .await;
    let (s, v) = t
        .json("PUT", "/api/v1/opening/wip", Some(json!({ "lines": [] })))
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("reason_required")),
        "{v}"
    );
    let v = t
        .ok(
            "PUT",
            "/api/v1/opening/wip",
            Some(json!({ "lines": [], "reason": "Nhập nhầm đối tượng" })),
        )
        .await;
    assert_eq!(v["lines"], json!([]));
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

#[tokio::test]
async fn stock_011_a_cost_tagged_twice_is_carried_over_once() {
    let env = env().await;
    let a = &env.admin;
    let ct = dim(&env, DimKind::Project, "CT1").await;
    let hd = dim(&env, DimKind::Contract, "HD1").await;
    let both = Dims {
        project: Some(ct),
        contract: Some(hd),
        ..Dims::default()
    };
    post_dims(&env, date!(2026 - 01 - 10), "621", "111", 1_000_000, both).await;
    let jc = env.db.jobcost();
    let jan = date!(2026 - 01 - 31);
    for (first, second) in [
        (("project", "CT1"), ("contract", "HD1")),
        (("contract", "HD1"), ("project", "CT1")),
    ] {
        let run = jc
            .jobcost_post(a, &job(first.0, first.1, jan))
            .await
            .unwrap();
        let e = jc
            .jobcost_post(a, &job(second.0, second.1, jan))
            .await
            .unwrap_err();
        assert_eq!(e.code, "jobcost_shared_cost");
        assert!(e.message_vi.contains(first.1), "{}", e.message_vi);
        assert_eq!(net(&env, "621").await, 0);
        assert_eq!(net(&env, "632").await, 1_000_000);
        jc.jobcost_cancel(a, run.id, &cancel_input()).await.unwrap();
    }
    jc.jobcost_post(a, &job("project", "CT1", jan))
        .await
        .unwrap();
    post_dims(&env, date!(2026 - 02 - 10), "622", "111", 200_000, both).await;
    let feb = jc
        .jobcost_post(a, &job("project", "CT1", date!(2026 - 02 - 28)))
        .await
        .unwrap();
    assert_eq!(feb.finished, 200_000);
    assert_eq!(net(&env, "632").await, 1_200_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn stock_011_stage_costing_and_job_costing_do_not_take_the_same_cost() {
    let env = env().await;
    let a = &env.admin;
    let ct = dim(&env, DimKind::Project, "CT1").await;
    let cd = dim(&env, DimKind::CostObject, "CD1").await;
    dim(&env, DimKind::CostObject, "CD2").await;
    let both = Dims {
        project: Some(ct),
        cost_object: Some(cd),
        ..Dims::default()
    };
    post_dims(&env, date!(2026 - 01 - 10), "621", "111", 500_000, both).await;
    let sc = env.db.stagecosts();
    let route: StageRouteInput = serde_json::from_value(json!({
        "code": "QT1", "name": "Hai bước",
        "steps": [{ "name": "B1", "cost_object": "CD1" }, { "name": "B2", "cost_object": "CD2" }]
    }))
    .expect("route");
    let route = sc.create_stage_route(a, &route).await.unwrap();
    let run: StageRunInput = serde_json::from_value(json!({
        "route_id": route.id, "month": "2026-01",
        "steps": route.steps.iter().map(|s| json!({ "step_id": s.id, "completed": "10" })).collect::<Vec<_>>()
    }))
    .expect("run");
    let jc = env.db.jobcost();
    let job_run = jc
        .jobcost_post(a, &job("project", "CT1", date!(2026 - 01 - 31)))
        .await
        .unwrap();
    let e = sc.stage_post(a, &run).await.unwrap_err();
    assert_eq!(e.code, "jobcost_shared_cost");
    jc.jobcost_cancel(a, job_run.id, &cancel_input())
        .await
        .unwrap();
    sc.stage_post(a, &run).await.unwrap();
    let e = jc
        .jobcost_post(a, &job("project", "CT1", date!(2026 - 01 - 31)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "jobcost_shared_cost");
    assert_eq!(net(&env, "621").await, 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn rep_004_a_hand_made_closing_entry_does_not_remove_cost_to_allocate() {
    let env = env().await;
    let a = &env.admin;
    dim(&env, DimKind::Department, "PB1").await;
    post(&env, date!(2026 - 03 - 10), "6427", "111", 1_000_000).await;
    post(&env, date!(2026 - 03 - 31), "911", "6427", 1_000_000).await;
    let sources = env
        .db
        .cost_alloc()
        .cost_alloc_sources(
            a,
            DimKind::Department,
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
            None,
        )
        .await
        .unwrap();
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!(sources[0].amount, 1_000_000);
}

#[tokio::test]
async fn web_010_an_allocation_sheet_changed_by_someone_else_is_not_overwritten() {
    let t = Api::setup("p19_w10").await;
    let dept = t
        .ok(
            "POST",
            "/api/v1/dimensions",
            Some(json!({ "kind": "department", "code": "PB1", "name": "PB1" })),
        )
        .await["id"]
        .clone();
    t.ok(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(json!({
            "voucher_type": "PKT", "voucher_date": "2026-03-10", "posting_date": "2026-03-10", "memo": "Thử",
            "lines": [{ "debit_code": "6427", "credit_code": "111", "amount": 1_000_000, "memo": "Thử" }]
        })),
    )
    .await;
    let body = |name: &str, version: Option<i64>| {
        let mut b = json!({
            "code": "PB03", "name": name, "kind": "department", "from": "2026-03-01", "to": "2026-03-31",
            "basis": "manual", "ratios": [{ "dim": dept, "ratio": 10_000 }], "costs": [{ "account": "6427" }]
        });
        if let Some(v) = version {
            b["expected_version"] = json!(v);
        }
        Some(b)
    };
    let v = t
        .ok("POST", "/api/v1/cost-allocations", body("Bảng", None))
        .await;
    assert_eq!(v["version"], 1);
    let path = format!("/api/v1/cost-allocations/{}", v["id"]);
    let v = t.ok("PUT", &path, body("Người thứ nhất", Some(1))).await;
    assert_eq!(v["version"], 2);
    let (s, v) = t.json("PUT", &path, body("Người thứ hai", Some(1))).await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::CONFLICT, Some("version_conflict")),
        "{v}"
    );
    let list = t.ok("GET", "/api/v1/cost-allocations", None).await;
    assert_eq!(list[0]["name"], "Người thứ nhất");
}
