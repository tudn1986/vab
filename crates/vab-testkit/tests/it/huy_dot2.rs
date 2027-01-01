use time::macros::date;
use vab_app::trade::*;
use vab_domain::workflow::WorkflowAction;
use vab_domain::*;
use vab_testkit::*;

#[tokio::test]
async fn copying_a_cancelled_voucher_fills_a_new_form_and_saving_records_the_source() {
    let env = env().await;
    let a = &env.admin;
    let supp = env.object("NCC01", "supplier").await;
    let mut l = line("6427", "331", 25_000_000);
    l.credit_object = Some(supp);
    l.memo = "Phí dịch vụ".into();
    let mut input = voucher("PKT", date!(2026 - 03 - 30), vec![l]);
    input.memo = "Dịch vụ tháng 3".into();
    let v = env.db.save_and_post(a, &input, None).await.unwrap();
    let old_no = v.voucher.voucher_no.to_string();
    env.db
        .voucher_action(a, v.voucher.id, WorkflowAction::Cancel, "nhập trùng", None)
        .await
        .unwrap();

    let count = |env: &TestEnv| {
        let db = env.db.clone();
        async move {
            let mut c = db.write_conn().await.unwrap();
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM voucher")
                .fetch_one(&mut *c)
                .await
                .unwrap()
        }
    };
    let before = count(&env).await;
    let cp = env.db.voucher_copy(a, v.voucher.id).await.unwrap();
    assert_eq!(count(&env).await, before, "copy writes nothing");
    assert_eq!(cp.copied_from_no, old_no);
    assert_eq!(cp.input.voucher_no, None);
    assert_eq!(cp.input.posting_date, vab_domain::dates::business_today());
    assert_eq!(cp.input.memo, "Dịch vụ tháng 3");
    assert_eq!(cp.input.lines.len(), 1);
    assert_eq!(cp.input.lines[0].amount, Some(25_000_000));
    assert_eq!(cp.input.lines[0].credit_object, Some(supp));
    assert_eq!(cp.input.lines[0].memo, "Phí dịch vụ");

    let mut again = cp.input.clone();
    again.posting_date = date!(2026 - 04 - 02);
    again.voucher_date = date!(2026 - 04 - 02);
    let n = env.db.save_voucher(a, None, &again, None).await.unwrap();
    env.db
        .mark_copied(a, n.voucher.id, v.voucher.id)
        .await
        .unwrap();
    env.db
        .mark_copied(a, n.voucher.id, v.voucher.id)
        .await
        .unwrap();
    {
        let mut c = env.db.write_conn().await.unwrap();
        let src: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT copied_from FROM voucher WHERE id = ?1")
                .bind(n.voucher.id.as_uuid().as_bytes().to_vec())
                .fetch_one(&mut *c)
                .await
                .unwrap();
        assert_eq!(src, Some(v.voucher.id.as_uuid().as_bytes().to_vec()));
        let lines: Vec<String> =
            sqlx::query_scalar("SELECT detail FROM audit_event WHERE kind = 'voucher_copied'")
                .fetch_all(&mut *c)
                .await
                .unwrap();
        assert_eq!(lines, vec![format!("Sao chép từ {old_no}")]);
    }

    let h = env.db.voucher_history(a, v.voucher.id).await.unwrap();
    let kinds: Vec<&str> = h.iter().map(|r| r.kind.as_str()).collect();
    assert!(kinds.contains(&"voucher_cancelled"), "{kinds:?}");
    assert_eq!(kinds.last(), Some(&"voucher_cancelled"));
    assert!(
        h.last()
            .unwrap()
            .snapshot
            .as_deref()
            .is_some_and(|s| s.contains("Dịch vụ tháng 3"))
    );
    assert!(!kinds.contains(&"voucher_copied"));
    let h2 = env.db.voucher_history(a, n.voucher.id).await.unwrap();
    assert!(h2.iter().any(|r| r.kind == "voucher_copied"), "{h2:?}");
    env.verify_clean().await;
}

#[tokio::test]
async fn renumbered_vouchers_keep_their_history() {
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
    env.db
        .renumber_voucher(
            a,
            v.voucher.id,
            &vab_app::input::RenumberInput {
                voucher_no: "PC-TAY-09".into(),
                reason: "đổi số theo sổ quỹ".into(),
                version: Some(v.voucher.version),
            },
        )
        .await
        .unwrap();
    let h = env.db.voucher_history(a, v.voucher.id).await.unwrap();
    let kinds: Vec<&str> = h.iter().map(|r| r.kind.as_str()).collect();
    assert!(kinds.contains(&"voucher_no_changed"), "{kinds:?}");
    assert!(
        h.iter().any(|r| r.subject == v.voucher.voucher_no.as_str()),
        "old number kept: {kinds:?}"
    );
}

#[tokio::test]
async fn a_sale_is_copied_from_its_input_with_the_invoice_left_blank() {
    let env = env().await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    let s = TradeLine {
        description: "Lắp đặt".into(),
        amount: 1_000_000,
        vat_code: Some("10".into()),
        ..Default::default()
    };
    let input = TradeInput {
        invoice: Some(TradeInvoice {
            form_no: "1".into(),
            series: "C26TAA".into(),
            number: "0000123".into(),
            date: date!(2026 - 03 - 02),
            kind: String::new(),
        }),
        memo: "Bán dịch vụ".into(),
        attachments: "02 hóa đơn".into(),
        ..TradeInput::new(date!(2026 - 03 - 02), "KH1".into(), vec![s])
    };
    let t = env.db.trade().post_sale(a, &input, None).await.unwrap();
    let vid: VoucherId = t.voucher_id.parse().unwrap();
    let cp = env.db.trade_copy(a, vid).await.unwrap();
    assert_eq!(cp.kind, "sale");
    assert_eq!(cp.copied_from_no, t.voucher_no);
    assert_eq!(cp.input.partner, "KH1");
    assert_eq!(cp.input.lines[0].amount, 1_000_000);
    assert_eq!(cp.input.lines[0].vat_code.as_deref(), Some("10"));
    let inv = cp.input.invoice.as_ref().unwrap();
    assert!(inv.number.is_empty() && inv.series.is_empty());
    assert!(cp.input.attachments.is_empty());
    assert!(cp.notes.iter().any(|n| n.contains("số hóa đơn")));
    let e = env.db.voucher_copy(a, vid).await.unwrap_err();
    assert_eq!(e.code, "copy_not_available");
}
