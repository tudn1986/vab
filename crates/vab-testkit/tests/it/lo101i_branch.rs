use time::macros::date;
use vab_app::branch::{BranchInput, BranchPick};
use vab_domain::workflow::WorkflowAction;
use vab_reports::books::{BookOptions, trial_balance};
use vab_store_sqlite::Db;
use vab_testkit::*;

fn br(code: &str, parent: &str) -> BranchInput {
    BranchInput {
        id: None,
        code: code.into(),
        name: format!("Chi nhánh {code}"),
        parent: parent.into(),
        independent: false,
        tax_code: String::new(),
        address: String::new(),
        note: String::new(),
        active: true,
    }
}

fn pick(code: &str) -> BranchPick {
    BranchPick {
        branch: code.into(),
    }
}

async fn pd(db: &Db, code: &str) -> (i64, i64) {
    let tb = trial_balance(
        db,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        None,
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert!(tb.balanced);
    tb.rows
        .iter()
        .find(|r| r.code == code)
        .map(|r| (r.amounts.period_debit, r.amounts.period_credit))
        .unwrap_or((0, 0))
}

#[tokio::test]
async fn vouchers_take_the_working_branch_and_reports_filter_by_branch() {
    let env = env().await;
    let a = &env.admin;
    let svc = env.db.branch();
    let list = env.db.list_branches().await.unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].is_head && list[0].code == "TSC");
    svc.save_branch(a, &br("CN1", "")).await.unwrap();
    svc.save_branch(a, &br("CN1A", "CN1")).await.unwrap();
    let cn2 = svc.save_branch(a, &br("CN2", "TSC")).await.unwrap();
    assert_eq!(cn2.parent, "TSC");
    assert!(svc.save_branch(a, &br("cn1", "")).await.is_err());
    let cn1 = env
        .db
        .list_branches()
        .await
        .unwrap()
        .into_iter()
        .find(|b| b.code == "CN1")
        .unwrap();
    let mut loop_in = br("CN1", "CN1A");
    loop_in.id = Some(cn1.id.clone());
    assert!(svc.save_branch(a, &loop_in).await.is_err());

    let post = |amount: i64, debit: &'static str| {
        let env = &env;
        async move {
            env.db
                .save_and_post(
                    &env.admin,
                    &voucher(
                        "PC",
                        date!(2026 - 03 - 10),
                        vec![line(debit, "111", amount)],
                    ),
                    None,
                )
                .await
                .unwrap()
        }
    };
    post(100_000, "6428").await;
    assert_eq!(
        env.db
            .set_current_branch(a, &pick("CN1"))
            .await
            .unwrap()
            .code,
        "CN1"
    );
    post(200_000, "6428").await;
    env.db.set_current_branch(a, &pick("CN1A")).await.unwrap();
    post(30_000, "6428").await;
    env.db.set_current_branch(a, &pick("CN2")).await.unwrap();
    let v2 = post(400_000, "6421").await;
    assert_eq!(env.db.current_branch(a).await.unwrap().code, "CN2");
    assert_eq!(
        svc.voucher_branch(a, v2.voucher.id).await.unwrap().branch,
        "CN2"
    );

    assert_eq!(pd(&env.db, "6428").await, (330_000, 0));
    assert_eq!(pd(&env.db, "111").await, (0, 730_000));
    let cn1_all = env.db.with_branch("CN1", true).await.unwrap();
    assert_eq!(pd(&cn1_all, "6428").await, (230_000, 0));
    assert_eq!(pd(&cn1_all, "111").await, (0, 230_000));
    assert_eq!(pd(&cn1_all, "6421").await, (0, 0));
    let cn1_only = env.db.with_branch("cn1", false).await.unwrap();
    assert_eq!(pd(&cn1_only, "6428").await, (200_000, 0));
    let head_only = env.db.with_branch("TSC", false).await.unwrap();
    assert_eq!(pd(&head_only, "6428").await, (100_000, 0));
    assert_eq!(pd(&head_only, "111").await, (0, 100_000));
    let head_all = env.db.with_branch("TSC", true).await.unwrap();
    assert_eq!(pd(&head_all, "111").await, (0, 730_000));
    assert_eq!(pd(&env.db, "111").await, (0, 730_000));
    assert!(env.db.with_branch("KHONGCO", true).await.is_err());

    assert!(
        svc.set_voucher_branch(a, v2.voucher.id, &pick("CN1"))
            .await
            .is_err()
    );
    env.db
        .voucher_action(
            a,
            v2.voucher.id,
            WorkflowAction::Unpost,
            "sai chi nhánh",
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        svc.set_voucher_branch(a, v2.voucher.id, &pick("CN1"))
            .await
            .unwrap()
            .branch,
        "CN1"
    );
    env.db
        .voucher_action(a, v2.voucher.id, WorkflowAction::SelfPost, "", None)
        .await
        .unwrap();
    let cn1_all = env.db.with_branch("CN1", true).await.unwrap();
    assert_eq!(pd(&cn1_all, "6421").await, (400_000, 0));
    let cn2_all = env.db.with_branch("CN2", true).await.unwrap();
    assert_eq!(pd(&cn2_all, "6421").await, (0, 0));

    assert!(svc.delete_branch(a, "TSC").await.is_err());
    assert!(svc.delete_branch(a, "CN1").await.is_err());
    assert!(svc.delete_branch(a, "CN1A").await.is_err());
    svc.delete_branch(a, "CN2").await.unwrap();
    assert_eq!(env.db.current_branch(a).await.unwrap().code, "TSC");
    let mut off = br("CN1A", "CN1");
    off.id = Some(
        env.db
            .list_branches()
            .await
            .unwrap()
            .into_iter()
            .find(|b| b.code == "CN1A")
            .unwrap()
            .id,
    );
    off.active = false;
    svc.save_branch(a, &off).await.unwrap();
    assert!(env.db.set_current_branch(a, &pick("CN1A")).await.is_err());
    env.verify_clean().await;
}
