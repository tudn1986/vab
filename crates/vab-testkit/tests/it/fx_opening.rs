use sqlx::Row as _;
use time::Date;
use time::macros::date;
use vab_app::input::{OpeningLineInput, VoucherInput, VoucherLineInput};
use vab_app::policy::PolicyInput;
use vab_domain::ObjectId;
use vab_testkit::*;

const K: i64 = 100_000;
const D1: Date = date!(2026 - 02 - 01);
const END: Date = date!(2026 - 12 - 31);

async fn book(rates: &[(Date, &str)]) -> TestEnv {
    let env = env().await;
    for (d, r) in rates {
        env.db
            .catalog_ops()
            .set_exchange_rate(&env.admin, "USD", *d, r)
            .await
            .unwrap();
    }
    env
}

async fn fx(
    env: &TestEnv,
    code: &str,
    side: &str,
    cents: i64,
    rate: i64,
    obj: Option<ObjectId>,
) -> OpeningLineInput {
    OpeningLineInput {
        account: env.account(code).await,
        side: side.into(),
        amount: cents / 100 * rate,
        object_id: obj,
        currency: Some("USD".into()),
        original: Some(cents),
        rate: Some(rate.to_string()),
    }
}

async fn vnd(
    env: &TestEnv,
    code: &str,
    side: &str,
    amount: i64,
    obj: Option<ObjectId>,
) -> OpeningLineInput {
    OpeningLineInput {
        account: env.account(code).await,
        side: side.into(),
        amount,
        object_id: obj,
        currency: None,
        original: None,
        rate: None,
    }
}

async fn open(env: &TestEnv, mut lines: Vec<OpeningLineInput>) -> Result<(), vab_app::AppError> {
    let net: i64 = lines
        .iter()
        .map(|l| {
            if l.side == "debit" {
                l.amount
            } else {
                -l.amount
            }
        })
        .sum();
    if net != 0 {
        let (code, side) = if net > 0 {
            ("4118", "credit")
        } else {
            ("242", "debit")
        };
        lines.push(vnd(env, code, side, net.abs(), None).await);
    }
    env.db
        .closing_ops()
        .set_opening(&env.admin, &lines)
        .await
        .map(|_| ())
}

fn line_vnd(debit: &str, credit: &str, amount: i64) -> VoucherLineInput {
    line(debit, credit, amount)
}

fn usd(debit: &str, credit: &str, cents: i64) -> VoucherLineInput {
    VoucherLineInput {
        debit_code: Some(debit.into()),
        credit_code: Some(credit.into()),
        original: Some(cents),
        ..Default::default()
    }
}

fn foreign(ty: &str, d: Date, rate: i64, lines: Vec<VoucherLineInput>) -> VoucherInput {
    let mut v = voucher(ty, d, lines);
    v.currency = Some("USD".into());
    v.exchange_rate = Some(rate.to_string());
    v.rate_reason = "tỷ giá thực tế".into();
    v
}

async fn post(
    env: &TestEnv,
    v: &VoucherInput,
) -> Result<vab_app::ports::VoucherView, vab_app::AppError> {
    env.db.save_and_post(&env.admin, v, None).await
}

fn debit_obj(mut l: VoucherLineInput, o: ObjectId) -> VoucherLineInput {
    l.debit_object = Some(o);
    l
}

fn credit_obj(mut l: VoucherLineInput, o: ObjectId) -> VoucherLineInput {
    l.credit_object = Some(o);
    l
}

async fn both(env: &TestEnv, code: &str) -> (i64, i64) {
    let mut c = env.db.write_conn().await.unwrap();
    sqlx::query_as(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0), \
         COALESCE(SUM(CASE l.side WHEN 'D' THEN l.fc_original ELSE -l.fc_original END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND a.code = ?1",
    )
    .bind(code)
    .fetch_one(&mut *c)
    .await
    .unwrap()
}

async fn nets(env: &TestEnv) -> (i64, i64) {
    let n = env.nets().await;
    let gain = -n.get("515").copied().unwrap_or(0);
    let loss = n
        .iter()
        .filter(|(c, _)| c.starts_with("635"))
        .map(|(_, v)| *v)
        .sum();
    (gain, loss)
}

async fn policy(env: &TestEnv, mode: &str) {
    env.db
        .policy()
        .set_policy(
            &env.admin,
            "fx_original_missing",
            &PolicyInput {
                mode: mode.into(),
                value: None,
                reason: None,
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn nt_01_a_dong_only_voucher_cannot_reduce_a_foreign_debt() {
    let env = book(&[(date!(2026 - 01 - 01), "25400"), (END, "26000")]).await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![fx(&env, "131", "debit", 10 * K, 25_400, Some(kh)).await],
    )
    .await
    .unwrap();
    let receipt = voucher(
        "BC",
        D1,
        vec![credit_obj(line_vnd("112", "131", 254_000_000), kh)],
    );
    let e = post(&env, &receipt).await.unwrap_err();
    assert_eq!(
        (e.code, e.http_status()),
        ("fx_original_required", 422),
        "{}",
        e.message_vi
    );
    assert!(e.message_vi.contains("10000 USD"), "{}", e.message_vi);
    assert_eq!(both(&env, "131").await, (254_000_000, 1_000_000));
    policy(&env, "allow").await;
    let done = post(&env, &receipt).await.unwrap();
    assert!(
        done.warnings
            .iter()
            .any(|w| w.code == "fx_original_missing")
    );
    let sql = include_str!("../../../../scripts/sql/kiem-tra-cong-no-ngoai-te.sql");
    let found: Vec<Vec<String>> = {
        let mut c = env.db.write_conn().await.unwrap();
        let mut found = Vec::new();
        for q in sql.split(';').filter(|q| q.contains("SELECT")) {
            let rows = sqlx::query(sqlx::AssertSqlSafe(q.to_owned()))
                .fetch_all(&mut *c)
                .await
                .unwrap();
            found.push(
                rows.iter()
                    .map(|r| r.get::<String, _>("doi_tuong"))
                    .collect(),
            );
        }
        found
    };
    let kh1 = vec!["KH1".to_owned()];
    assert_eq!(found, vec![kh1.clone(), kh1, vec![], vec![]]);
}

#[tokio::test]
async fn nt_01_the_dong_part_of_a_mixed_debt_is_still_paid_in_dong() {
    let env = book(&[(date!(2026 - 01 - 01), "25400")]).await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![
            fx(&env, "131", "debit", 10 * K, 25_400, Some(kh)).await,
            vnd(&env, "131", "debit", 5_000_000, Some(kh)).await,
        ],
    )
    .await
    .unwrap();
    let pay = |a| voucher("BC", D1, vec![credit_obj(line_vnd("112", "131", a), kh)]);
    assert_eq!(
        post(&env, &pay(6_000_000)).await.unwrap_err().code,
        "fx_original_required"
    );
    post(&env, &pay(5_000_000)).await.unwrap();
    env.verify_clean().await;
}

#[tokio::test]
async fn nt_01_a_foreign_loan_is_not_repaid_by_a_dong_voucher() {
    let env = book(&[(date!(2026 - 01 - 01), "25400")]).await;
    let nh = env.object("NH1", "supplier").await;
    open(
        &env,
        vec![fx(&env, "3411", "credit", 100 * K, 25_400, Some(nh)).await],
    )
    .await
    .unwrap();
    let pay = voucher(
        "BN",
        D1,
        vec![debit_obj(line_vnd("3411", "112", 1_285_000_000), nh)],
    );
    assert_eq!(
        post(&env, &pay).await.unwrap_err().code,
        "fx_original_required"
    );
}

#[tokio::test]
async fn nt_02_loan_and_other_debt_accounts_take_a_foreign_opening_balance() {
    let env = book(&[(date!(2026 - 01 - 01), "25400")]).await;
    let o = env.object("DT1", "supplier").await;
    for code in [
        "3411", "3412", "1283", "1281", "1388", "3388", "244", "344", "1368", "3368",
    ] {
        let side = if code.starts_with('3') {
            "credit"
        } else {
            "debit"
        };
        let line = fx(&env, code, side, 100 * K, 25_400, Some(o)).await;
        let r = open(&env, vec![line]).await;
        assert!(
            r.is_ok(),
            "{code}: {:?}",
            r.err().map(|e| (e.code, e.message_vi))
        );
    }
}

#[tokio::test]
async fn nt_02_tracking_can_be_switched_on_for_an_account_that_has_dong_lines() {
    let env = env().await;
    post(
        &env,
        &voucher("PKT", D1, vec![line_vnd("2288", "4118", 1_000_000)]),
    )
    .await
    .unwrap();
    let id = env.account("2288").await;
    let acct = env
        .db
        .catalog_ops()
        .list_accounts(&env.admin)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.id == id)
        .unwrap();
    let input = vab_app::input::UpdateAccountInput {
        name: acct.name.clone(),
        nature: acct.nature.as_str().into(),
        is_contra: acct.is_contra,
        object_kind: acct.object_kind.map(|k| k.as_str().into()),
        track_fx: true,
        dim_required: Vec::new(),
    };
    env.db
        .catalog_ops()
        .update_account(&env.admin, id, &input)
        .await
        .unwrap();
}

#[tokio::test]
async fn nt_03_advances_keep_their_own_rate_when_goods_move() {
    let env = book(&[(date!(2026 - 01 - 01), "25000"), (D1, "25500")]).await;
    let kh = env.object("KH1", "customer").await;
    let ncc = env.object("NCC1", "supplier").await;
    let early = date!(2026 - 01 - 10);
    post(
        &env,
        &foreign(
            "BC",
            early,
            25_000,
            vec![credit_obj(usd("112", "131", 3 * K), kh)],
        ),
    )
    .await
    .unwrap();
    post(
        &env,
        &foreign(
            "BN",
            early,
            25_000,
            vec![debit_obj(usd("331", "112", 2 * K), ncc)],
        ),
    )
    .await
    .unwrap();
    post(
        &env,
        &foreign(
            "PKT",
            D1,
            25_500,
            vec![debit_obj(usd("131", "511", 3 * K), kh)],
        ),
    )
    .await
    .unwrap();
    post(
        &env,
        &foreign(
            "PKT",
            D1,
            25_500,
            vec![credit_obj(usd("156", "331", 2 * K), ncc)],
        ),
    )
    .await
    .unwrap();
    let n = env.nets().await;
    assert_eq!((n["511"], n["156"]), (-75_000_000, 50_000_000));
    assert_eq!(nets(&env).await, (0, 0));
    assert_eq!(both(&env, "131").await, (0, 0));
    assert_eq!(both(&env, "331").await, (0, 0));
    env.verify_clean().await;
}

#[tokio::test]
async fn nt_03_a_sale_larger_than_the_advance_splits_and_prices_the_rest_at_the_voucher_rate() {
    let env = book(&[(date!(2026 - 01 - 01), "25000"), (D1, "25500")]).await;
    let kh = env.object("KH1", "customer").await;
    post(
        &env,
        &foreign(
            "BC",
            date!(2026 - 01 - 10),
            25_000,
            vec![credit_obj(usd("112", "131", 3 * K), kh)],
        ),
    )
    .await
    .unwrap();
    let sale = foreign(
        "PKT",
        D1,
        25_500,
        vec![
            debit_obj(usd("131", "511", 10 * K), kh),
            debit_obj(usd("131", "33311", K), kh),
        ],
    );
    post(&env, &sale).await.unwrap();
    let n = env.nets().await;
    assert_eq!((n["511"], n["33311"]), (-253_500_000, -25_500_000));
    assert_eq!(both(&env, "131").await, (204_000_000, 8 * K));
    assert_eq!(nets(&env).await, (0, 0));
    env.verify_clean().await;
}

#[tokio::test]
async fn nt_03_a_draft_is_refused_when_its_advance_was_used_meanwhile() {
    let env = book(&[(date!(2026 - 01 - 01), "25000"), (D1, "25500")]).await;
    let kh = env.object("KH1", "customer").await;
    post(
        &env,
        &foreign(
            "BC",
            date!(2026 - 01 - 10),
            25_000,
            vec![credit_obj(usd("112", "131", 3 * K), kh)],
        ),
    )
    .await
    .unwrap();
    let sale = foreign(
        "PKT",
        D1,
        25_500,
        vec![debit_obj(usd("131", "511", 3 * K), kh)],
    );
    let draft = env
        .db
        .save_voucher(&env.admin, None, &sale, None)
        .await
        .unwrap();
    assert_eq!(draft.voucher.lines[0].amount.amount.get(), 75_000_000);
    assert!(
        draft.voucher.lines[0]
            .amount
            .foreign
            .as_ref()
            .unwrap()
            .advance
    );
    post(&env, &sale).await.unwrap();
    let e = env
        .db
        .voucher_action(
            &env.admin,
            draft.voucher.id,
            vab_domain::workflow::WorkflowAction::SelfPost,
            "",
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(
        (e.code, e.http_status()),
        ("fx_advance_changed", 409),
        "{}",
        e.message_vi
    );
}

#[tokio::test]
async fn nt_04_only_what_is_owed_is_revalued_not_the_advance() {
    let env = book(&[(date!(2026 - 01 - 01), "25400"), (END, "25500")]).await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![
            fx(&env, "131", "debit", 10 * K, 25_400, Some(kh)).await,
            fx(&env, "131", "credit", 3 * K, 25_000, Some(kh)).await,
        ],
    )
    .await
    .unwrap();
    let pre = env
        .db
        .closing_ops()
        .fx_revaluation_preview(&env.admin, END)
        .await
        .unwrap();
    assert_eq!((pre.gain, pre.loss), (1_000_000, 0), "{:?}", pre.lines);
}

#[tokio::test]
async fn nt_05_each_lender_keeps_its_own_book_rate() {
    let env = book(&[(date!(2026 - 01 - 01), "25400")]).await;
    let vcb = env.object("VCB", "supplier").await;
    let hsbc = env.object("HSBC", "supplier").await;
    open(
        &env,
        vec![
            fx(&env, "112", "debit", 200 * K, 25_400, None).await,
            fx(&env, "3411", "credit", 100 * K, 24_000, Some(vcb)).await,
            fx(&env, "3411", "credit", 100 * K, 26_000, Some(hsbc)).await,
        ],
    )
    .await
    .unwrap();
    post(
        &env,
        &foreign(
            "BN",
            D1,
            25_400,
            vec![debit_obj(usd("3411", "112", 100 * K), vcb)],
        ),
    )
    .await
    .unwrap();
    assert_eq!(nets(&env).await.1, 140_000_000);
    assert_eq!(both(&env, "3411").await, (-2_600_000_000, -100 * K));
    env.verify_clean().await;
}

#[tokio::test]
async fn nt_07_the_part_above_the_debt_is_taken_at_the_receipt_rate() {
    let env = book(&[(date!(2026 - 01 - 01), "25000"), (D1, "25500")]).await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![fx(&env, "131", "debit", 10 * K, 25_000, Some(kh)).await],
    )
    .await
    .unwrap();
    post(
        &env,
        &foreign(
            "BC",
            D1,
            25_500,
            vec![credit_obj(usd("112", "131", 12 * K), kh)],
        ),
    )
    .await
    .unwrap();
    assert_eq!(nets(&env).await, (5_000_000, 0));
    assert_eq!(both(&env, "131").await, (-51_000_000, -2 * K));
    env.verify_clean().await;
}

#[tokio::test]
async fn nt_10_specific_identification_for_cash_does_not_touch_debts() {
    let env = book(&[(date!(2026 - 01 - 01), "25000"), (D1, "25500")]).await;
    env.db
        .fx_issue()
        .set_fx_issue_method(
            &env.admin,
            &vab_app::fx_issue::FxMethodInput {
                method: "specific_identification".into(),
            },
        )
        .await
        .unwrap();
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![fx(&env, "131", "debit", 10 * K, 25_000, Some(kh)).await],
    )
    .await
    .unwrap();
    post(
        &env,
        &foreign(
            "BC",
            D1,
            25_500,
            vec![credit_obj(usd("112", "131", 10 * K), kh)],
        ),
    )
    .await
    .unwrap();
    assert_eq!(nets(&env).await, (5_000_000, 0));
    assert_eq!(both(&env, "131").await, (0, 0));
}

#[tokio::test]
async fn nt_14_a_foreign_debt_paid_in_dong_leaves_no_negative_dollars() {
    let env = book(&[(date!(2026 - 01 - 01), "25000"), (D1, "25500")]).await;
    let ncc = env.object("NCC1", "supplier").await;
    open(
        &env,
        vec![
            vnd(&env, "112", "debit", 2_000_000_000, None).await,
            fx(&env, "331", "credit", 10 * K, 25_000, Some(ncc)).await,
        ],
    )
    .await
    .unwrap();
    let mut pay = foreign(
        "BN",
        D1,
        25_500,
        vec![debit_obj(usd("331", "112", 10 * K), ncc)],
    );
    let warned = env
        .db
        .save_voucher(&env.admin, None, &pay, None)
        .await
        .unwrap();
    assert!(
        warned.warnings.iter().any(|w| w.code == "fx_cash_short"),
        "{:?}",
        warned.warnings.iter().map(|w| w.code).collect::<Vec<_>>()
    );
    pay.cash_functional = true;
    let done = post(&env, &pay).await.unwrap();
    assert!(done.voucher.cash_functional);
    assert_eq!(both(&env, "112").await, (1_745_000_000, 0));
    assert_eq!(nets(&env).await, (0, 5_000_000));
    assert_eq!(both(&env, "331").await, (0, 0));
    env.verify_clean().await;
    let mut wrong = voucher("PKT", D1, vec![line_vnd("156", "4118", 1_000)]);
    wrong.cash_functional = true;
    assert_eq!(post(&env, &wrong).await.unwrap_err().code, "fx_invalid");
}

fn scope(replace: &str, preview: bool) -> vab_app::input::OpeningSaveInput {
    let mut s = vab_app::input::OpeningSaveInput::new();
    s.replace = Some(replace.into());
    s.reason = Some("đối chiếu lại công nợ".into());
    s.preview = preview;
    s
}

#[tokio::test]
async fn nt_11_editing_the_opening_lists_the_vouchers_worked_out_from_it() {
    let env = book(&[(D1, "25500")]).await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![fx(&env, "131", "debit", 10 * K, 25_000, Some(kh)).await],
    )
    .await
    .unwrap();
    post(
        &env,
        &foreign(
            "PT",
            D1,
            25_500,
            vec![credit_obj(usd("112", "131", 10 * K), kh)],
        ),
    )
    .await
    .unwrap();
    let lines = vec![
        fx(&env, "131", "debit", 10 * K, 25_400, Some(kh)).await,
        vnd(&env, "4118", "credit", 254_000_000, None).await,
    ];
    let r = env
        .db
        .closing_ops()
        .save_opening(&env.admin, &lines, &scope("all", true))
        .await
        .unwrap();
    assert_eq!(r.affected.len(), 1, "{r:?}");
    assert_eq!(r.affected[0].currency, "USD");
    assert_eq!(r.affected[0].fx_difference, 5_000_000);
    assert!(r.removed.is_empty(), "{r:?}");
    assert!(
        r.warnings.iter().any(|w| w.contains("chứng từ ngoại tệ")),
        "{:?}",
        r.warnings
    );
}

#[tokio::test]
async fn nt_12_replacing_by_object_keeps_the_other_customers() {
    let env = book(&[]).await;
    let kh1 = env.object("KH1", "customer").await;
    let kh2 = env.object("KH2", "customer").await;
    open(
        &env,
        vec![vnd(&env, "131", "debit", 100_000_000, Some(kh1)).await],
    )
    .await
    .unwrap();
    let lines = vec![fx(&env, "131", "debit", 10 * K, 25_400, Some(kh2)).await];
    let ops = env.db.closing_ops();
    let r = ops
        .save_opening(&env.admin, &lines, &scope("accounts", true))
        .await
        .unwrap();
    assert_eq!(r.removed.len(), 1, "{r:?}");
    assert_eq!(r.removed[0].object_code, "KH1");
    assert_eq!(r.removed[0].amount, 100_000_000);
    let r = ops
        .save_opening(&env.admin, &lines, &scope("objects", false))
        .await
        .unwrap();
    assert!(r.removed.is_empty(), "{r:?}");
    assert_eq!((r.replace.as_str(), r.kept_lines), ("objects", 2));
    assert_eq!(both(&env, "131").await, (354_000_000, 10 * K));
}

#[tokio::test]
async fn nt_13_a_small_difference_is_saved_with_a_warning() {
    let env = book(&[]).await;
    let kh = env.object("KH1", "customer").await;
    let mut l = fx(&env, "131", "debit", 10 * K, 25_400, Some(kh)).await;
    l.amount = 256_500_000;
    let lines = vec![l, vnd(&env, "4118", "credit", 256_500_000, None).await];
    let r = env
        .db
        .closing_ops()
        .set_opening(&env.admin, &lines)
        .await
        .unwrap();
    assert!(
        r.warnings.iter().any(|w| w
            == "Dòng 1: 256.500.000 khác 254.000.000 (10.000 USD × 25.400). Tỷ giá ghi sổ thực tế là 25.650."),
        "{:?}",
        r.warnings
    );
}

#[tokio::test]
async fn nt_08_a_rate_with_decimals_can_be_saved_again() {
    let env = book(&[]).await;
    let kh = env.object("KH1", "customer").await;
    let mut l = fx(&env, "131", "debit", 10 * K, 25_400, Some(kh)).await;
    l.rate = Some("25400.5".into());
    l.amount = 254_005_000;
    open(&env, vec![l]).await.unwrap();
    let view = env.db.closing_ops().get_opening(&env.admin).await.unwrap();
    let rate = view.lines.iter().find_map(|x| x.rate.clone()).unwrap();
    assert_eq!(rate, "25400.5");
}

fn usd_trade(
    partner: &str,
    d: Date,
    rate: i64,
    lines: Vec<vab_app::trade::TradeLine>,
) -> vab_app::trade::TradeInput {
    let mut t = vab_app::trade::TradeInput::new(d, partner.into(), lines);
    t.currency = Some("USD".into());
    t.exchange_rate = Some(rate.to_string());
    t.rate_reason = "tỷ giá thực tế".into();
    t.invoice = Some(vab_app::trade::TradeInvoice {
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: "0000001".into(),
        date: d,
        kind: String::new(),
    });
    t
}

fn usd_line(cents: i64, rate: i64) -> vab_app::trade::TradeLine {
    vab_app::trade::TradeLine {
        description: "Dịch vụ".into(),
        original: Some(cents),
        amount: cents / 100 * rate,
        vat_code: Some("10".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn nt_03_a_sale_invoice_prices_the_advance_at_its_book_value() {
    let env = book(&[(D1, "25500")]).await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![fx(&env, "131", "credit", 3 * K, 25_000, Some(kh)).await],
    )
    .await
    .unwrap();
    env.db
        .trade()
        .post_sale(
            &env.admin,
            &usd_trade("KH1", D1, 25_500, vec![usd_line(10 * K, 25_500)]),
            None,
        )
        .await
        .unwrap();
    assert_eq!(both(&env, "511").await.0, -253_500_000);
    assert_eq!(both(&env, "33311").await.0, -25_500_000);
    assert_eq!(both(&env, "131").await, (204_000_000, 8 * K));
    let mut c = env.db.write_conn().await.unwrap();
    let invoiced: i64 = sqlx::query_scalar("SELECT amount FROM invoice_line WHERE role = 'goods'")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(invoiced, 255_000_000);
}

#[tokio::test]
async fn nt_03_a_purchase_brings_stock_in_at_the_same_value_as_the_ledger() {
    let env = book(&[(D1, "25500")]).await;
    let ncc = env.object("NCC1", "supplier").await;
    env.db
        .stock()
        .add_warehouse(
            &env.admin,
            &vab_app::stock::NewWarehouseInput {
                code: "K1".into(),
                name: "Kho chính".into(),
            },
        )
        .await
        .unwrap();
    env.db
        .stock()
        .add_stock_item(
            &env.admin,
            &vab_app::stock::NewStockItemInput {
                code: "H1".into(),
                name: "Hàng H1".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();
    open(
        &env,
        vec![fx(&env, "331", "debit", 3 * K, 25_000, Some(ncc)).await],
    )
    .await
    .unwrap();
    let mut l = usd_line(10 * K, 25_500);
    l.item = Some("H1".into());
    l.warehouse = Some("K1".into());
    l.qty = Some("10".into());
    l.vat_code = None;
    let mut t = usd_trade("NCC1", D1, 25_500, vec![l]);
    t.invoice = None;
    env.db
        .trade()
        .post_purchase(&env.admin, &t, None)
        .await
        .unwrap();
    assert_eq!(both(&env, "156").await.0, 253_500_000);
    let mut c = env.db.write_conn().await.unwrap();
    let stock: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(amount), 0) FROM stock_move")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(stock, 253_500_000);
}

#[tokio::test]
async fn nt_01_a_loan_contract_in_usd_is_drawn_accrued_and_repaid_in_usd() {
    let env = book(&[(D1, "25000"), (date!(2026 - 03 - 01), "25500")]).await;
    let bank = env.object("NH1", "other").await;
    let _ = bank;
    let loans = env.db.loans();
    let mut input = vab_app::loans::LoanInput {
        code: "KU-USD".into(),
        name: "Vay USD".into(),
        lender_code: "NH1".into(),
        currency: "USD".into(),
        amount_fc: Some(10 * K),
        rate: "7.3".into(),
        start_date: "2026-02-01".into(),
        maturity_date: "2027-02-01".into(),
        ..Default::default()
    };
    input.account = "3411".into();
    let k = loans.create_loan(&env.admin, &input).await.unwrap();
    assert_eq!((k.amount, k.amount_fc), (250_000_000, Some(10 * K)));

    let voucher = |kind: &str, date: &str| vab_app::loans::LoanVoucherInput {
        kind: kind.into(),
        date: date.into(),
        cash_account: "112".into(),
        cash_functional: true,
        ..Default::default()
    };
    let mut draw = voucher("draw", "2026-02-01");
    draw.principal_fc = 10 * K;
    let v = loans
        .create_loan_voucher(&env.admin, k.id, &draw)
        .await
        .unwrap();
    assert_eq!((v.principal, v.principal_fc), (250_000_000, Some(10 * K)));
    assert_eq!(both(&env, "3411").await, (-250_000_000, -10 * K));

    let runs = loans
        .post_loan_interest(
            &env.admin,
            &vab_app::loans::LoanInterestInput {
                from: D1,
                to: date!(2026 - 02 - 28),
                contracts: vec![vab_app::loans::LoanInterestPick {
                    contract_id: k.id,
                    amount: None,
                    amount_fc: None,
                    rate: "25500".into(),
                    note: String::new(),
                    dims: Default::default(),
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (runs[0].amount, runs[0].amount_fc),
        (1_428_000, Some(5_600))
    );

    let mut pay = voucher("settle", "2026-03-01");
    pay.principal_fc = 5 * K;
    pay.accrued_fc = 5_600;
    let v = loans
        .create_loan_voucher(&env.admin, k.id, &pay)
        .await
        .unwrap();
    assert_eq!((v.principal, v.accrued), (125_000_000, 1_428_000));
    assert_eq!(both(&env, "3411").await, (-125_000_000, -5 * K));
    assert_eq!(both(&env, "335").await.0, 0);
    let n = env.nets().await;
    assert_eq!(
        (n["6351"], n["6358"], n["112"]),
        (1_428_000, 2_500_000, 121_072_000)
    );
    let k = loans
        .loan(
            &env.admin,
            k.id,
            D1.replace_month(time::Month::March).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        (k.balance, k.balance_fc, k.accrued, k.accrued_fc),
        (125_000_000, Some(5 * K), 0, Some(0))
    );
}

async fn two_invoices(env: &TestEnv) -> ObjectId {
    let kh = env.object("KH1", "customer").await;
    open(
        env,
        vec![fx(env, "131", "debit", 10 * K, 25_000, Some(kh)).await],
    )
    .await
    .unwrap();
    let inv = |no: &str, rate: i64| vab_app::catalog_ext::OpeningInvoiceLine {
        object_code: "KH1".into(),
        invoice_no: no.into(),
        invoice_date: "2025-12-01".into(),
        due_date: String::new(),
        amount: 5_000 * rate,
        note: String::new(),
        currency: Some("USD".into()),
        original: Some(5 * K),
        rate: Some(rate.to_string()),
    };
    env.db
        .catalog_ext()
        .save_opening_invoices(
            &env.admin,
            &vab_app::catalog_ext::OpeningInvoicesInput {
                account: "131".into(),
                lines: vec![inv("A", 24_000), inv("B", 26_000)],
            },
        )
        .await
        .unwrap();
    kh
}

#[tokio::test]
async fn nt_09_paying_one_foreign_invoice_closes_it_and_leaves_the_other() {
    let env = book(&[(D1, "25500")]).await;
    let kh = two_invoices(&env).await;
    post(
        &env,
        &foreign(
            "PT",
            D1,
            25_500,
            vec![credit_obj(usd("112", "131", 5 * K), kh)],
        ),
    )
    .await
    .unwrap();
    let docs = env
        .db
        .debt_docs(&env.admin, "131", "KH1", END)
        .await
        .unwrap();
    let a = docs.raises.iter().find(|d| d.invoice_no == "A").unwrap();
    assert_eq!(
        (a.currency.as_deref(), a.original, a.open_original),
        (Some("USD"), Some(5 * K), Some(5 * K))
    );
    assert_eq!(docs.raises.len(), 2, "{:?}", docs.raises);
    env.db
        .save_offsets(
            &env.admin,
            &vab_app::partners::DebtOffsetInput {
                account: "131".into(),
                object_code: "KH1".into(),
                date: "2026-02-01".into(),
                pairs: vec![vab_app::partners::DebtOffsetPair {
                    raise_ref: a.doc_ref.clone(),
                    settle_ref: docs.settles[0].doc_ref.clone(),
                    amount: a.open,
                    original: Some(5 * K),
                }],
                auto: false,
            },
        )
        .await
        .unwrap();
    let docs = env
        .db
        .debt_docs(&env.admin, "131", "KH1", END)
        .await
        .unwrap();
    let open: Vec<(String, i64, Option<i64>)> = docs
        .raises
        .iter()
        .map(|d| (d.invoice_no.clone(), d.open, d.open_original))
        .collect();
    assert_eq!(
        open,
        vec![
            ("A".into(), 0, Some(0)),
            ("B".into(), 130_000_000, Some(5 * K))
        ]
    );
    assert_eq!(docs.settles[0].open, 0, "{:?}", docs.settles);
}

#[tokio::test]
async fn nt_09_revaluation_is_spread_over_the_invoices_and_ageing_shows_the_currency() {
    let env = book(&[(D1, "25500"), (date!(2026 - 02 - 28), "25200")]).await;
    two_invoices(&env).await;
    env.db
        .closing_ops()
        .fx_revaluation_post(&env.admin, date!(2026 - 02 - 28))
        .await
        .unwrap();
    let at = date!(2026 - 03 - 01);
    let docs = env
        .db
        .debt_docs(&env.admin, "131", "KH1", at)
        .await
        .unwrap();
    let open: Vec<(String, i64)> = docs
        .raises
        .iter()
        .map(|d| (d.invoice_no.clone(), d.open))
        .collect();
    assert_eq!(
        open,
        vec![("A".into(), 126_000_000), ("B".into(), 126_000_000)]
    );
    let aging = env
        .db
        .partner_aging_fc(&env.admin, "131", at, None, None, None, "usd")
        .await
        .unwrap();
    assert_eq!(
        (aging.total.open, aging.total.original),
        (252_000_000, Some(10 * K))
    );
    let sum = env
        .db
        .partner_balances_fc(&env.admin, "131", D1, at, "USD")
        .await
        .unwrap();
    let fc = sum.total.fc.unwrap();
    assert_eq!(
        (sum.total.closing_debit, fc.opening, fc.closing),
        (252_000_000, 10 * K, 10 * K)
    );

    let q = vab_app::drill::DetailQuery::new(vec!["131".into()], D1, at);
    let lines = env.db.detail_lines_for(&env.admin, &q, true).await.unwrap();
    let book = &vab_reports::books::object_books(lines, D1)[0];
    let moved: i64 = book.rows.iter().map(|r| r.debit - r.credit).sum();
    assert_eq!(book.opening_fc_dong["USD"] + moved, 252_000_000);
    assert_eq!(
        (book.opening_fc["USD"], book.closing_fc["USD"]),
        (10 * K, 10 * K)
    );
}

async fn two_lenders() -> (TestEnv, ObjectId, ObjectId) {
    let env = book(&[(date!(2026 - 01 - 01), "25400")]).await;
    let vcb = env.object("VCB", "supplier").await;
    let hsbc = env.object("HSBC", "supplier").await;
    open(
        &env,
        vec![
            fx(&env, "112", "debit", 200 * K, 25_400, None).await,
            fx(&env, "3411", "credit", 100 * K, 24_000, Some(vcb)).await,
            fx(&env, "3411", "credit", 100 * K, 26_000, Some(hsbc)).await,
        ],
    )
    .await
    .unwrap();
    (env, vcb, hsbc)
}

#[tokio::test]
async fn l1_a_line_without_an_object_is_refused_when_balances_are_kept_per_object() {
    let (env, vcb, _) = two_lenders().await;
    let in_usd = foreign("BN", D1, 25_400, vec![usd("3411", "112", 100 * K)]);
    let e = post(&env, &in_usd).await.unwrap_err();
    assert_eq!(e.code, "object_required", "{}", e.message_vi);
    let in_dong = voucher("BN", D1, vec![line_vnd("3411", "112", 1_285_000_000)]);
    let e = post(&env, &in_dong).await.unwrap_err();
    assert_eq!(e.code, "object_required", "{}", e.message_vi);
    assert_eq!(both(&env, "3411").await, (-5_000_000_000, -200 * K));
    let ok = foreign(
        "BN",
        D1,
        25_400,
        vec![debit_obj(usd("3411", "112", 100 * K), vcb)],
    );
    post(&env, &ok).await.unwrap();
    env.verify_clean().await;
}

#[tokio::test]
async fn l1_an_old_balance_without_an_object_can_still_be_paid_off() {
    let env = book(&[(date!(2026 - 01 - 01), "25400")]).await;
    let vcb = env.object("VCB", "supplier").await;
    open(
        &env,
        vec![
            fx(&env, "112", "debit", 200 * K, 25_400, None).await,
            fx(&env, "3411", "credit", 100 * K, 24_000, Some(vcb)).await,
            fx(&env, "3411", "credit", 10 * K, 25_000, None).await,
        ],
    )
    .await
    .unwrap();
    let too_much = foreign("BN", D1, 25_400, vec![usd("3411", "112", 11 * K)]);
    assert_eq!(
        post(&env, &too_much).await.unwrap_err().code,
        "object_required"
    );
    let all = foreign("BN", D1, 25_400, vec![usd("3411", "112", 10 * K)]);
    post(&env, &all).await.unwrap();
    assert_eq!(both(&env, "3411").await, (-2_400_000_000, -100 * K));
}

fn opening_invoice(
    object: &str,
    no: &str,
    cents: Option<i64>,
    amount: i64,
) -> vab_app::catalog_ext::OpeningInvoiceLine {
    vab_app::catalog_ext::OpeningInvoiceLine {
        object_code: object.into(),
        invoice_no: no.into(),
        invoice_date: "2025-12-01".into(),
        due_date: String::new(),
        amount,
        note: String::new(),
        currency: cents.map(|_| "USD".into()),
        original: cents,
        rate: cents.map(|_| "25400".into()),
    }
}

async fn save_invoices(
    env: &TestEnv,
    lines: Vec<vab_app::catalog_ext::OpeningInvoiceLine>,
) -> Result<(), vab_app::AppError> {
    env.db
        .catalog_ext()
        .save_opening_invoices(
            &env.admin,
            &vab_app::catalog_ext::OpeningInvoicesInput {
                account: "131".into(),
                lines,
            },
        )
        .await
        .map(|_| ())
}

#[tokio::test]
async fn l4_an_advance_does_not_lower_the_cap_of_foreign_opening_invoices() {
    let env = book(&[(date!(2026 - 01 - 01), "25400")]).await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![
            fx(&env, "131", "debit", 10 * K, 25_400, Some(kh)).await,
            fx(&env, "131", "credit", 3 * K, 25_000, Some(kh)).await,
        ],
    )
    .await
    .unwrap();
    let over = opening_invoice("KH1", "B", Some(10 * K + 100), 254_254_000);
    assert!(save_invoices(&env, vec![over]).await.is_err());
    let all = opening_invoice("KH1", "A", Some(10 * K), 254_000_000);
    save_invoices(&env, vec![all]).await.unwrap();
}

#[tokio::test]
async fn l4_an_advance_does_not_lower_the_cap_of_dong_opening_invoices() {
    let env = env().await;
    let kh = env.object("KH1", "customer").await;
    open(
        &env,
        vec![
            vnd(&env, "131", "debit", 10_000_000, Some(kh)).await,
            vnd(&env, "131", "credit", 3_000_000, Some(kh)).await,
        ],
    )
    .await
    .unwrap();
    let over = opening_invoice("KH1", "B", None, 10_000_001);
    assert!(save_invoices(&env, vec![over]).await.is_err());
    let all = opening_invoice("KH1", "A", None, 10_000_000);
    save_invoices(&env, vec![all]).await.unwrap();
}

#[tokio::test]
async fn l5_paying_a_dong_only_debt_in_usd_is_warned_about() {
    let env = book(&[(date!(2026 - 01 - 01), "25000"), (D1, "25500")]).await;
    let nh = env.object("NH1", "supplier").await;
    open(
        &env,
        vec![
            fx(&env, "112", "debit", 10 * K, 25_000, None).await,
            vnd(&env, "3411", "credit", 250_000_000, Some(nh)).await,
        ],
    )
    .await
    .unwrap();
    assert!(scan(&env).await[2].contains(&"NH1".to_owned()));
    let pay = foreign(
        "BN",
        D1,
        25_500,
        vec![debit_obj(usd("3411", "112", 10 * K), nh)],
    );
    let done = post(&env, &pay).await.unwrap();
    let codes: Vec<_> = done.warnings.iter().map(|w| w.code).collect();
    assert!(codes.contains(&"fx_dong_debt"), "{codes:?}");
    assert!(scan(&env).await[2].contains(&"NH1".to_owned()));
}

async fn scan(env: &TestEnv) -> Vec<Vec<String>> {
    let sql = include_str!("../../../../scripts/sql/kiem-tra-cong-no-ngoai-te.sql");
    let mut c = env.db.write_conn().await.unwrap();
    let mut found = Vec::new();
    for q in sql.split(';').filter(|q| q.contains("SELECT")) {
        let rows = sqlx::query(sqlx::AssertSqlSafe(q.to_owned()))
            .fetch_all(&mut *c)
            .await
            .unwrap();
        found.push(
            rows.iter()
                .map(|r| r.get::<String, _>("doi_tuong"))
                .collect(),
        );
    }
    found
}

fn loan(code: &str, account: &str, lend: bool) -> vab_app::loans::LoanInput {
    vab_app::loans::LoanInput {
        code: code.into(),
        name: code.into(),
        lender_code: "BEN1".into(),
        account: account.into(),
        side: if lend { "lend".into() } else { "borrow".into() },
        currency: "USD".into(),
        amount_fc: Some(10 * K),
        rate: "7.3".into(),
        start_date: "2026-02-01".into(),
        maturity_date: "2027-02-01".into(),
        ..Default::default()
    }
}

fn loan_voucher(kind: &str, date: &str, rate: &str) -> vab_app::loans::LoanVoucherInput {
    vab_app::loans::LoanVoucherInput {
        kind: kind.into(),
        date: date.into(),
        cash_account: "112".into(),
        cash_functional: true,
        rate: rate.into(),
        ..Default::default()
    }
}

async fn track(env: &TestEnv, code: &str, on: bool) {
    let mut c = env.db.write_conn().await.unwrap();
    sqlx::query("UPDATE account SET track_fx = ?2 WHERE code = ?1")
        .bind(code)
        .bind(i64::from(on))
        .execute(&mut *c)
        .await
        .unwrap();
}

async fn accrued_loan(env: &TestEnv, account: &str, lend: bool) -> i64 {
    env.object("BEN1", "other").await;
    let loans = env.db.loans();
    let k = loans
        .create_loan(&env.admin, &loan("KU", account, lend))
        .await
        .unwrap();
    let mut draw = loan_voucher("draw", "2026-02-01", "25000");
    draw.principal_fc = 10 * K;
    loans
        .create_loan_voucher(&env.admin, k.id, &draw)
        .await
        .unwrap();
    loans
        .post_loan_interest(
            &env.admin,
            &vab_app::loans::LoanInterestInput {
                from: D1,
                to: date!(2026 - 02 - 28),
                contracts: vec![vab_app::loans::LoanInterestPick {
                    contract_id: k.id,
                    amount: None,
                    amount_fc: None,
                    rate: "25500".into(),
                    note: String::new(),
                    dims: Default::default(),
                }],
            },
        )
        .await
        .unwrap();
    k.id
}

#[tokio::test]
async fn l2_loan_interest_is_paid_in_dong_at_another_rate() {
    for (rate, cash, gain_or_loss) in [
        ("25600", 128_000_000 + 1_433_600, 3_005_600),
        ("25400", 127_000_000 + 1_422_400, 1_994_400),
    ] {
        let env = book(&[(D1, "25000")]).await;
        let id = accrued_loan(&env, "3411", false).await;
        let before = env.nets().await["112"];
        let mut pay = loan_voucher("settle", "2026-03-01", rate);
        pay.principal_fc = 5 * K;
        pay.accrued_fc = 5_600;
        let v = env
            .db
            .loans()
            .create_loan_voucher(&env.admin, id, &pay)
            .await
            .unwrap();
        assert_eq!((v.principal, v.accrued), (125_000_000, 1_428_000));
        let n = env.nets().await;
        assert_eq!(before - n["112"], cash, "{rate}");
        assert_eq!(n["335"], 0);
        let net: i64 = n
            .iter()
            .filter(|(c, _)| c.starts_with("515") || c.starts_with("6358"))
            .map(|(_, v)| *v)
            .sum();
        assert_eq!(net, gain_or_loss, "{rate}");
        env.verify_clean().await;
    }
}

#[tokio::test]
async fn l3_lending_interest_on_1388_is_fully_cleared() {
    for rate in ["25500", "25600"] {
        let env = book(&[(D1, "25000"), (END, "26000")]).await;
        let id = accrued_loan(&env, "1283", true).await;
        let mut take = loan_voucher("settle", "2026-03-01", rate);
        take.accrued_fc = 5_600;
        env.db
            .loans()
            .create_loan_voucher(&env.admin, id, &take)
            .await
            .unwrap();
        assert_eq!(both(&env, "1388").await, (0, 0), "{rate}");
        let pre = env
            .db
            .closing_ops()
            .fx_revaluation_preview(&env.admin, END)
            .await
            .unwrap();
        assert_eq!((pre.gain, pre.loss), (10_000_000, 0), "{:?}", pre.lines);
        env.verify_clean().await;
    }
}

#[tokio::test]
async fn l3_borrowing_interest_on_3388_is_fully_cleared() {
    let env = book(&[(D1, "25000")]).await;
    env.object("BEN1", "other").await;
    let loans = env.db.loans();
    let mut input = loan("KU", "3411", false);
    input.accrual_account = "3388".into();
    let k = loans.create_loan(&env.admin, &input).await.unwrap();
    let mut draw = loan_voucher("draw", "2026-02-01", "25000");
    draw.principal_fc = 10 * K;
    loans
        .create_loan_voucher(&env.admin, k.id, &draw)
        .await
        .unwrap();
    loans
        .post_loan_interest(
            &env.admin,
            &vab_app::loans::LoanInterestInput {
                from: D1,
                to: date!(2026 - 02 - 28),
                contracts: vec![vab_app::loans::LoanInterestPick {
                    contract_id: k.id,
                    amount: None,
                    amount_fc: None,
                    rate: "25500".into(),
                    note: String::new(),
                    dims: Default::default(),
                }],
            },
        )
        .await
        .unwrap();
    let mut pay = loan_voucher("settle", "2026-03-01", "25600");
    pay.accrued_fc = 5_600;
    loans
        .create_loan_voucher(&env.admin, k.id, &pay)
        .await
        .unwrap();
    assert_eq!(both(&env, "3388").await, (0, 0));
    env.verify_clean().await;
}

#[tokio::test]
async fn l3_interest_accrued_in_dong_by_the_old_version_is_collected_without_negative_dollars() {
    let env = book(&[(D1, "25000")]).await;
    track(&env, "1388", false).await;
    let id = accrued_loan(&env, "1283", true).await;
    track(&env, "1388", true).await;
    assert_eq!(both(&env, "1388").await, (1_428_000, 0));
    let mut take = loan_voucher("settle", "2026-03-01", "25600");
    take.accrued_fc = 5_600;
    env.db
        .loans()
        .create_loan_voucher(&env.admin, id, &take)
        .await
        .unwrap();
    assert_eq!(both(&env, "1388").await, (0, 0));
}
