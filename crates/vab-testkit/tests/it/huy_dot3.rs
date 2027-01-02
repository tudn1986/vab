use time::macros::date;
use vab_app::cancel::ReversalInput;
use vab_app::listing::GridQuery;
use vab_app::stock::StockCancelInput;
use vab_app::trade::*;
use vab_domain::*;
use vab_reports::books::*;
use vab_testkit::*;

fn sale_input() -> TradeInput {
    TradeInput {
        invoice: Some(TradeInvoice {
            form_no: "1".into(),
            series: "C26TAA".into(),
            number: "0000123".into(),
            date: date!(2026 - 03 - 02),
            kind: String::new(),
        }),
        memo: "Bán dịch vụ".into(),
        ..TradeInput::new(
            date!(2026 - 03 - 02),
            "KH1".into(),
            vec![TradeLine {
                description: "Lắp đặt".into(),
                amount: 1_000_000,
                vat_code: Some("10".into()),
                ..Default::default()
            }],
        )
    }
}

async fn journal_total(env: &TestEnv, from: time::Date, to: time::Date) -> i64 {
    general_journal(&env.db, from, to, BookOptions::default())
        .await
        .unwrap()
        .total_debit
}

fn why(r: &str) -> StockCancelInput {
    StockCancelInput {
        reason: r.into(),
        date: None,
    }
}

#[tokio::test]
async fn a_sale_is_unposted_kept_in_the_list_with_its_number_then_posted_again() {
    let env = env().await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let t = env
        .db
        .trade()
        .post_sale(a, &sale_input(), None)
        .await
        .unwrap();
    let vid: VoucherId = t.voucher_id.parse().unwrap();
    assert_eq!(t.status, "posted");
    let posted_total = journal_total(&env, from, to).await;
    assert_eq!(posted_total, 1_100_000);

    assert_eq!(
        env.db
            .trade()
            .unpost_trade(a, vid, &why(" "))
            .await
            .unwrap_err()
            .code,
        "reason_required"
    );
    let u = env
        .db
        .trade()
        .unpost_trade(a, vid, &why("sai đơn giá"))
        .await
        .unwrap();
    assert_eq!(
        (u.status.as_str(), u.active, u.voucher_no.as_str()),
        ("draft", false, t.voucher_no.as_str())
    );
    assert_eq!(journal_total(&env, from, to).await, 0, "ra khỏi sổ");
    let list = env
        .db
        .trade()
        .list_trades_page(a, Some("sale"), from, to, 50, 0, None, None)
        .await
        .unwrap();
    assert!(
        list.iter()
            .any(|x| x.voucher_id == t.voucher_id && x.status == "draft"),
        "ở lại danh sách"
    );
    let drafts = env
        .db
        .trade()
        .list_trades_page(a, Some("sale"), from, to, 50, 0, Some("draft"), None)
        .await
        .unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(
        env.db
            .trade()
            .unpost_trade(a, vid, &why("x"))
            .await
            .unwrap_err()
            .code,
        "invalid_transition"
    );

    let p = env.db.trade().repost_trade(a, vid).await.unwrap();
    assert_eq!(
        (p.status.as_str(), p.voucher_no.as_str()),
        ("posted", t.voucher_no.as_str())
    );
    assert_eq!(journal_total(&env, from, to).await, posted_total);
    assert_eq!(
        env.db.trade().repost_trade(a, vid).await.unwrap_err().code,
        "invalid_transition"
    );

    env.db
        .trade()
        .unpost_trade(a, vid, &why("đổi giá"))
        .await
        .unwrap();
    let mut i2 = sale_input();
    i2.lines[0].amount = 2_000_000;
    let e = env.db.trade().update_trade(a, vid, &i2).await.unwrap();
    assert_eq!(
        (e.status.as_str(), e.net_amount, e.voucher_no.as_str()),
        ("posted", 2_000_000, t.voucher_no.as_str())
    );
    assert_eq!(journal_total(&env, from, to).await, 2_200_000);

    env.db
        .trade()
        .unpost_trade(a, vid, &why("không bán nữa"))
        .await
        .unwrap();
    env.db
        .trade()
        .cancel_trade(a, vid, &why("không bán nữa"))
        .await
        .unwrap();
    let g = env.db.trade().get_trade(a, vid).await.unwrap();
    assert_eq!(g.status, "cancelled");
    let list = env
        .db
        .trade()
        .list_trades_page(a, Some("sale"), from, to, 50, 0, None, None)
        .await
        .unwrap();
    assert!(list.is_empty());
    assert_eq!(journal_total(&env, from, to).await, 0);
    let v = env.db.verify().await.unwrap();
    assert!(v.ok(), "{v:?}");
}

#[tokio::test]
async fn the_trade_list_shows_an_unposted_document_as_unposted_not_cancelled() {
    let env = env().await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    let t = env
        .db
        .trade()
        .post_sale(a, &sale_input(), None)
        .await
        .unwrap();
    let vid: VoucherId = t.voucher_id.parse().unwrap();
    let grid = |status: Option<&str>| GridQuery {
        from: Some("2026-03-01".into()),
        to: Some("2026-03-31".into()),
        status: status.map(str::to_owned),
        limit: 50,
        ..Default::default()
    };
    let p = env
        .db
        .listing()
        .trade_grid(a, "sale", &grid(None))
        .await
        .unwrap();
    assert_eq!(p.rows[0]["status"], "posted");
    assert_eq!(p.status_counts.get("posted"), Some(&1));

    env.db
        .trade()
        .unpost_trade(a, vid, &why("sai đơn giá"))
        .await
        .unwrap();
    let p = env
        .db
        .listing()
        .trade_grid(a, "sale", &grid(None))
        .await
        .unwrap();
    assert_eq!(p.rows.len(), 1, "ở lại danh sách");
    assert_eq!(p.rows[0]["status"], "draft", "bỏ ghi, không phải đã hủy");
    assert_eq!(p.status_counts.get("unposted"), Some(&1));
    assert_eq!(p.status_counts.get("cancelled"), None);
    assert_eq!((p.totals.unposted_count, p.totals.cancelled_count), (1, 0));
    let p = env
        .db
        .listing()
        .trade_grid(a, "sale", &grid(Some("unposted")))
        .await
        .unwrap();
    assert_eq!(p.rows.len(), 1);
    let p = env
        .db
        .listing()
        .trade_grid(a, "sale", &grid(Some("posted")))
        .await
        .unwrap();
    assert!(p.rows.is_empty());

    env.db.trade().repost_trade(a, vid).await.unwrap();
    let p = env
        .db
        .listing()
        .trade_grid(a, "sale", &grid(Some("posted")))
        .await
        .unwrap();
    assert_eq!(p.rows[0]["status"], "posted");
}

#[tokio::test]
async fn a_locked_period_is_corrected_with_a_reversal_voucher_in_an_open_period() {
    let env = env().await;
    let a = &env.admin;
    let supp = env.object("NCC01", "supplier").await;
    let mut l = line("6427", "331", 25_000_000);
    l.credit_object = Some(supp);
    let v = env
        .db
        .save_and_post(a, &voucher("PKT", date!(2026 - 03 - 30), vec![l]), None)
        .await
        .unwrap();
    let id = v.voucher.id;
    let input = ReversalInput {
        date: date!(2026 - 04 - 05),
        reason: "nhập trùng".into(),
    };

    assert_eq!(
        env.db
            .voucher_reversal(a, id, &input)
            .await
            .unwrap_err()
            .code,
        "reversal_period_open"
    );

    for p in env.db.catalog_ops().list_periods(a).await.unwrap() {
        if p.number <= 3 {
            env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
        }
    }
    let march = journal_total(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31)).await;
    assert_eq!(
        env.db
            .voucher_reversal(
                a,
                id,
                &ReversalInput {
                    date: input.date,
                    reason: " ".into()
                }
            )
            .await
            .unwrap_err()
            .code,
        "reason_required"
    );
    let r = env.db.voucher_reversal(a, id, &input).await.unwrap();
    assert_eq!(r.voucher.status, VoucherStatus::Posted);
    assert_eq!(r.voucher.voucher_type.as_str(), "PKT");
    assert_eq!(r.voucher.posting_date, date!(2026 - 04 - 05));
    assert_eq!(
        r.voucher.lines[0].debit_account,
        v.voucher.lines[0].credit_account
    );
    assert_eq!(
        r.voucher.lines[0].credit_account,
        v.voucher.lines[0].debit_account
    );
    assert_eq!(r.voucher.lines[0].debit_object, Some(supp));
    assert!(
        r.voucher.memo.contains(v.voucher.voucher_no.as_str()),
        "{}",
        r.voucher.memo
    );
    assert_eq!(
        r.reversal_of.as_ref().map(|x| x.voucher_no.clone()),
        Some(v.voucher.voucher_no.to_string())
    );

    let orig = env.db.get_voucher(a, id).await.unwrap();
    assert_eq!(orig.voucher.status, VoucherStatus::Posted);
    assert_eq!(
        orig.reversed_in.as_ref().map(|x| x.id.clone()),
        Some(r.voucher.id.to_string())
    );
    assert_eq!(
        journal_total(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31)).await,
        march
    );
    assert_eq!(
        journal_total(&env, date!(2026 - 04 - 01), date!(2026 - 04 - 30)).await,
        25_000_000
    );
    assert_eq!(
        env.db
            .voucher_reversal(a, id, &input)
            .await
            .unwrap_err()
            .code,
        "reversal_exists"
    );
    let again = ReversalInput {
        date: date!(2026 - 04 - 06),
        reason: "x".into(),
    };
    assert_eq!(
        env.db
            .voucher_reversal(a, r.voucher.id, &again)
            .await
            .unwrap_err()
            .code,
        "reversal_of_reversal"
    );
    let v2 = env.db.verify().await.unwrap();
    assert!(v2.ok(), "{v2:?}");
}

#[tokio::test]
async fn many_vouchers_are_copied_into_drafts_and_module_vouchers_are_skipped_with_a_reason() {
    let env = env().await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    let supp = env.object("NCC01", "supplier").await;
    let mut l = line("6427", "331", 3_000_000);
    l.credit_object = Some(supp);
    let p1 = env
        .db
        .save_and_post(
            a,
            &voucher("PKT", date!(2026 - 03 - 10), vec![l.clone()]),
            None,
        )
        .await
        .unwrap();
    let p2 = env
        .db
        .save_and_post(a, &voucher("PKT", date!(2026 - 03 - 11), vec![l]), None)
        .await
        .unwrap();
    let t = env
        .db
        .trade()
        .post_sale(a, &sale_input(), None)
        .await
        .unwrap();
    let tid: VoucherId = t.voucher_id.parse().unwrap();
    let ids = [p1.voucher.id, p2.voucher.id, tid, p1.voucher.id];
    let out = env
        .db
        .vouchers_copy_many(a, &ids, date!(2026 - 04 - 01))
        .await
        .unwrap();
    assert_eq!(out.created.len(), 2, "{out:?}");
    assert_eq!(out.skipped.len(), 1);
    assert_eq!(out.skipped[0].voucher_no, t.voucher_no);
    assert!(
        out.skipped[0].reason.contains("mua bán") || out.skipped[0].reason.contains("thuộc"),
        "{}",
        out.skipped[0].reason
    );
    for c in &out.created {
        let v = env.db.get_voucher(a, c.id.parse().unwrap()).await.unwrap();
        assert_eq!(v.voucher.status, VoucherStatus::Draft);
        assert_eq!(v.voucher.posting_date, date!(2026 - 04 - 01));
        assert_eq!(v.voucher.lines[0].amount.amount.get(), 3_000_000);
    }
    let h = env
        .db
        .voucher_history(a, out.created[0].id.parse().unwrap())
        .await
        .unwrap();
    assert!(
        h.iter().any(
            |r| r.kind == "voucher_copied" && r.detail.contains(p1.voucher.voucher_no.as_str())
        ),
        "{h:?}"
    );
    assert_eq!(
        env.db
            .vouchers_copy_many(a, &[], date!(2026 - 04 - 01))
            .await
            .unwrap_err()
            .code,
        "invalid_input"
    );
}
