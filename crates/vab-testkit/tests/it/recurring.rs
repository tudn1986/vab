use time::macros::date;
use vab_app::input::NewAccountInput;
use vab_app::ports::VoucherFilter;
use vab_app::recurring::*;
use vab_domain::workflow::WorkflowAction;
use vab_testkit::*;

fn tpl(code: &str, debit: &str, amount: i64) -> RecurringInput {
    RecurringInput {
        code: code.into(),
        name: format!("Mẫu {code}"),
        voucher_type: "PKT".into(),
        day_of_month: 31,
        start_month: "2026-02".into(),
        end_month: None,
        active: true,
        memo: "Thuê nhà tháng {MM}/{YYYY}".into(),
        object_id: None,
        currency: None,
        lines: vec![line(debit, "112", amount)],
        invoice: None,
    }
}

fn run(month: &str, post: bool) -> RecurringRunInput {
    RecurringRunInput {
        month: month.into(),
        ids: vec![],
        post,
        invoices: vec![],
        without_invoice: false,
    }
}

async fn vouchers(env: &TestEnv) -> Vec<vab_app::ports::VoucherRow> {
    let mut v = env
        .db
        .list_vouchers(
            &env.admin,
            &VoucherFilter {
                voucher_type: Some("PKT".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    v.sort_by(|a, b| a.posting_date.cmp(&b.posting_date));
    v
}

#[tokio::test]
async fn a_month_creates_the_voucher_once_with_the_clamped_date_and_the_memo_filled_in() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .recurring()
        .create_recurring(a, &tpl("THUE", "6424", 10_000_000))
        .await
        .unwrap();

    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-02", true))
        .await
        .unwrap();
    assert_eq!((r.created, r.skipped, r.failed), (1, 0, 0));
    let v = vouchers(&env).await;
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].posting_date, "2026-02-28");
    assert_eq!(v[0].memo, "Thuê nhà tháng 02/2026");
    assert_eq!(v[0].status, vab_domain::voucher::VoucherStatus::Posted);
    assert_eq!(env.nets().await["6424"], 10_000_000);
    assert_eq!(env.nets().await["112"], -10_000_000);

    let again = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-02", true))
        .await
        .unwrap();
    assert_eq!((again.created, again.skipped), (0, 1));
    assert_eq!(
        again.items[0].voucher_no.as_deref(),
        Some(v[0].voucher_no.as_str())
    );
    assert_eq!(vouchers(&env).await.len(), 1);
    assert_eq!(env.nets().await["6424"], 10_000_000);

    env.db
        .recurring()
        .recurring_run(a, &run("2026-03", true))
        .await
        .unwrap();
    env.db
        .recurring()
        .recurring_run(a, &run("2026-04", true))
        .await
        .unwrap();
    let v = vouchers(&env).await;
    let dates: Vec<&str> = v.iter().map(|x| x.posting_date.as_str()).collect();
    assert_eq!(dates, ["2026-02-28", "2026-03-31", "2026-04-30"]);
    assert_eq!(env.nets().await["6424"], 30_000_000);

    let before = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-01", true))
        .await
        .unwrap();
    assert_eq!(
        (
            before.created,
            before.skipped,
            before.failed,
            before.items.len()
        ),
        (0, 0, 0, 0)
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn due_shows_each_month_as_pending_done_or_out_of_range() {
    let env = env_with(false).await;
    let a = &env.admin;
    let mut limited = tpl("HAN", "6424", 5_000_000);
    limited.end_month = Some("2026-03".into());
    env.db
        .recurring()
        .create_recurring(a, &limited)
        .await
        .unwrap();
    env.db
        .recurring()
        .recurring_run(a, &run("2026-02", true))
        .await
        .unwrap();

    let state = |month: &'static str| {
        let db = env.db.clone();
        let a = env.admin.clone();
        async move {
            db.recurring()
                .recurring_due(&a, month)
                .await
                .unwrap()
                .remove(0)
        }
    };
    let feb = state("2026-02").await;
    assert_eq!(feb.state, "done");
    assert!(feb.voucher_no.is_some());
    assert_eq!((feb.date.as_str(), feb.total), ("2026-02-28", 5_000_000));
    assert_eq!(state("2026-03").await.state, "pending");
    assert_eq!(state("2026-04").await.state, "out_of_range");
    assert_eq!(state("2026-01").await.state, "out_of_range");

    let mut off = limited.clone();
    off.active = false;
    let id = env.db.recurring().list_recurring(a).await.unwrap()[0].id;
    env.db
        .recurring()
        .update_recurring(a, id, &off)
        .await
        .unwrap();
    assert_eq!(state("2026-03").await.state, "inactive");
    assert_eq!(state("2026-02").await.state, "done");
    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-03", true))
        .await
        .unwrap();
    assert_eq!(r.items.len(), 0);
}

#[tokio::test]
async fn a_draft_run_leaves_the_books_alone_and_a_deleted_or_reversed_voucher_lets_the_month_run_again()
 {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .recurring()
        .create_recurring(a, &tpl("THUE", "6424", 10_000_000))
        .await
        .unwrap();

    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-02", false))
        .await
        .unwrap();
    assert_eq!(r.created, 1);
    let v = vouchers(&env).await;
    assert_eq!(v[0].status, vab_domain::voucher::VoucherStatus::Draft);
    assert!(!env.nets().await.contains_key("6424"));
    assert_eq!(
        env.db
            .recurring()
            .recurring_run(a, &run("2026-02", false))
            .await
            .unwrap()
            .skipped,
        1
    );

    let id: vab_domain::VoucherId = v[0].id.parse().unwrap();
    env.db.delete_voucher(a, id).await.unwrap();
    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-02", true))
        .await
        .unwrap();
    assert_eq!((r.created, r.skipped), (1, 0));
    assert_eq!(env.nets().await["6424"], 10_000_000);

    let posted = vouchers(&env)
        .await
        .into_iter()
        .find(|x| x.status == vab_domain::voucher::VoucherStatus::Posted)
        .unwrap();
    env.db
        .voucher_action(
            a,
            posted.id.parse().unwrap(),
            WorkflowAction::Cancel,
            "sai",
            None,
        )
        .await
        .unwrap();
    assert_eq!(env.nets().await["6424"], 0);
    assert_eq!(
        env.db
            .recurring()
            .recurring_due(a, "2026-02")
            .await
            .unwrap()[0]
            .state,
        "pending"
    );
    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-02", true))
        .await
        .unwrap();
    assert_eq!((r.created, r.skipped), (1, 0));
    assert_eq!(env.nets().await["6424"], 10_000_000);
    assert_eq!(
        env.db.recurring().list_recurring(a).await.unwrap()[0].runs,
        1
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn one_failing_template_does_not_stop_the_others() {
    let env = env_with(false).await;
    let a = &env.admin;
    let parent = env.account("6428").await;
    let child = env
        .db
        .catalog_ops()
        .add_account(
            a,
            &NewAccountInput {
                move_balance: None,
                code: "64281".into(),
                name: "Chi phí thuê ngoài".into(),
                parent,
                policy_note: String::new(),
            },
        )
        .await
        .unwrap();
    env.db
        .recurring()
        .create_recurring(a, &tpl("A-THUE", "6424", 10_000_000))
        .await
        .unwrap();
    env.db
        .recurring()
        .create_recurring(a, &tpl("B-NGOAI", "64281", 2_000_000))
        .await
        .unwrap();
    env.db
        .catalog_ops()
        .set_account_active(a, child.id, false)
        .await
        .unwrap();

    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-03", true))
        .await
        .unwrap();
    assert_eq!((r.created, r.skipped, r.failed), (1, 0, 1));
    let by = |code: &str| r.items.iter().find(|i| i.code == code).unwrap().clone();
    assert_eq!(by("A-THUE").status, "created");
    assert_eq!(by("B-NGOAI").status, "error");
    assert!(!by("B-NGOAI").message.is_empty());
    assert_eq!(env.nets().await["6424"], 10_000_000);
    assert!(!env.nets().await.contains_key("64281"));
    env.db
        .catalog_ops()
        .set_account_active(a, child.id, true)
        .await
        .unwrap();
    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-03", true))
        .await
        .unwrap();
    assert_eq!((r.created, r.skipped, r.failed), (1, 1, 0));
    assert_eq!(env.nets().await["64281"], 2_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_template_can_be_made_from_a_posted_voucher_and_ids_limit_the_run() {
    let env = env_with(false).await;
    let a = &env.admin;
    let sample = env
        .db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 01 - 20),
                vec![
                    line("6424", "112", 3_000_000),
                    line("6421", "112", 1_000_000),
                ],
            ),
            None,
        )
        .await
        .unwrap();
    let t = env
        .db
        .recurring()
        .create_recurring_from_voucher(
            a,
            &RecurringFromVoucher {
                voucher_id: sample.voucher.id,
                code: "TUVOUCHER".into(),
                name: "Chi phí hằng tháng".into(),
                day_of_month: 15,
                start_month: "2026-02".into(),
                end_month: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(t.lines.len(), 2);
    assert_eq!(
        (
            t.lines[0].debit_account.as_str(),
            t.lines[0].credit_account.as_str(),
            t.lines[0].amount
        ),
        ("6424", "112", 3_000_000)
    );
    assert_eq!(t.total, 4_000_000);

    let other = env
        .db
        .recurring()
        .create_recurring(a, &tpl("KHAC", "6424", 10_000_000))
        .await
        .unwrap();
    let r = env
        .db
        .recurring()
        .recurring_run(
            a,
            &RecurringRunInput {
                month: "2026-02".into(),
                ids: vec![other.id],
                post: true,
                invoices: vec![],
                without_invoice: false,
            },
        )
        .await
        .unwrap();
    assert_eq!((r.created, r.items.len()), (1, 1));
    let r = env
        .db
        .recurring()
        .recurring_run(a, &run("2026-02", true))
        .await
        .unwrap();
    assert_eq!((r.created, r.skipped), (1, 1));
    let n = env.nets().await;
    assert_eq!((n["6424"], n["6421"]), (16_000_000, 2_000_000));
    env.verify_clean().await;
}

#[tokio::test]
async fn a_bad_template_is_refused_when_it_is_made() {
    let env = env_with(false).await;
    let a = &env.admin;
    let code = |r: Result<RecurringView, vab_app::AppError>| r.unwrap_err().code;

    let mut bad_day = tpl("X1", "6424", 1);
    bad_day.day_of_month = 32;
    assert_eq!(
        code(env.db.recurring().create_recurring(a, &bad_day).await),
        "invalid_input"
    );

    let mut backwards = tpl("X2", "6424", 1);
    backwards.end_month = Some("2026-01".into());
    assert_eq!(
        code(env.db.recurring().create_recurring(a, &backwards).await),
        "invalid_input"
    );

    let mut no_lines = tpl("X3", "6424", 1);
    no_lines.lines.clear();
    assert_eq!(
        code(env.db.recurring().create_recurring(a, &no_lines).await),
        "invalid_input"
    );

    let mut taxed = tpl("X4", "6424", 1);
    taxed.lines[0].tax = Some(vab_domain::tax::LineTax {
        role: vab_domain::tax::TaxRole::Goods,
        group: "g1".into(),
        vat_code: Some("10".into()),
        manual: false,
        invoice: None,
    });
    assert_eq!(
        code(env.db.recurring().create_recurring(a, &taxed).await),
        "invalid_input"
    );

    assert!(
        env.db
            .recurring()
            .create_recurring(a, &tpl("X5", "9999", 1_000))
            .await
            .is_err()
    );
    assert!(
        env.db
            .recurring()
            .create_recurring(a, &tpl("X6", "6424", 0))
            .await
            .is_err()
    );
    assert!(
        env.db
            .recurring()
            .list_recurring(a)
            .await
            .unwrap()
            .is_empty()
    );

    env.db
        .recurring()
        .create_recurring(a, &tpl("OK", "6424", 1_000))
        .await
        .unwrap();
    assert_eq!(
        code(
            env.db
                .recurring()
                .create_recurring(a, &tpl("OK", "6424", 2_000))
                .await
        ),
        "recurring_code_taken"
    );
    assert!(vouchers(&env).await.is_empty());
}

#[tokio::test]
async fn editing_a_template_changes_later_months_only_and_deleting_keeps_the_vouchers() {
    let env = env_with(false).await;
    let a = &env.admin;
    let t = env
        .db
        .recurring()
        .create_recurring(a, &tpl("THUE", "6424", 10_000_000))
        .await
        .unwrap();
    env.db
        .recurring()
        .recurring_run(a, &run("2026-02", true))
        .await
        .unwrap();

    let mut raised = tpl("THUE", "6424", 12_000_000);
    raised.name = "Thuê nhà (tăng giá)".into();
    let view = env
        .db
        .recurring()
        .update_recurring(a, t.id, &raised)
        .await
        .unwrap();
    assert_eq!((view.total, view.runs), (12_000_000, 1));
    env.db
        .recurring()
        .recurring_run(a, &run("2026-03", true))
        .await
        .unwrap();
    assert_eq!(env.nets().await["6424"], 22_000_000);

    env.db.recurring().delete_recurring(a, t.id).await.unwrap();
    assert!(
        env.db
            .recurring()
            .list_recurring(a)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(vouchers(&env).await.len(), 2);
    assert_eq!(env.nets().await["6424"], 22_000_000);
    assert_eq!(
        env.db
            .recurring()
            .delete_recurring(a, t.id)
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn rights_decide_who_can_manage_and_who_can_post_the_run() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .recurring()
        .create_recurring(a, &tpl("THUE", "6424", 10_000_000))
        .await
        .unwrap();
    let viewer = env.user("viewer", &["XEM"], false).await;
    assert_eq!(
        env.db
            .recurring()
            .list_recurring(&viewer)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        env.db
            .recurring()
            .create_recurring(&viewer, &tpl("V1", "6424", 1_000))
            .await
            .is_err()
    );
    let id = env.db.recurring().list_recurring(a).await.unwrap()[0].id;
    assert!(
        env.db
            .recurring()
            .update_recurring(&viewer, id, &tpl("THUE", "6424", 1))
            .await
            .is_err()
    );
    assert!(
        env.db
            .recurring()
            .delete_recurring(&viewer, id)
            .await
            .is_err()
    );
    let r = env
        .db
        .recurring()
        .recurring_run(&viewer, &run("2026-02", true))
        .await
        .unwrap();
    assert_eq!((r.created, r.failed), (0, 1));
    assert!(!env.nets().await.contains_key("6424"));
    assert!(vouchers(&env).await.is_empty());
}
