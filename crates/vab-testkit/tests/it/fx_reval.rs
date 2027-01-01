use time::Date;
use time::macros::date;
use vab_app::bankacct::NewBankAccountInput;
use vab_app::fx_reval::{
    FxDocFilter, FxDocInput, FxDocView, FxExclusionInput, FxItemKey, FxPostInput, FxRateRow,
    FxRevalSettings,
};
use vab_app::input::{NewAccountInput, VoucherLineInput};
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

const AS_OF: Date = date!(2026 - 06 - 30);
const D_25250: Date = date!(2026 - 06 - 01);
const D_25200: Date = date!(2026 - 06 - 02);
const D_25300: Date = date!(2026 - 06 - 03);

async fn rate(env: &TestEnv, cur: &str, d: Date, r: &str) {
    env.db
        .catalog_ops()
        .set_exchange_rate(&env.admin, cur, d, r)
        .await
        .unwrap();
}

async fn fc(env: &TestEnv, cur: &str, ty: &str, d: Date, l: VoucherLineInput) {
    let mut v = voucher(ty, d, vec![l]);
    v.currency = Some(cur.into());
    env.db.save_and_post(&env.admin, &v, None).await.unwrap();
}

fn orig(debit: &str, credit: &str, original: i64) -> VoucherLineInput {
    VoucherLineInput {
        debit_code: Some(debit.into()),
        credit_code: Some(credit.into()),
        original: Some(original),
        ..Default::default()
    }
}

async fn banks(env: &TestEnv) {
    let parent = env.account("112").await;
    for (code, name, bank) in [("1121", "VCB", "Vietcombank"), ("1122", "BIDV", "BIDV")] {
        env.db
            .catalog_ops()
            .add_account(
                &env.admin,
                &NewAccountInput {
                    move_balance: None,
                    code: code.into(),
                    name: name.into(),
                    parent,
                    policy_note: String::new(),
                },
            )
            .await
            .unwrap();
        env.db
            .bank_accounts()
            .add_bank_account(
                &env.admin,
                &NewBankAccountInput {
                    code: name.into(),
                    bank_name: bank.into(),
                    branch: String::new(),
                    number: format!("00{code}"),
                    holder: "CÔNG TY".into(),
                    gl_account: code.into(),
                    note: String::new(),
                },
            )
            .await
            .unwrap();
    }
}

async fn golden() -> TestEnv {
    let env = env().await;
    banks(&env).await;
    rate(&env, "USD", D_25250, "25250").await;
    rate(&env, "USD", D_25200, "25200").await;
    rate(&env, "USD", D_25300, "25300").await;
    rate(&env, "JPY", D_25250, "167").await;
    let kh = env.object("KH-US", "customer").await;
    let jp = env.object("NCC-JP", "supplier").await;
    let us = env.object("NCC-US", "supplier").await;
    fc(&env, "USD", "BC", D_25250, orig("1121", "711", 5_000_000)).await;
    fc(&env, "USD", "BC", D_25200, orig("1122", "711", 1_000_000)).await;
    let mut sale = orig("131", "711", 2_000_000);
    sale.debit_object = Some(kh);
    fc(&env, "USD", "PKT", D_25300, sale).await;
    let mut buy = orig("6428", "331", 3_000_000);
    buy.credit_object = Some(jp);
    fc(&env, "JPY", "PKT", D_25250, buy).await;
    fc(&env, "USD", "PKT", D_25250, orig("6428", "3411", 3_000_000)).await;
    let mut adv = orig("331", "711", 500_000);
    adv.debit_object = Some(us);
    fc(&env, "USD", "PKT", D_25200, adv).await;
    rate(&env, "USD", AS_OF, "25500").await;
    rate(&env, "JPY", AS_OF, "170.25").await;
    env
}

fn bank_rate(account: &str, r: &str) -> FxRateRow {
    FxRateRow {
        currency: "USD".into(),
        account_code: Some(account.into()),
        picked: true,
        manual: true,
        kind: "avg".into(),
        rate: Some(r.into()),
        source: "Nhập tay".into(),
        ..Default::default()
    }
}

fn input(d: Date, rates: Vec<FxRateRow>) -> FxDocInput {
    FxDocInput {
        reval_date: d.to_string(),
        rates,
        ..Default::default()
    }
}

fn golden_input() -> FxDocInput {
    input(
        AS_OF,
        vec![bank_rate("1121", "25480"), bank_rate("1122", "25470")],
    )
}

fn key(account: &str, object: Option<&str>, cur: &str) -> FxItemKey {
    FxItemKey {
        account_code: account.into(),
        object_code: object.map(Into::into),
        currency: cur.into(),
    }
}

async fn create(env: &TestEnv, i: &FxDocInput) -> FxDocView {
    env.db.fx_reval().create_doc(&env.admin, i).await.unwrap()
}

fn post_input(d: &FxDocView) -> FxPostInput {
    FxPostInput {
        version: d.version,
        plan_hash: d.plan.plan_hash.clone(),
    }
}

async fn post(env: &TestEnv, d: &FxDocView) -> FxDocView {
    env.db
        .fx_reval()
        .post_doc(&env.admin, &d.id, &post_input(d))
        .await
        .unwrap()
}

async fn post_err(env: &TestEnv, d: &FxDocView) -> String {
    env.db
        .fx_reval()
        .post_doc(&env.admin, &d.id, &post_input(d))
        .await
        .unwrap_err()
        .code
        .to_string()
}

fn diff(d: &FxDocView, account: &str, cur: &str) -> i64 {
    d.plan
        .lines
        .iter()
        .find(|l| l.account_code == account && l.currency == cur)
        .unwrap_or_else(|| panic!("{account} {cur}"))
        .diff
}

async fn net(env: &TestEnv, code: &str) -> i64 {
    env.nets().await.get(code).copied().unwrap_or(0)
}

async fn net_all(env: &TestEnv, code: &str) -> i64 {
    env.nets()
        .await
        .iter()
        .filter(|(k, _)| k.starts_with(code))
        .map(|(_, v)| v)
        .sum()
}

async fn state(env: &TestEnv, d: Date) -> String {
    env.db.fx_reval().state(&env.admin, d).await.unwrap().state
}

#[tokio::test]
async fn t01_missing_rate_is_not_reported_as_done() {
    let env = env().await;
    rate(&env, "USD", D_25250, "25250").await;
    fc(&env, "USD", "BC", D_25250, orig("112", "711", 10_000)).await;
    assert_eq!(state(&env, AS_OF).await, "need_rate");
    let d = create(&env, &input(AS_OF, vec![])).await;
    assert!(!d.plan.can_post);
    assert_eq!(d.plan.block_reason.as_deref(), Some("need_rate"));
    assert_eq!(post_err(&env, &d).await, "fx_rate_missing");
}

#[tokio::test]
async fn t02_t03_t07_golden_example_nets_into_515() {
    let env = golden().await;
    assert_eq!(state(&env, AS_OF).await, "pending");
    let d = create(&env, &golden_input()).await;
    assert_eq!(d.status, "draft");
    assert!(d.doc_no.starts_with("DG"), "{}", d.doc_no);
    assert_eq!(diff(&d, "1121", "USD"), 11_500_000);
    assert_eq!(diff(&d, "1122", "USD"), 2_700_000);
    assert_eq!(diff(&d, "131", "USD"), 4_000_000);
    assert_eq!(diff(&d, "331", "JPY"), -9_750_000);
    assert_eq!(diff(&d, "3411", "USD"), -7_500_000);
    let adv = d
        .plan
        .lines
        .iter()
        .find(|l| l.account_code == "331" && l.currency == "USD")
        .unwrap();
    assert_eq!(adv.handling, "advance");
    assert!(!adv.selectable);
    assert_eq!(
        (d.plan.totals.gain, d.plan.totals.loss),
        (18_200_000, 17_250_000)
    );
    let before = env.nets().await;
    let posted = post(&env, &d).await;
    assert_eq!(posted.status, "posted");
    assert!(posted.entry_no.is_some());
    assert_eq!(
        net(&env, "515").await - before.get("515").copied().unwrap_or(0),
        -950_000
    );
    assert_eq!(net_all(&env, "635").await, 0);
    assert_eq!(net(&env, "413").await, 0);
    assert_eq!(state(&env, AS_OF).await, "done");
    let again = create(&env, &golden_input()).await;
    assert_eq!(again.plan.block_reason.as_deref(), Some("nothing_to_do"));
    assert_eq!(post_err(&env, &again).await, "nothing_to_do");
    let e = env
        .db
        .fx_reval()
        .update_doc(&env.admin, &posted.id, &golden_input())
        .await
        .unwrap_err();
    assert_eq!(e.code, "fx_doc_posted");
    let e = env
        .db
        .fx_reval()
        .delete_doc(&env.admin, &posted.id)
        .await
        .unwrap_err();
    assert_eq!(e.code, "fx_doc_posted");
    env.verify_clean().await;
}

#[tokio::test]
async fn t03_direct_mode_books_gross_and_gives_the_same_profit() {
    let env = golden().await;
    env.db
        .fx_reval()
        .save_reval_settings(
            &env.admin,
            &FxRevalSettings {
                mode: "direct".into(),
            },
        )
        .await
        .unwrap();
    let before = env.nets().await;
    let d = create(&env, &golden_input()).await;
    assert_eq!(d.plan.mode, "direct");
    post(&env, &d).await;
    assert_eq!(
        net(&env, "515").await - before.get("515").copied().unwrap_or(0),
        -18_200_000
    );
    assert_eq!(net_all(&env, "635").await, 17_250_000);
}

#[tokio::test]
async fn t04_equal_gain_and_loss_leave_515_and_635_alone() {
    let env = env().await;
    rate(&env, "USD", D_25250, "25000").await;
    let supp = env.object("NCC-US", "supplier").await;
    fc(&env, "USD", "BC", D_25250, orig("112", "711", 10_000)).await;
    let mut buy = orig("156", "331", 10_000);
    buy.credit_object = Some(supp);
    fc(&env, "USD", "PKT", D_25250, buy).await;
    rate(&env, "USD", AS_OF, "25500").await;
    let d = create(&env, &input(AS_OF, vec![])).await;
    assert_eq!(
        (d.plan.totals.gain, d.plan.totals.loss, d.plan.totals.net),
        (50_000, 50_000, 0)
    );
    let posted = post(&env, &d).await;
    assert!(
        posted
            .entry_lines
            .iter()
            .all(|l| !l.account_code.starts_with("515") && !l.account_code.starts_with("635"))
    );
    assert_eq!(net(&env, "112").await, 100 * 25_500);
    env.verify_clean().await;
}

#[tokio::test]
async fn t08_t10_plan_changed_and_later_changes_are_detected() {
    let env = golden().await;
    let d = create(&env, &golden_input()).await;
    fc(&env, "USD", "BC", D_25300, orig("1121", "711", 10_000)).await;
    assert_eq!(post_err(&env, &d).await, "fx_plan_changed");
    let d = env.db.fx_reval().get_doc(&env.admin, &d.id).await.unwrap();
    let posted = post(&env, &d).await;
    assert!(!posted.changed_after);
    fc(
        &env,
        "USD",
        "BC",
        date!(2026 - 06 - 03),
        orig("1121", "711", 10_000),
    )
    .await;
    assert_eq!(state(&env, AS_OF).await, "changed");
    let view = env
        .db
        .fx_reval()
        .get_doc(&env.admin, &posted.id)
        .await
        .unwrap();
    assert!(view.changed_after);
    let more = create(&env, &golden_input()).await;
    assert!(more.plan.totals.gain > 0);
    post(&env, &more).await;
    assert_eq!(state(&env, AS_OF).await, "done");
    env.verify_clean().await;
}

#[tokio::test]
async fn t11_t27_a_later_posted_run_blocks_only_the_same_items() {
    let env = golden().await;
    rate(&env, "USD", date!(2026 - 12 - 31), "25600").await;
    rate(&env, "JPY", date!(2026 - 12 - 31), "171").await;
    let late = create(&env, &input(date!(2026 - 12 - 31), vec![])).await;
    post(&env, &late).await;
    let early = create(&env, &golden_input()).await;
    assert!(!early.plan.lines.is_empty(), "vẫn xem được số tại 30/6");
    let blocked = post_err(&env, &early).await;
    assert!(
        blocked == "not_latest_run" || blocked == "nothing_to_do",
        "{blocked}"
    );
}

async fn statements(ledger: &impl vab_app::ledger_read::LedgerRead) -> Vec<StatementResult> {
    let cat = Catalog::tt99().unwrap();
    let mut out = Vec::new();
    for code in ["B01", "B02", "B03"] {
        out.push(
            run_statement(ledger, &cat, code, date!(2026 - 01 - 01), AS_OF)
                .await
                .unwrap(),
        );
    }
    out
}

fn values(r: &StatementResult) -> Vec<(String, Vec<i64>)> {
    r.rows
        .iter()
        .map(|x| (x.code.clone(), x.values.clone()))
        .collect()
}

#[tokio::test]
async fn t12_t13_trial_report_equals_the_real_posting_and_writes_nothing() {
    let env = golden().await;
    let d = create(&env, &golden_input()).await;
    let entries = env.totals().await;
    env.db
        .catalog_ops()
        .lock_to_date(&env.admin, AS_OF, "khóa để thử")
        .await
        .unwrap();
    let (snap, trial) = env.db.fx_trial_snapshot(&env.admin, &d.id).await.unwrap();
    assert_eq!(trial.doc_no, d.doc_no);
    let tried = statements(&snap).await;
    drop(snap);
    assert_eq!(env.totals().await, entries, "không ghi gì vào sổ");
    let books = statements(&env.db).await;
    assert_ne!(
        values(&tried[0]),
        values(&books[0]),
        "số thử khác số trên sổ"
    );
    assert!(tried[0].checks.iter().all(|c| c.ok), "B01 cân");
    let locked = env.db.fx_reval().get_doc(&env.admin, &d.id).await.unwrap();
    assert_eq!(locked.plan.block_reason.as_deref(), Some("period_locked"));
    env.db
        .catalog_ops()
        .unlock_to_date(&env.admin, date!(2026 - 01 - 01), "mở lại để ghi")
        .await
        .unwrap();
    let d = env.db.fx_reval().get_doc(&env.admin, &d.id).await.unwrap();
    post(&env, &d).await;
    let real = statements(&env.db).await;
    for (t, r) in tried.iter().zip(&real) {
        assert_eq!(values(t), values(r), "{}", r.code);
    }
}

#[tokio::test]
async fn t15_t25_unpost_edit_post_keeps_the_number_and_history() {
    let env = golden().await;
    let before = env.nets().await;
    let d = create(&env, &golden_input()).await;
    let posted = post(&env, &d).await;
    let back = env
        .db
        .fx_reval()
        .unpost_doc(&env.admin, &posted.id, "sửa tỷ giá")
        .await
        .unwrap();
    assert_eq!(back.status, "unposted");
    for code in ["1121", "1122", "131", "331", "3411", "515", "635", "413"] {
        assert_eq!(
            net(&env, code).await,
            before.get(code).copied().unwrap_or(0),
            "{code}"
        );
    }
    let mut i = golden_input();
    i.version = Some(back.version);
    i.rates = vec![bank_rate("1121", "25490")];
    let edited = env
        .db
        .fx_reval()
        .update_doc(&env.admin, &back.id, &i)
        .await
        .unwrap();
    let again = post(&env, &edited).await;
    assert_eq!(again.doc_no, d.doc_no);
    assert_eq!(
        again
            .history
            .iter()
            .filter(|h| h.action == "posted")
            .count(),
        2
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn t16_t28_preparer_drafts_and_chief_accountant_posts() {
    let env = golden().await;
    let clerk = env.user("tonghop", &["KTTH"], false).await;
    let chief = env.user("truong", &["KTT"], false).await;
    let d = env
        .db
        .fx_reval()
        .create_doc(&clerk, &golden_input())
        .await
        .unwrap();
    let e = env
        .db
        .fx_reval()
        .post_doc(&clerk, &d.id, &post_input(&d))
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
    let d = env.db.fx_reval().get_doc(&chief, &d.id).await.unwrap();
    let posted = env
        .db
        .fx_reval()
        .post_doc(&chief, &d.id, &post_input(&d))
        .await
        .unwrap();
    assert_eq!(posted.status, "posted");
}

#[tokio::test]
async fn t18_old_revaluation_entries_are_listed_and_left_as_they_are() {
    let env = golden().await;
    env.db
        .closing_ops()
        .fx_revaluation_post_413(&env.admin, AS_OF)
        .await
        .unwrap();
    let before = env.nets().await;
    let list = env
        .db
        .fx_reval()
        .list_docs(&env.admin, &FxDocFilter::default())
        .await
        .unwrap();
    assert_eq!(list.posted, 1);
    assert_eq!(env.nets().await, before);
    assert_eq!(state(&env, AS_OF).await, "done");
}

#[tokio::test]
async fn t19_excluded_part_of_a_receivable_keeps_its_value() {
    let env = env().await;
    rate(&env, "USD", D_25300, "25300").await;
    let kh = env.object("KH-US", "customer").await;
    let mut sale = orig("131", "711", 1_000_000);
    sale.debit_object = Some(kh);
    fc(&env, "USD", "PKT", D_25300, sale).await;
    rate(&env, "USD", AS_OF, "25500").await;
    env.db
        .fx_reval()
        .add_exclusion(
            &env.admin,
            &FxExclusionInput {
                account_code: "131".into(),
                object_code: Some("KH-US".into()),
                currency: "USD".into(),
                fc_excluded: 400_000,
                conv_kept: None,
                from_date: "2026-06-03".into(),
                to_date: None,
                reason: "khách đã cam kết trả bằng đồng".into(),
            },
        )
        .await
        .unwrap();
    let d = create(&env, &input(AS_OF, vec![])).await;
    assert_eq!(diff(&d, "131", "USD"), 1_200_000);
    post(&env, &d).await;
    assert_eq!(net(&env, "131").await, 254_200_000);
}

#[tokio::test]
async fn t20_t21_skipping_needs_a_reason_and_leaves_the_state_partial() {
    let env = golden().await;
    let mut i = golden_input();
    i.skips = vec![key("131", Some("KH-US"), "USD")];
    let d = create(&env, &i).await;
    assert_eq!(
        (d.plan.totals.gain, d.plan.totals.loss),
        (14_200_000, 17_250_000)
    );
    assert_eq!(post_err(&env, &d).await, "fx_skip_reason_required");
    i.skip_reason = "chờ đối chiếu công nợ".into();
    i.version = Some(d.version);
    let d = env
        .db
        .fx_reval()
        .update_doc(&env.admin, &d.id, &i)
        .await
        .unwrap();
    let posted = post(&env, &d).await;
    assert_eq!(state(&env, AS_OF).await, "partial");
    let line = posted
        .plan
        .lines
        .iter()
        .find(|l| l.account_code == "131")
        .unwrap();
    assert!(!line.selected);
    assert_eq!(line.skipped_diff, 4_000_000);
}

#[tokio::test]
async fn t22_unpicked_bank_rate_falls_back_to_the_common_rate() {
    let env = golden().await;
    let mut off = bank_rate("1121", "25480");
    off.picked = false;
    let d = create(&env, &input(AS_OF, vec![off, bank_rate("1122", "25470")])).await;
    assert_eq!(diff(&d, "1121", "USD"), 12_500_000);
}

#[tokio::test]
async fn t05_a_customer_advance_is_left_out_while_other_debts_are_revalued() {
    let env = env().await;
    rate(&env, "USD", D_25300, "25300").await;
    let debtor = env.object("KH-NO", "customer").await;
    let payer = env.object("KH-UT", "customer").await;
    let mut sale = orig("131", "711", 1_000_000);
    sale.debit_object = Some(debtor);
    fc(&env, "USD", "PKT", D_25300, sale).await;
    let mut prepaid = orig("112", "131", 200_000);
    prepaid.credit_object = Some(payer);
    fc(&env, "USD", "BC", D_25300, prepaid).await;
    rate(&env, "USD", AS_OF, "25500").await;
    let d = create(&env, &input(AS_OF, vec![])).await;
    let of = |code: &str| {
        d.plan
            .lines
            .iter()
            .find(|l| l.object_code.as_deref() == Some(code))
            .unwrap()
    };
    assert_eq!(
        (of("KH-NO").diff, of("KH-NO").selectable),
        (2_000_000, true)
    );
    assert_eq!(of("KH-UT").handling, "advance");
    assert!(!of("KH-UT").selectable);
}

#[tokio::test]
async fn t27_an_earlier_run_can_be_undone_when_the_later_one_has_other_items() {
    let env = golden().await;
    let may = date!(2026 - 05 - 31);
    rate(&env, "USD", may, "25100").await;
    rate(&env, "JPY", may, "168").await;
    rate(&env, "USD", date!(2026 - 05 - 04), "25000").await;
    rate(&env, "JPY", date!(2026 - 05 - 04), "166").await;
    fc(
        &env,
        "USD",
        "BC",
        date!(2026 - 05 - 04),
        orig("1121", "711", 10_000),
    )
    .await;
    let jp = env.object("NCC-JP2", "supplier").await;
    let mut buy = orig("6428", "331", 10_000);
    buy.credit_object = Some(jp);
    fc(&env, "JPY", "PKT", date!(2026 - 05 - 04), buy).await;
    let mut i = input(may, vec![]);
    i.skips = vec![key("331", Some("NCC-JP2"), "JPY")];
    i.skip_reason = "JPY đánh giá sau".into();
    let first = create(&env, &i).await;
    let first = post(&env, &first).await;
    let all = env
        .db
        .fx_reval()
        .plan(&env.admin, &golden_input())
        .await
        .unwrap();
    let mut j = golden_input();
    j.skips = all
        .lines
        .iter()
        .filter(|l| l.selectable && l.currency != "JPY")
        .map(|l| key(&l.account_code, l.object_code.as_deref(), &l.currency))
        .collect();
    j.skip_reason = "chỉ đánh giá JPY".into();
    let second = create(&env, &j).await;
    post(&env, &second).await;
    let back = env
        .db
        .fx_reval()
        .unpost_doc(&env.admin, &first.id, "làm lại")
        .await
        .unwrap();
    assert_eq!(back.status, "unposted");
    env.verify_clean().await;
}

#[tokio::test]
async fn t09_t26_a_posted_run_cannot_be_posted_edited_or_deleted_again() {
    let env = golden().await;
    let d = create(&env, &golden_input()).await;
    let posted = post(&env, &d).await;
    let before = env.nets().await;
    assert_eq!(post_err(&env, &posted).await, "nothing_to_do");
    let mut i = golden_input();
    i.version = Some(posted.version);
    let r = env.db.fx_reval();
    let e = r.update_doc(&env.admin, &posted.id, &i).await.unwrap_err();
    assert_eq!(e.code.to_string(), "fx_doc_posted");
    let e = r.delete_doc(&env.admin, &posted.id).await.unwrap_err();
    assert_eq!(e.code.to_string(), "fx_doc_posted");
    let again = create(&env, &golden_input()).await;
    assert_eq!(post_err(&env, &again).await, "nothing_to_do");
    assert_eq!(env.nets().await, before);
    env.verify_clean().await;
}

#[tokio::test]
async fn t23_a_new_item_arrives_selected_and_skipped_ones_stay_skipped() {
    let env = golden().await;
    let mut i = golden_input();
    i.skips = vec![
        key("131", Some("KH-US"), "USD"),
        key("331", Some("NCC-JP"), "JPY"),
    ];
    let first = env.db.fx_reval().plan(&env.admin, &i).await.unwrap();
    let other = env.object("KH-AU", "customer").await;
    let mut sale = orig("131", "711", 100_000);
    sale.debit_object = Some(other);
    fc(&env, "USD", "PKT", D_25300, sale).await;
    let next = env.db.fx_reval().plan(&env.admin, &i).await.unwrap();
    assert_eq!(next.lines.len(), first.lines.len() + 1);
    let selected = |object: &str| {
        next.lines
            .iter()
            .find(|l| l.object_code.as_deref() == Some(object))
            .unwrap()
            .selected
    };
    assert!(selected("KH-AU"));
    assert!(!selected("KH-US"));
    assert!(!selected("NCC-JP"));
}

#[tokio::test]
async fn upgrading_grants_the_revaluation_rights_by_closing_rights() {
    use vab_domain::permission::Action;
    let dir = std::env::temp_dir().join(format!("vab-fx-grant-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("thu.vab");
    let old = vab_store_sqlite::Db::create_file_at_version(&path, 72)
        .await
        .unwrap();
    let closing = i64::from((Action::USE | Action::CREATE | Action::EDIT).bits());
    {
        let mut c = old.write_conn().await.unwrap();
        for (code, actions) in [("KTT", Some(closing)), ("KTTH", None), ("THUQUY", None)] {
            let id = uuid::Uuid::now_v7().as_bytes().to_vec();
            sqlx::query("INSERT INTO role (id, code, name) VALUES (?1, ?2, ?2)")
                .bind(&id)
                .bind(code)
                .execute(&mut *c)
                .await
                .unwrap();
            if let Some(a) = actions {
                sqlx::query("INSERT INTO role_grant (role_id, function, actions) VALUES (?1, 'period_closing', ?2)")
                    .bind(&id)
                    .bind(a)
                    .execute(&mut *c)
                    .await
                    .unwrap();
            }
        }
    }
    old.close().await;

    let db = vab_store_sqlite::Db::open_file(&path)
        .await
        .expect("migrates");
    let got: Vec<(String, i64)> = {
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_as(
            "SELECT r.code, g.actions FROM role r JOIN role_grant g ON g.role_id = r.id \
             WHERE g.function = 'fx_revaluation' ORDER BY r.code",
        )
        .fetch_all(&mut *c)
        .await
        .unwrap()
    };
    let write = Action::USE | Action::CREATE | Action::EDIT | Action::DELETE | Action::PRINT;
    let all = write | Action::POST | Action::UNPOST;
    assert_eq!(
        got,
        vec![
            ("KTT".to_string(), i64::from(all.bits())),
            ("KTTH".to_string(), i64::from(write.bits())),
        ]
    );
    db.close().await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_rate_differing_from_a_posted_run_of_the_day_is_reported() {
    let env = golden().await;
    let mut i = golden_input();
    i.skips = vec![key("131", Some("KH-US"), "USD")];
    i.skip_reason = "Chờ đối chiếu".into();
    let d = env.db.fx_reval().create_doc(&env.admin, &i).await.unwrap();
    assert!(d.plan.rate_conflicts.is_empty());
    let posted = env
        .db
        .fx_reval()
        .post_doc(&env.admin, &d.id, &post_input(&d))
        .await
        .unwrap();

    let same = input(
        AS_OF,
        vec![bank_rate("1121", "25480.0"), bank_rate("1122", "25470")],
    );
    let p = env.db.fx_reval().plan(&env.admin, &same).await.unwrap();
    assert!(p.rate_conflicts.is_empty(), "{:?}", p.rate_conflicts);

    let other = input(
        AS_OF,
        vec![bank_rate("1121", "25490"), bank_rate("1122", "25470")],
    );
    let p = env.db.fx_reval().plan(&env.admin, &other).await.unwrap();
    let got: Vec<_> = p
        .rate_conflicts
        .iter()
        .map(|c| {
            (
                c.currency.as_str(),
                c.account_code.as_deref(),
                c.rate.as_str(),
                c.doc_no.as_str(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![("USD", Some("1121"), "25480", posted.doc_no.as_str())]
    );
}
