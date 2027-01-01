use time::macros::date;
use vab_app::ports::VoucherFilter;
use vab_domain::permission::{Action, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::*;
use vab_reports::books::*;
use vab_testkit::*;

fn service_purchase(supp: ObjectId) -> vab_app::input::VoucherInput {
    let mut a = line("6427", "331", 25_000_000);
    a.credit_object = Some(supp);
    let mut b = line("1331", "331", 2_000_000);
    b.credit_object = Some(supp);
    voucher("PKT", date!(2026 - 03 - 30), vec![a, b])
}

async fn journal_total(env: &TestEnv, from: time::Date, to: time::Date) -> (i64, usize) {
    let j = general_journal(&env.db, from, to, BookOptions::default())
        .await
        .unwrap();
    (j.total_debit, j.rows.len())
}

#[tokio::test]
async fn cancel_in_december_removes_the_march_voucher_everywhere() {
    let env = env().await;
    let a = &env.admin;
    let supp = env.object("NCC01", "supplier").await;
    let v = env
        .db
        .save_and_post(a, &service_purchase(supp), None)
        .await
        .unwrap();
    let old_no = v.voucher.voucher_no.to_string();
    assert_eq!(
        journal_total(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31))
            .await
            .0,
        27_000_000
    );

    let c = env
        .db
        .voucher_action(
            a,
            v.voucher.id,
            WorkflowAction::Cancel,
            "Nhập trùng hóa đơn",
            None,
        )
        .await
        .unwrap();
    assert_eq!(c.voucher.status, VoucherStatus::Cancelled);
    let info = c.cancel.clone().unwrap();
    assert_eq!(info.cancelled_no, old_no);
    assert_eq!(info.reason, "Nhập trùng hóa đơn");
    assert!(c.allowed_actions.is_empty(), "{:?}", c.allowed_actions);

    assert_eq!(
        journal_total(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31)).await,
        (0, 0)
    );
    assert_eq!(
        journal_total(&env, date!(2026 - 12 - 01), date!(2026 - 12 - 31)).await,
        (0, 0)
    );
    let tb = trial_balance(
        &env.db,
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
        None,
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert!(
        tb.rows
            .iter()
            .all(|r| r.amounts.period_debit == 0 && r.amounts.period_credit == 0)
    );
    {
        let mut conn = env.db.write_conn().await.unwrap();
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT posting_date, voided FROM ledger_entry WHERE voucher_id = ?1 ORDER BY entry_no",
        )
        .bind(v.voucher.id.as_uuid().as_bytes().to_vec())
        .fetch_all(&mut *conn)
        .await
        .unwrap();
        assert_eq!(
            rows,
            vec![("2026-03-30".to_owned(), 1), ("2026-03-30".to_owned(), 1)]
        );
        let audit: Vec<(String, String)> =
            sqlx::query_as("SELECT kind, subject FROM audit_event WHERE subject = ?1 AND kind LIKE 'voucher_cancel%'")
                .bind(&old_no)
                .fetch_all(&mut *conn)
                .await
                .unwrap();
        assert_eq!(
            audit,
            vec![("voucher_cancelled".to_owned(), old_no.clone())],
            "one line (HB-07)"
        );
    }
    env.verify_clean().await;

    let list = env
        .db
        .list_vouchers(a, &VoucherFilter::default())
        .await
        .unwrap();
    assert!(list.iter().all(|r| r.id != v.voucher.id.to_string()));
    let e = env
        .db
        .list_vouchers(
            a,
            &VoucherFilter {
                status: Some("cancelled".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.http_status(), 400);
    let gone = env.db.list_cancelled(a, &Default::default()).await.unwrap();
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].voucher_no, old_no);
    assert_eq!(gone[0].total, 27_000_000);

    let next_before = env
        .db
        .next_voucher_no(a, "PKT", date!(2026 - 03 - 31))
        .await
        .unwrap();
    let mut again = service_purchase(supp);
    again.voucher_no = Some(old_no.clone());
    let reused = env.db.save_and_post(a, &again, None).await.unwrap();
    assert_eq!(reused.voucher.voucher_no.as_str(), old_no);
    let next_after = env
        .db
        .next_voucher_no(a, "PKT", date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(next_before, next_after);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_locked_period_blocks_the_cancel_and_writes_nothing() {
    let env = env().await;
    let a = &env.admin;
    let supp = env.object("NCC01", "supplier").await;
    let v = env
        .db
        .save_and_post(a, &service_purchase(supp), None)
        .await
        .unwrap();
    for p in env.db.catalog_ops().list_periods(a).await.unwrap() {
        if p.number <= 3 {
            env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
        }
    }
    let count = |env: &TestEnv| {
        let db = env.db.clone();
        async move {
            let mut c = db.write_conn().await.unwrap();
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM ledger_entry")
                .fetch_one(&mut *c)
                .await
                .unwrap()
        }
    };
    let before = count(&env).await;
    let check = env.db.cancel_check(a, v.voucher.id).await.unwrap();
    assert!(
        check
            .blocked
            .as_ref()
            .is_some_and(|b| b.code == "period_closed"),
        "{check:?}"
    );
    let e = env
        .db
        .voucher_action(a, v.voucher.id, WorkflowAction::Cancel, "sai", None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "period_closed");
    assert_eq!(count(&env).await, before, "NT-04: no entry written");
    let v2 = env
        .db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 04 - 02),
                vec![line("6421", "111", 10_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let e = env
        .db
        .voucher_action(
            a,
            v2.voucher.id,
            WorkflowAction::Cancel,
            "sai",
            Some(date!(2026 - 12 - 22)),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "cancel_date_fixed");
}

#[tokio::test]
async fn unposted_drafts_are_cancelled_not_deleted_and_new_drafts_leave_a_snapshot() {
    let env = env().await;
    let a = &env.admin;
    let v = env
        .db
        .save_and_post(
            a,
            &voucher(
                "PC",
                date!(2026 - 05 - 04),
                vec![line("6421", "111", 300_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let un = env
        .db
        .voucher_action(a, v.voucher.id, WorkflowAction::Unpost, "sửa số tiền", None)
        .await
        .unwrap();
    assert_eq!(un.voucher.status, VoucherStatus::Draft);
    assert!(un.unposted);
    assert!(un.allowed_actions.contains(&"cancel"));
    assert!(
        !un.allowed_actions.contains(&"delete"),
        "{:?}",
        un.allowed_actions
    );
    let bo = env
        .db
        .list_vouchers(
            a,
            &VoucherFilter {
                status: Some("unposted".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(bo.len(), 1);
    assert!(bo[0].unposted);
    let e = env.db.delete_voucher(a, v.voucher.id).await.unwrap_err();
    assert_eq!(e.code, "voucher_has_history");
    let c = env
        .db
        .voucher_action(
            a,
            v.voucher.id,
            WorkflowAction::Cancel,
            "không dùng nữa",
            None,
        )
        .await
        .unwrap();
    assert_eq!(c.voucher.status, VoucherStatus::Cancelled);
    let d = env
        .db
        .save_voucher(
            a,
            None,
            &voucher(
                "PKT",
                date!(2026 - 05 - 06),
                vec![line("6421", "111", 1_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db.delete_voucher(a, d.voucher.id).await.unwrap();
    {
        let mut conn = env.db.write_conn().await.unwrap();
        let kinds: Vec<String> =
            sqlx::query_scalar("SELECT kind FROM voucher_snapshot ORDER BY seq")
                .fetch_all(&mut *conn)
                .await
                .unwrap();
        assert_eq!(kinds, vec!["cancel".to_owned(), "delete".to_owned()]);
        assert!(
            sqlx::query("DELETE FROM voucher_snapshot")
                .execute(&mut *conn)
                .await
                .is_err()
        );
    }
    env.verify_clean().await;
}

#[tokio::test]
async fn unposting_releases_the_matched_bank_line() {
    let env = env().await;
    let a = &env.admin;
    let v = env
        .db
        .save_and_post(
            a,
            &voucher(
                "BN",
                date!(2026 - 06 - 03),
                vec![line("6427", "112", 550_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let mut conn = env.db.write_conn().await.unwrap();
    let no: i64 = sqlx::query_scalar("SELECT entry_no FROM ledger_entry WHERE voucher_id = ?1")
        .bind(v.voucher.id.as_uuid().as_bytes().to_vec())
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO bank_stmt (account, stmt_date, amount, match_id, created_by, created_at) \
         VALUES ('112', '2026-06-03', -550000, 1, 'admin', '2026-06-04T00:00:00Z')",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    sqlx::query("INSERT INTO bank_match (id, account, matched_by, matched_at) VALUES (1, '112', 'admin', '2026-06-04T00:00:00Z')")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("INSERT INTO bank_match_book (entry_no, line_no, match_id) VALUES (?1, 2, 1)")
        .bind(no)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let check = env.db.cancel_check(a, v.voucher.id).await.unwrap();
    assert!(check.blocked.is_none(), "{check:?}");
    assert_eq!(check.effects.len(), 1);
    assert_eq!(check.effects[0].kind, "bank_line");
    env.db
        .voucher_action(
            a,
            v.voucher.id,
            WorkflowAction::Unpost,
            "sai tài khoản",
            None,
        )
        .await
        .unwrap();
    let mut conn = env.db.write_conn().await.unwrap();
    let left: Option<i64> = sqlx::query_scalar("SELECT match_id FROM bank_stmt")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(left, None, "HB-08");
}

#[tokio::test]
async fn module_vouchers_are_cancelled_in_their_module_and_the_sale_leaves_on_its_own_date() {
    let env = env().await;
    let a = &env.admin;
    let cust = env.object("KH01", "customer").await;
    let mut sale = line("131", "511", 4_000_000);
    sale.debit_object = Some(cust);
    let v = env
        .db
        .save_and_post(a, &voucher("PKT", date!(2026 - 02 - 10), vec![sale]), None)
        .await
        .unwrap();
    {
        let mut conn = env.db.write_conn().await.unwrap();
        let owned: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trade_adjust_doc")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        assert_eq!(owned, 0);
    }
    let check = env.db.cancel_check(a, v.voucher.id).await.unwrap();
    assert!(check.owner.is_none() && check.blocked.is_none());
    let got = env.db.get_voucher(a, v.voucher.id).await.unwrap();
    assert!(got.owner.is_none());
    assert!(got.allowed_actions.contains(&"cancel"));
}

#[tokio::test]
async fn editing_someone_elses_voucher_follows_the_role_setting() {
    let env = env().await;
    let a = &env.admin;
    let author = env.user("lap", &["KTTH"], true).await;
    let other = env.user("khac", &["KTTH"], true).await;
    let d = env
        .db
        .save_voucher(
            &author,
            None,
            &voucher(
                "PKT",
                date!(2026 - 07 - 01),
                vec![line("6421", "111", 70_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let mut input = voucher(
        "PKT",
        date!(2026 - 07 - 01),
        vec![line("6421", "111", 80_000)],
    );
    input.version = Some(d.voucher.version);
    let saved = env
        .db
        .save_voucher(&other, Some(d.voucher.id), &input, None)
        .await
        .unwrap();
    assert_eq!(saved.voucher.lines[0].amount.amount.get(), 80_000);
    let roles = env.db.users().list_roles(a).await.unwrap();
    let ktth = roles.iter().find(|r| r.code == "KTTH").unwrap();
    let grants: Vec<(Function, Action)> = ktth
        .grants
        .iter()
        .map(|(f, bits)| {
            (
                Function::parse(f).unwrap(),
                Action::from_bits_truncate(*bits) - Action::EDIT_ANY,
            )
        })
        .filter(|(f, _)| !matches!(f, Function::PeriodLock | Function::PeriodUnlock))
        .collect();
    env.db
        .users()
        .set_role_grants(a, "KTTH", &grants)
        .await
        .unwrap();
    let other = env
        .db
        .authenticate(&env.db.login("khac", "matkhau-456").await.unwrap().token)
        .await
        .unwrap()
        .actor;
    let mut input = voucher(
        "PKT",
        date!(2026 - 07 - 01),
        vec![line("6421", "111", 90_000)],
    );
    input.version = Some(saved.voucher.version);
    let e = env
        .db
        .save_voucher(&other, Some(d.voucher.id), &input, None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_own_voucher");
    assert!(
        env.db
            .save_voucher(&author, Some(d.voucher.id), &input, None)
            .await
            .is_ok()
    );
}
