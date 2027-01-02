use time::macros::date;
use vab_domain::permission::Action;
use vab_domain::tax::{InvoiceInfo, LineTax, TaxDirection, TaxRole};
use vab_domain::workflow::WorkflowAction;
use vab_domain::*;
use vab_testkit::*;

fn invoice() -> InvoiceInfo {
    InvoiceInfo {
        direction: TaxDirection::Output,
        kind: "gtgt".into(),
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: "0000123".into(),
        date: date!(2026 - 03 - 05),
        authority_code: None,
        party_tax_code: "0309876543".into(),
        party_name: "Khách hàng 01".into(),
        party_address: String::new(),
    }
}

fn taxed_sale(cust: ObjectId) -> vab_app::input::VoucherInput {
    let mut goods = line("131", "511", 1_000_000);
    goods.debit_object = Some(cust);
    goods.tax = Some(LineTax {
        role: TaxRole::Goods,
        group: "g1".into(),
        vat_code: Some("10".into()),
        manual: false,
        invoice: Some(invoice()),
    });
    let mut vat = line("131", "33311", 100_000);
    vat.debit_object = Some(cust);
    vat.tax = Some(LineTax {
        role: TaxRole::Vat,
        group: "g1".into(),
        vat_code: None,
        manual: false,
        invoice: None,
    });
    voucher("PKT", date!(2026 - 03 - 05), vec![goods, vat])
}

#[tokio::test]
async fn slice_post_reverse_and_second_reverse_fails() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let v = env
        .db
        .save_and_post(&env.admin, &taxed_sale(cust), Some("req-1"))
        .await
        .expect("post");
    assert_eq!(v.voucher.status, VoucherStatus::Posted);

    let nets = env.nets().await;
    assert_eq!(nets["131"], 1_100_000);
    assert_eq!(nets["511"], -1_000_000);
    assert_eq!(nets["33311"], -100_000);
    let (d, c) = env.totals().await;
    assert_eq!(d, c, "trial balance: total debit = total credit");
    assert_eq!(d, 1_100_000);
    env.verify_clean().await;

    let again = env
        .db
        .save_and_post(&env.admin, &taxed_sale(cust), Some("req-1"))
        .await
        .expect("retry");
    assert_eq!(again.voucher.id, v.voucher.id);
    let count: (i64,) = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_as("SELECT COUNT(*) FROM ledger_entry")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(count.0, 1);

    let rev = env
        .db
        .voucher_action(
            &env.admin,
            v.voucher.id,
            WorkflowAction::Cancel,
            "Hóa đơn lập sai",
            None,
        )
        .await
        .expect("cancel");
    assert_eq!(rev.voucher.status, VoucherStatus::Cancelled);
    assert!(rev.voucher.voucher_no.as_str().starts_with("HUY-"));
    assert_eq!(
        rev.cancel.as_ref().unwrap().cancelled_no,
        v.voucher.voucher_no.as_str()
    );
    let nets = env.nets().await;
    for (code, n) in &nets {
        assert_eq!(*n, 0, "account {code} must net to zero after the reversal");
    }
    env.verify_clean().await;

    let second = env
        .db
        .voucher_action(
            &env.admin,
            v.voucher.id,
            WorkflowAction::Cancel,
            "lần hai",
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(second.code, "invalid_transition");
    assert_eq!(second.http_status(), 409);
    let unpost = env
        .db
        .voucher_action(&env.admin, v.voucher.id, WorkflowAction::Unpost, "x", None)
        .await
        .unwrap_err();
    assert_eq!(unpost.code, "invalid_transition");
}

#[tokio::test]
async fn unpost_hides_the_pair_and_posting_again_works() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let v = env
        .db
        .save_and_post(&env.admin, &taxed_sale(cust), None)
        .await
        .unwrap();
    let e = env
        .db
        .voucher_action(&env.admin, v.voucher.id, WorkflowAction::Unpost, "", None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "reason_required");
    let un = env
        .db
        .voucher_action(
            &env.admin,
            v.voucher.id,
            WorkflowAction::Unpost,
            "sửa số liệu",
            None,
        )
        .await
        .unwrap();
    assert_eq!(un.voucher.status, VoucherStatus::Draft);
    assert_eq!(un.voucher.posting_revision, 1);
    for (code, n) in env.nets().await {
        assert_eq!(n, 0, "after un-post {code} is back to zero");
    }
    let voided: (i64,) = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_as("SELECT COUNT(*) FROM ledger_entry WHERE voided = 1")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(
        voided.0, 2,
        "the original and its mirror are marked as a voided pair"
    );
    let re = env
        .db
        .voucher_action(&env.admin, v.voucher.id, WorkflowAction::SelfPost, "", None)
        .await
        .unwrap();
    assert_eq!(re.voucher.status, VoucherStatus::Posted);
    assert_eq!(re.voucher.voucher_no, v.voucher.voucher_no);
    assert_eq!(env.nets().await["131"], 1_100_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn ledger_is_append_only_by_trigger() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    env.db
        .save_and_post(&env.admin, &taxed_sale(cust), None)
        .await
        .unwrap();
    let mut c = env.db.write_conn().await.unwrap();
    for sql in [
        "UPDATE ledger_line SET amount = amount + 1",
        "DELETE FROM ledger_line",
        "DELETE FROM ledger_entry",
        "UPDATE ledger_entry SET posting_date = '2026-01-01'",
        "UPDATE ledger_entry SET voided = 1, memo_fake = 1",
        "UPDATE audit_event SET detail = 'x'",
        "DELETE FROM audit_event",
    ] {
        let r = sqlx::query(sql).execute(&mut *c).await;
        assert!(r.is_err(), "must be refused: {sql}");
    }
    sqlx::query("UPDATE ledger_entry SET voided = 1")
        .execute(&mut *c)
        .await
        .expect("void is allowed");
    assert!(
        sqlx::query("UPDATE ledger_entry SET voided = 0")
            .execute(&mut *c)
            .await
            .is_err(),
        "and never back"
    );
}

#[tokio::test]
async fn posting_into_a_locked_period_is_refused_and_unlock_needs_a_reason() {
    let env = env().await;
    let periods = env.db.catalog_ops().list_periods(&env.admin).await.unwrap();
    let march = periods
        .iter()
        .find(|p| p.start == date!(2026 - 03 - 01))
        .unwrap();
    for p in periods.iter().filter(|p| p.start < march.start) {
        env.db
            .catalog_ops()
            .lock_period(&env.admin, p.id)
            .await
            .unwrap();
    }
    let locked = env
        .db
        .catalog_ops()
        .lock_period(&env.admin, march.id)
        .await
        .unwrap();
    assert!(locked.period.locked);
    let cust = env.object("KH01", "customer").await;
    let e = env
        .db
        .save_and_post(&env.admin, &taxed_sale(cust), None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "period_closed");
    assert_eq!(e.http_status(), 422);
    assert_eq!(
        env.db
            .catalog_ops()
            .unlock_period(&env.admin, march.id, "")
            .await
            .unwrap_err()
            .code,
        "reason_required"
    );
    env.db
        .catalog_ops()
        .unlock_period(&env.admin, march.id, "bổ sung chứng từ")
        .await
        .unwrap();
    env.db
        .save_and_post(&env.admin, &taxed_sale(cust), None)
        .await
        .unwrap();
    env.verify_clean().await;
}

#[tokio::test]
async fn separation_of_duties_and_self_posting_tick() {
    let env = env().await;
    let ketoan = env.user("ketoan", &["KTTT"], false).await;
    let cash = voucher(
        "PT",
        date!(2026 - 02 - 02),
        vec![line("111", "511", 500_000)],
    );
    let v = env
        .db
        .save_voucher(&ketoan, None, &cash, None)
        .await
        .expect("creator saves");
    let e = env
        .db
        .voucher_action(&ketoan, v.voucher.id, WorkflowAction::SelfPost, "", None)
        .await
        .unwrap_err();
    assert_eq!(e.http_status(), 403);
    env.db
        .voucher_action(&ketoan, v.voucher.id, WorkflowAction::Submit, "", None)
        .await
        .unwrap();
    env.db
        .voucher_action(&env.admin, v.voucher.id, WorkflowAction::Approve, "", None)
        .await
        .unwrap();
    let posted = env
        .db
        .voucher_action(&env.admin, v.voucher.id, WorkflowAction::Post, "", None)
        .await
        .unwrap();
    assert_eq!(posted.voucher.status, VoucherStatus::Posted);
    assert!(ketoan.has(
        vab_domain::permission::Function::CashReceipt,
        Action::CREATE
    ));
    env.verify_clean().await;
}
