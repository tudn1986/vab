use time::macros::date;
use vab_app::dim_extra::{BudgetLine, DimBudgetInput, DimCategory, DimDetailInput};
use vab_app::dimensions::{DimensionValue, NewDimensionInput};
use vab_app::jobcost::JobCostInput;
use vab_domain::{DimKind, Dims};
use vab_reports::dimension::{UNASSIGNED, by_dimension};
use vab_testkit::*;

async fn add(env: &TestEnv, kind: DimKind, code: &str) -> DimensionValue {
    env.db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind,
                code: code.into(),
                name: format!("Tên {code}"),
                note: String::new(),
            },
        )
        .await
        .unwrap()
}

fn det(parent: &str, category: &str, start: &str, end: &str) -> DimDetailInput {
    DimDetailInput {
        parent: parent.into(),
        category: category.into(),
        start_date: start.into(),
        end_date: end.into(),
    }
}

fn bl(item: &str, amount: i64) -> BudgetLine {
    BudgetLine {
        item: item.into(),
        item_name: String::new(),
        amount,
        note: String::new(),
    }
}

#[tokio::test]
async fn categories_parents_budgets_and_the_two_new_dimension_kinds() {
    let env = env().await;
    let a = &env.admin;
    let x = env.db.dim_extra();
    let ct = add(&env, DimKind::Project, "CT01").await;
    let vl = add(&env, DimKind::ExpenseItem, "VL").await;
    let nc = add(&env, DimKind::ExpenseItem, "NC").await;
    let lsx = add(&env, DimKind::CostObject, "LSX01").await;
    let tk1 = add(&env, DimKind::Statistic, "TK1").await;
    let tk11 = add(&env, DimKind::Statistic, "TK11").await;

    let cats = x
        .list_dim_categories(a, Some(DimKind::CostObject))
        .await
        .unwrap();
    assert_eq!(cats.len(), 7);
    assert!(cats.iter().any(|c| c.code == "LSX"));
    let nha = DimCategory {
        kind: "project".into(),
        code: "NHA".into(),
        name: "Nhà ở".into(),
        used: 0,
    };
    x.save_dim_category(a, &nha).await.unwrap();
    assert_eq!(
        x.list_dim_categories(a, Some(DimKind::Project))
            .await
            .unwrap()
            .len(),
        4
    );

    let d = x
        .set_dim_detail(a, tk11.id, &det("tk1", "", "", ""))
        .await
        .unwrap();
    assert_eq!(
        (d.parent.as_str(), d.parent_name.as_str()),
        ("TK1", "Tên TK1")
    );
    let e = x
        .set_dim_detail(a, tk1.id, &det("TK11", "", "", ""))
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    assert!(
        x.set_dim_detail(a, tk1.id, &det("TK1", "", "", ""))
            .await
            .is_err()
    );
    assert!(
        x.set_dim_detail(a, ct.id, &det("", "XX", "", ""))
            .await
            .is_err()
    );
    assert!(
        x.set_dim_detail(a, ct.id, &det("", "CT", "2026-05-01", "2026-04-01"))
            .await
            .is_err()
    );
    assert!(
        x.set_dim_detail(a, ct.id, &det("LSX01", "", "", ""))
            .await
            .is_err()
    );
    let d = x
        .set_dim_detail(a, ct.id, &det("", "CT", "2026-03-01", "2026-12-31"))
        .await
        .unwrap();
    assert_eq!(
        (d.category_name.as_str(), d.start_date.as_str()),
        ("Công trình", "2026-03-01")
    );
    x.set_dim_detail(a, lsx.id, &det("", "LSX", "", ""))
        .await
        .unwrap();
    assert_eq!(
        x.delete_dim_category(a, DimKind::Project, "CT")
            .await
            .unwrap_err()
            .code,
        "dim_category_used"
    );
    x.delete_dim_category(a, DimKind::Project, "NHA")
        .await
        .unwrap();
    let all = x
        .list_dim_details(a, Some(DimKind::Statistic))
        .await
        .unwrap();
    assert_eq!(all.len(), 2);

    assert!(
        x.set_dim_budget(
            a,
            ct.id,
            &DimBudgetInput {
                lines: vec![bl("ZZ", 1)]
            }
        )
        .await
        .is_err()
    );
    assert!(
        x.set_dim_budget(
            a,
            ct.id,
            &DimBudgetInput {
                lines: vec![bl("VL", 1), bl("vl", 2)]
            }
        )
        .await
        .is_err()
    );
    assert!(
        x.set_dim_budget(
            a,
            ct.id,
            &DimBudgetInput {
                lines: vec![bl("VL", -1)]
            }
        )
        .await
        .is_err()
    );
    assert!(
        x.set_dim_budget(
            a,
            vl.id,
            &DimBudgetInput {
                lines: vec![bl("", 1)]
            }
        )
        .await
        .is_err()
    );
    let b = x
        .set_dim_budget(
            a,
            ct.id,
            &DimBudgetInput {
                lines: vec![
                    bl("vl", 1_000_000),
                    bl("NC", 500_000),
                    bl("", 200_000),
                    bl("", 0),
                ],
            },
        )
        .await;
    let b = b.unwrap();
    assert_eq!(b.total, 1_700_000);
    assert_eq!(
        b.lines.iter().map(|l| l.item.as_str()).collect::<Vec<_>>(),
        ["NC", "VL", ""]
    );

    let prj = |item: Option<vab_domain::DimId>| Dims {
        project: Some(ct.id),
        expense_item: item,
        ..Dims::default()
    };
    let post = |dr: &'static str, cr: &'static str, amt: i64, dims: Dims| {
        let env = &env;
        async move {
            let l = vab_app::input::VoucherLineInput {
                dims,
                ..line(dr, cr, amt)
            };
            env.db
                .save_and_post(
                    &env.admin,
                    &voucher("PKT", date!(2026 - 03 - 10), vec![l]),
                    None,
                )
                .await
                .unwrap();
        }
    };
    post("621", "152", 600_000, prj(Some(vl.id))).await;
    post("622", "3388", 300_000, prj(Some(nc.id))).await;
    post("6278", "111", 100_000, prj(None)).await;
    post("154", "621", 600_000, prj(Some(vl.id))).await;
    post("632", "154", 600_000, prj(Some(vl.id))).await;
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 02 - 10),
                vec![vab_app::input::VoucherLineInput {
                    dims: prj(Some(vl.id)),
                    ..line("621", "111", 70_000)
                }],
            ),
            None,
        )
        .await
        .unwrap();
    post(
        "621",
        "152",
        50_000,
        Dims {
            cost_object: Some(lsx.id),
            statistic: Some(tk11.id),
            ..Dims::default()
        },
    )
    .await;

    let r = x
        .dim_budget_report(a, ct.id, None, date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(
        (r.from.as_str(), r.budget, r.actual),
        ("2026-03-01", 1_700_000, 1_000_000)
    );
    let row = |c: &str| r.rows.iter().find(|x| x.item == c).cloned().unwrap();
    assert_eq!(
        (row("VL").actual, row("VL").remaining, row("VL").permille),
        (600_000, 400_000, Some(600))
    );
    assert_eq!(
        (row("NC").actual, row("").actual, row("").budget),
        (300_000, 100_000, 200_000)
    );
    let r2 = x
        .dim_budget_report(a, ct.id, Some(date!(2026 - 01 - 01)), date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(r2.actual, 1_070_000);

    let snap = env.db.ledger_snapshot().await.unwrap();
    let rep = by_dimension(
        &snap,
        DimKind::Statistic,
        "621",
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
    )
    .await
    .unwrap();
    let g = rep.groups.iter().find(|g| g.name == "Tên TK11").unwrap();
    assert_eq!(g.debit, 50_000);
    assert!(rep.groups.iter().any(|g| g.name == UNASSIGNED));
    let rep = by_dimension(
        &snap,
        DimKind::CostObject,
        "621",
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
    )
    .await
    .unwrap();
    assert_eq!(
        rep.groups
            .iter()
            .find(|g| g.name == "Tên LSX01")
            .unwrap()
            .debit,
        50_000
    );
    drop(snap);

    let inp = JobCostInput {
        kind: "cost_object".into(),
        code: "LSX01".into(),
        date: date!(2026 - 03 - 31),
        wip_close: 0,
        acct_wip: None,
        acct_finished: Some("155".into()),
        qty: Some("10".into()),
        memo: String::new(),
        outputs: Vec::new(),
    };
    let pv = env.db.jobcost().jobcost_preview(a, &inp).await.unwrap();
    assert_eq!(
        (pv.pool, pv.finished, pv.unit_cost),
        (50_000, 50_000, Some(5_000))
    );
    env.db.jobcost().jobcost_post(a, &inp).await.unwrap();
    let n = env.nets().await;
    assert_eq!(n.get("155").copied().unwrap_or(0), 50_000);
    env.verify_clean().await;
}
