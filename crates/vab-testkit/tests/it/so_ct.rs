use time::macros::date;
use vab_app::input::RenumberInput;
use vab_catalog::Catalog;
use vab_domain::workflow::WorkflowAction;
use vab_reports::books::*;
use vab_reports::statements::run_statement;
use vab_testkit::*;

fn rn(no: &str, reason: &str) -> RenumberInput {
    RenumberInput {
        voucher_no: no.into(),
        reason: reason.into(),
        version: None,
    }
}

#[tokio::test]
async fn posted_voucher_can_be_renumbered_and_books_show_the_new_number() {
    let env = env().await;
    let a = &env.admin;
    let d = date!(2026 - 03 - 05);
    let v1 = env
        .db
        .save_and_post(
            a,
            &voucher("PT", d, vec![line("111", "511", 1_000_000)]),
            None,
        )
        .await
        .unwrap();
    let v2 = env
        .db
        .save_and_post(
            a,
            &voucher("PT", d, vec![line("111", "511", 2_000_000)]),
            None,
        )
        .await
        .unwrap();
    let old = v1.voucher.voucher_no.to_string();
    assert!(
        v1.allowed_actions.contains(&"renumber"),
        "{:?}",
        v1.allowed_actions
    );

    let e = env
        .db
        .renumber_voucher(a, v1.voucher.id, &rn("PT-TAY-01", " "))
        .await
        .unwrap_err();
    assert_eq!(e.code, "reason_required");
    let e = env
        .db
        .renumber_voucher(
            a,
            v1.voucher.id,
            &rn(v2.voucher.voucher_no.as_str(), "đánh lại"),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "voucher_no_taken");
    assert!(e.details.is_some());
    let e = env
        .db
        .renumber_voucher(a, v1.voucher.id, &rn(&old, "x"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    let mut stale = rn("PT-TAY-01", "đánh lại");
    stale.version = Some(v1.voucher.version - 1);
    let e = env
        .db
        .renumber_voucher(a, v1.voucher.id, &stale)
        .await
        .unwrap_err();
    assert_eq!(e.code, "version_conflict");

    let pc = env
        .db
        .save_and_post(
            a,
            &voucher("PC", d, vec![line("6421", "111", 100_000)]),
            None,
        )
        .await
        .unwrap();
    let got = env
        .db
        .renumber_voucher(
            a,
            v1.voucher.id,
            &rn(pc.voucher.voucher_no.as_str(), "đánh lại theo sổ giấy"),
        )
        .await
        .unwrap();
    let new_no = pc.voucher.voucher_no.to_string();
    assert_eq!(got.voucher.voucher_no.as_str(), new_no);
    assert_eq!(got.voucher.status.as_str(), "posted");

    let mut c = env.db.write_conn().await.unwrap();
    let kept: (String,) =
        sqlx::query_as("SELECT voucher_no FROM ledger_entry WHERE voucher_id = ?1")
            .bind(v1.voucher.id.as_uuid().as_bytes().to_vec())
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert_eq!(kept.0, old);
    let audit: (String, String) = sqlx::query_as(
        "SELECT subject, detail FROM audit_event WHERE kind = 'voucher_no_changed' ORDER BY seq DESC LIMIT 1",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(audit.0, new_no);
    assert_eq!(audit.1, format!("{old} → {new_no}; đánh lại theo sổ giấy"));
    drop(c);
    let from = date!(2026 - 03 - 01);
    let to = date!(2026 - 03 - 31);
    let gl = general_ledger(&env.db, "111", from, to, BookOptions::default())
        .await
        .unwrap();
    let row = gl
        .rows
        .iter()
        .find(|r| r.voucher_id.as_deref() == Some(v1.voucher.id.to_string().as_str()))
        .unwrap();
    assert_eq!(row.voucher_no.as_deref(), Some(new_no.as_str()));
    let j = general_journal(&env.db, from, to, BookOptions::default())
        .await
        .unwrap();
    assert!(
        j.rows
            .iter()
            .any(|r| r.voucher_no.as_deref() == Some(new_no.as_str())
                && r.voucher_type.as_deref() == Some("PT"))
    );
    assert!(
        !j.rows
            .iter()
            .any(|r| r.voucher_no.as_deref() == Some(old.as_str()))
    );
    env.verify_clean().await;

    env.db
        .voucher_action(a, v2.voucher.id, WorkflowAction::Cancel, "sai", None)
        .await
        .unwrap();
    let e = env
        .db
        .renumber_voucher(a, v2.voucher.id, &rn("PT-TAY-02", "x"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "voucher_cancelled");
    let v2v = env.db.get_voucher(a, v2.voucher.id).await.unwrap();
    assert!(!v2v.allowed_actions.contains(&"renumber"));

    for p in env.db.catalog_ops().list_periods(a).await.unwrap() {
        if p.number <= 3 {
            env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
        }
    }
    let e = env
        .db
        .renumber_voucher(a, pc.voucher.id, &rn("PC-TAY-01", "x"))
        .await
        .unwrap_err();
    assert!(e.message_vi.contains("khóa"), "{e:?}");
}

#[tokio::test]
async fn draft_renumber_needs_no_reason_and_trade_takes_a_typed_number() {
    let env = env().await;
    let a = &env.admin;
    let d = date!(2026 - 04 - 02);
    let draft = env
        .db
        .save_voucher(
            a,
            None,
            &voucher("PKT", d, vec![line("6421", "111", 50_000)]),
            None,
        )
        .await
        .unwrap();
    assert!(!draft.allowed_actions.contains(&"renumber"));
    let got = env
        .db
        .renumber_voucher(a, draft.voucher.id, &rn("PKT-NHAP-1", ""))
        .await
        .unwrap();
    assert_eq!(got.voucher.voucher_no.as_str(), "PKT-NHAP-1");
    assert_eq!(got.voucher.status.as_str(), "draft");

    env.object("NCC1", "supplier").await;
    let svc = vab_app::trade::TradeLine {
        description: "Dịch vụ".into(),
        account: Some("6421".into()),
        amount: 1_000_000,
        ..Default::default()
    };
    let doc = |no: Option<&str>| vab_app::trade::TradeInput {
        voucher_no: no.map(str::to_owned),
        ..vab_app::trade::TradeInput::new(d, "NCC1".into(), vec![svc.clone()])
    };
    let t = env
        .db
        .trade()
        .post_purchase(a, &doc(Some(" MH-TAY-01 ")), None)
        .await
        .unwrap();
    assert_eq!(t.voucher_no, "MH-TAY-01");
    let e = env
        .db
        .trade()
        .post_purchase(a, &doc(Some("PKT-NHAP-1")), None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "voucher_no_taken");
    let auto = env
        .db
        .trade()
        .post_purchase(a, &doc(None), None)
        .await
        .unwrap();
    assert_ne!(auto.voucher_no, "MH-TAY-01");
}

#[tokio::test]
async fn detail_books_and_s61_rows_carry_the_voucher() {
    let env = env().await;
    let a = &env.admin;
    let kh = env.object("KH01", "customer").await;
    let d = date!(2026 - 05 - 03);
    let mut l = line("131", "511", 3_000_000);
    l.debit_object = Some(kh);
    let v = env
        .db
        .save_and_post(a, &voucher("PKT", d, vec![l]), None)
        .await
        .unwrap();
    let mut l = line("111", "131", 1_000_000);
    l.credit_object = Some(kh);
    let pt = env
        .db
        .save_and_post(a, &voucher("PT", d, vec![l]), None)
        .await
        .unwrap();
    let pay = env
        .db
        .save_and_post(
            a,
            &voucher("BN", d, vec![line("33311", "112", 10_000)]),
            None,
        )
        .await
        .unwrap();
    let (from, to) = (date!(2026 - 05 - 01), date!(2026 - 05 - 31));
    let books = detail_ledger(&env.db, "131", None, from, to, BookOptions::default())
        .await
        .unwrap();
    let ids: Vec<_> = books
        .iter()
        .flat_map(|b| b.rows.iter().filter_map(|r| r.voucher_id.clone()))
        .collect();
    assert!(ids.contains(&v.voucher.id.to_string()));
    assert!(ids.contains(&pt.voucher.id.to_string()));
    assert!(
        books
            .iter()
            .flat_map(|b| &b.rows)
            .all(|r| r.voucher_type.is_some())
    );
    let cash = vab_reports::cashbook::cash_book(&env.db, "111", from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(
        cash.rows[0].voucher_id.as_deref(),
        Some(pt.voucher.id.to_string().as_str())
    );
    let s61 = vab_reports::vat::s61_book(&env.db, from, to).await.unwrap();
    assert!(s61.rows.iter().any(|r| r.voucher_id.as_deref()
        == Some(pay.voucher.id.to_string().as_str())
        && r.voucher_type.as_deref() == Some("BN")));
}

#[tokio::test]
async fn statement_rows_explain_where_the_figures_come_from() {
    let env = env().await;
    let cat = Catalog::tt99().unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 02 - 01),
                vec![line("111", "4118", 7_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 02 - 02),
                vec![line("112", "111", 2_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let b01 = run_statement(
        &env.db,
        &cat,
        "B01",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    let r111 = b01.rows.iter().find(|r| r.code == "111").unwrap();
    assert_eq!(r111.formula, "DuNo(111) + DuNo(112) + DuNo(113)");
    let calls: Vec<_> = r111
        .trace
        .iter()
        .map(|t| (t.func.as_str(), t.account.as_str(), t.values[0]))
        .collect();
    assert_eq!(
        calls,
        vec![
            ("DuNo", "111", 5_000_000),
            ("DuNo", "112", 2_000_000),
            ("DuNo", "113", 0)
        ]
    );
    let r110 = b01.rows.iter().find(|r| r.code == "110").unwrap();
    assert!(r110.trace.iter().all(|t| t.kind == "ref"));
    assert_eq!(
        r110.trace
            .iter()
            .map(|t| t.code.as_str())
            .collect::<Vec<_>>(),
        vec!["111", "112"]
    );
    assert_eq!(r110.trace[0].values[0], r111.values[0]);
    let old: vab_reports::statements::StatementRow = serde_json::from_str(
        r#"{"code":"111","name":"Tiền","level":3,"values":[1],"hidden":false}"#,
    )
    .unwrap();
    assert!(old.trace.is_empty());
}
