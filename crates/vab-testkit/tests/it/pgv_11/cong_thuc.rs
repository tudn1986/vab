use std::collections::BTreeMap;
use time::macros::date;
use vab_app::catalog_ext::ExtInput;
use vab_app::input::{NewAccountInput, OpeningLineInput, VoucherInput, VoucherLineInput};
use vab_domain::workflow::WorkflowAction;
use vab_reports::statements::run_statement;
use vab_store_sqlite::create_data;
use vab_testkit::*;

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);

async fn env_of(package: &str, foreign: bool) -> TestEnv {
    let dir = temp_dir("pgv11");
    let mut input = create_input("test", foreign);
    input.rule_package = package.into();
    let db = create_data(&dir, &input).await.expect("create data");
    let login = db.login("admin", "matkhau-123").await.expect("login");
    let admin = db.authenticate(&login.token).await.expect("auth").actor;
    TestEnv {
        dir,
        db,
        admin,
        admin_token: login.token,
    }
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("{debit}/{credit}: {e:?}"));
}

async fn vals(
    env: &TestEnv,
    statement: &str,
    from: time::Date,
    to: time::Date,
    codes: &[&str],
) -> Vec<i64> {
    let cat = env.db.rule_catalog().await.expect("gói quy tắc");
    let r = run_statement(&env.db, &cat, statement, from, to)
        .await
        .unwrap_or_else(|e| panic!("{statement}: {e:?}"));
    codes
        .iter()
        .map(|c| {
            r.rows
                .iter()
                .find(|x| x.code == *c)
                .unwrap_or_else(|| panic!("{statement} không có mã {c}"))
                .values[0]
        })
        .collect()
}

async fn add_child(env: &TestEnv, parent: &str, code: &str, name: &str) {
    env.db
        .catalog_ops()
        .add_account(
            &env.admin,
            &NewAccountInput {
                code: code.into(),
                name: name.into(),
                parent: env.account(parent).await,
                policy_note: String::new(),
                move_balance: None,
            },
        )
        .await
        .unwrap_or_else(|e| panic!("mở {code}: {e:?}"));
}

async fn mark_cash_equivalent(env: &TestEnv, code: &str) {
    env.db
        .catalog_ext()
        .put_account_ext(
            &env.admin,
            code,
            &ExtInput {
                data: BTreeMap::from([("term_class".to_owned(), "cash_eq".to_owned())]),
            },
        )
        .await
        .expect("đánh dấu tương đương tiền");
}

async fn post_tagged(env: &TestEnv, v: &VoucherInput, b03: &str) {
    let a = &env.admin;
    let id = env
        .db
        .save_voucher(a, None, v, None)
        .await
        .expect("nháp")
        .voucher
        .id;
    let item = env
        .db
        .list_cash_items()
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.b03 == b03)
        .expect("mục thu chi");
    env.db
        .cash_items()
        .set_voucher_cash_item(a, id, &vab_app::cash_item::CashItemPick { item: item.code })
        .await
        .expect("gắn mục");
    env.db
        .voucher_action(a, id, WorkflowAction::SelfPost, "", None)
        .await
        .expect("ghi sổ");
}

async fn without_635_children(env: &TestEnv) {
    let mut c = env.db.write_conn().await.expect("conn");
    sqlx::query("DELETE FROM account WHERE code IN ('6351', '6358')")
        .execute(&mut *c)
        .await
        .expect("xóa TK con của 635");
    sqlx::query("UPDATE meta SET value = '635' WHERE key = 'special.fx_loss'")
        .execute(&mut *c)
        .await
        .expect("meta");
}

#[tokio::test]
async fn gl_003_revaluation_only_goes_to_line_61() {
    for (package, rate, change) in [
        ("VN-TT99-2026", "25500", 50_000),
        ("VN-TT99-2026", "24500", -50_000),
        ("VN-TT133-2016", "25500", 50_000),
        ("VN-TT133-2016", "24500", -50_000),
    ] {
        for via_413 in [false, true] {
            let env = env_of(package, true).await;
            let a = &env.admin;
            let bank = if package.contains("TT133") {
                "1122"
            } else {
                "112"
            };
            for (d, r) in [(date!(2026 - 06 - 10), "25000"), (TO, rate)] {
                env.db
                    .catalog_ops()
                    .set_exchange_rate(a, "USD", d, r)
                    .await
                    .unwrap();
            }
            let mut v = voucher(
                "BC",
                date!(2026 - 06 - 10),
                vec![VoucherLineInput {
                    debit_code: Some(bank.into()),
                    credit_code: Some("711".into()),
                    original: Some(10_000),
                    ..Default::default()
                }],
            );
            v.currency = Some("USD".into());
            env.db.save_and_post(a, &v, None).await.unwrap();
            let ops = env.db.closing_ops();
            let done = if via_413 {
                ops.fx_revaluation_post_413(a, TO).await
            } else {
                ops.fx_revaluation_post(a, TO).await
            };
            done.unwrap_or_else(|e| panic!("{package} {rate} 413={via_413}: {e:?}"));
            let what = format!("{package} {rate} qua 413: {via_413}");
            let end = 2_500_000 + change;
            assert_eq!(
                vals(
                    &env,
                    "B03",
                    FROM,
                    TO,
                    &["04", "07", "27", "45", "50", "60", "61", "70"]
                )
                .await,
                [0, 0, 0, 0, 2_500_000, 0, change, end],
                "{what}"
            );
            assert_eq!(
                vals(&env, "B03G", FROM, TO, &["45", "50", "60", "61", "70"]).await,
                [0, 2_500_000, 0, change, end],
                "{what}, gián tiếp"
            );
        }
    }
}

#[tokio::test]
async fn rep_009_every_leaf_account_keeps_the_balance_sheet_even() {
    for (package, assets, equity) in [
        ("VN-TT99-2026", "280", "440"),
        ("VN-TT133-2016", "200", "500"),
        ("VN-TT58-2026", "200", "500"),
    ] {
        let env = env_of(package, false).await;
        env.account_rules("allow").await;
        let (kh, ncc, nv) = (
            env.object("KH1", "customer").await,
            env.object("NCC1", "supplier").await,
            env.object("NV1", "employee").await,
        );
        let list = env
            .db
            .catalog_ops()
            .list_accounts(&env.admin)
            .await
            .unwrap();
        let mut wrong = Vec::new();
        let mut before = 0;
        for (i, a) in list
            .iter()
            .filter(|a| !list.iter().any(|x| x.parent == Some(a.id)))
            .enumerate()
        {
            let code = a.code.as_str();
            if code == "4118" || code == "911" {
                continue;
            }
            let object = match a.object_kind {
                Some(vab_domain::ObjectKind::Customer) => Some(kh),
                Some(vab_domain::ObjectKind::Supplier) => Some(ncc),
                Some(vab_domain::ObjectKind::Employee) => Some(nv),
                _ => None,
            };
            let amount = 1_000 + i64::try_from(i).unwrap();
            let debit = a.nature != vab_domain::BalanceNature::Credit;
            let mut l = if debit {
                line(code, "4118", amount)
            } else {
                line("4118", code, amount)
            };
            if debit {
                l.debit_object = object;
            } else {
                l.credit_object = object;
            }
            if let Err(e) = env
                .db
                .save_and_post(
                    &env.admin,
                    &voucher("PKT", date!(2026 - 01 - 10), vec![l]),
                    None,
                )
                .await
            {
                panic!("{package} {code}: {e:?}");
            }
            let v = vals(&env, "B01", FROM, date!(2026 - 01 - 31), &[assets, equity]).await;
            if v[0] - v[1] != before {
                wrong.push(format!("{code} lệch {}", v[0] - v[1] - before));
                before = v[0] - v[1];
            }
        }
        assert!(wrong.is_empty(), "{package}: {}", wrong.join("; "));
    }
}

#[tokio::test]
async fn rep_009_goods_on_611_are_stock_and_not_a_loss() {
    let env = env_of("VN-TT133-2016", false).await;
    let d = date!(2026 - 01 - 10);
    post(&env, d, "1111", "4118", 1_000_000).await;
    post(&env, d, "611", "1111", 100_000).await;
    post(&env, d, "631", "1111", 40_000).await;
    assert_eq!(
        vals(&env, "B01", FROM, TO, &["110", "141", "200", "417", "500"]).await,
        [860_000, 140_000, 1_000_000, 0, 1_000_000]
    );
    let unit = env.object("DV1", "other").await;
    for (dr, cr, amount) in [("1361", "4118", 70_000), ("4118", "1368", 30_000)] {
        let mut l = line(dr, cr, amount);
        if dr == "1361" {
            l.debit_object = Some(unit);
        } else {
            l.credit_object = Some(unit);
        }
        env.db
            .save_and_post(&env.admin, &voucher("PKT", d, vec![l]), None)
            .await
            .unwrap();
    }
    let v = vals(&env, "B01", FROM, TO, &["133", "200", "500"]).await;
    assert_eq!((v[0], v[1]), (70_000, v[2]));
}

#[tokio::test]
async fn rep_021_borrowing_cost_has_its_own_account_on_new_books() {
    for (package, bank, line24) in [
        ("VN-TT99-2026", "112", "24"),
        ("VN-TT133-2016", "1121", "23"),
    ] {
        let env = env_of(package, false).await;
        let d = date!(2026 - 03 - 10);
        post(&env, d, bank, "4118", 50_000_000).await;
        post(&env, d, "6351", bank, 2_000_000).await;
        post(&env, d, "6351", "335", 900_000).await;
        post(&env, d, "6358", bank, 300_000).await;
        assert_eq!(
            vals(&env, "B02", FROM, TO, &[line24, "50"]).await,
            [2_900_000, -3_200_000],
            "{package}"
        );
        assert_eq!(
            vals(&env, "B03", FROM, TO, &["04", "07", "20", "45"]).await,
            [-2_000_000, -300_000, -2_300_000, 0],
            "{package}"
        );
        assert_eq!(
            vals(&env, "B03G", FROM, TO, &["06", "11", "14", "20", "45"]).await,
            [2_900_000, 0, -2_000_000, -2_300_000, 0],
            "{package}"
        );
        let cat = env.db.rule_catalog().await.unwrap();
        let b02 = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
        assert!(b02.checks.iter().all(|c| c.ok), "{:?}", b02.checks);
    }
}

#[tokio::test]
async fn rep_021_exchange_loss_goes_to_6358_without_any_setup() {
    for (package, bank) in [
        ("VN-TT99-2026", "112"),
        ("VN-TT133-2016", "1122"),
        ("VN-TT58-2026", "1122"),
    ] {
        for via_413 in [false, true] {
            let env = env_of(package, true).await;
            let a = &env.admin;
            for (d, r) in [(date!(2026 - 06 - 10), "25000"), (TO, "24000")] {
                env.db
                    .catalog_ops()
                    .set_exchange_rate(a, "USD", d, r)
                    .await
                    .unwrap();
            }
            let mut v = voucher(
                "BC",
                date!(2026 - 06 - 10),
                vec![VoucherLineInput {
                    debit_code: Some(bank.into()),
                    credit_code: Some("711".into()),
                    original: Some(10_000),
                    ..Default::default()
                }],
            );
            v.currency = Some("USD".into());
            env.db.save_and_post(a, &v, None).await.unwrap();
            let ops = env.db.closing_ops();
            let r = if via_413 {
                ops.fx_revaluation_post_413(a, TO).await
            } else {
                ops.fx_revaluation_post(a, TO).await
            };
            r.unwrap_or_else(|e| panic!("{package} 413={via_413}: {e:?}"));
            let n = env.nets().await;
            assert_eq!(n["6358"], 100_000, "{package}");
            assert_eq!(n.get("6351").copied().unwrap_or(0), 0, "{package}");
        }
    }
}

#[tokio::test]
async fn rep_021_a_loan_without_an_interest_account_uses_6351() {
    let env = env().await;
    env.object("NH1", "supplier").await;
    let loan = env
        .db
        .loans()
        .create_loan(&env.admin, &loan("KU1"))
        .await
        .unwrap();
    draw_and_accrue(&env, loan.id).await;
    let n = env.nets().await;
    assert_eq!((n["6351"], n["335"]), (767_123, -767_123));
    assert!(!n.contains_key("6358"));
}

fn loan(code: &str) -> vab_app::loans::LoanInput {
    serde_json::from_value(serde_json::json!({
        "code": code, "name": "Vay ngân hàng", "lender_code": "NH1", "amount": 100_000_000, "rate": "10",
        "start_date": "2026-02-01", "maturity_date": "2026-12-31"
    }))
    .expect("khế ước")
}

async fn draw_and_accrue(env: &TestEnv, id: i64) {
    let loans = env.db.loans();
    let draw = serde_json::from_value(serde_json::json!({
        "kind": "draw", "date": "2026-02-01", "cash_account": "112", "principal": 100_000_000
    }))
    .unwrap();
    loans
        .create_loan_voucher(&env.admin, id, &draw)
        .await
        .expect("nhận nợ");
    let run = serde_json::from_value(serde_json::json!({
        "from": "2026-02-01", "to": "2026-02-28", "contracts": [{ "contract_id": id }]
    }))
    .unwrap();
    loans
        .post_loan_interest(&env.admin, &run)
        .await
        .expect("tính lãi");
}

#[tokio::test]
async fn rep_021_old_books_keep_their_figures_until_the_account_is_opened() {
    let env = env().await;
    without_635_children(&env).await;
    let jan = (FROM, date!(2026 - 01 - 31));
    post(&env, date!(2026 - 01 - 05), "112", "4118", 50_000_000).await;
    post(&env, date!(2026 - 01 - 10), "635", "112", 2_000_000).await;
    post(&env, date!(2026 - 01 - 20), "635", "335", 900_000).await;
    let old = ["23", "24"];
    assert_eq!(
        vals(&env, "B02", jan.0, jan.1, &old).await,
        [2_900_000, 900_000]
    );
    assert_eq!(
        vals(&env, "B03", jan.0, jan.1, &["04", "07", "45"]).await,
        [-2_000_000, 0, 0]
    );
    let cat = env.db.rule_catalog().await.unwrap();
    let b02 = run_statement(&env.db, &cat, "B02", jan.0, jan.1)
        .await
        .unwrap();
    let c = b02.checks.iter().find(|c| !c.ok).expect("câu nhắc");
    assert!(c.name.contains("6351") && c.left == 2_000_000, "{c:?}");

    env.db
        .catalog_ops()
        .add_account(
            &env.admin,
            &NewAccountInput {
                code: "6351".into(),
                name: "Chi phí đi vay".into(),
                parent: env.account("635").await,
                policy_note: String::new(),
                move_balance: Some(date!(2026 - 01 - 31)),
            },
        )
        .await
        .expect("mở 6351");
    add_child(&env, "635", "6358", "Chi phí tài chính khác").await;
    assert_eq!(env.nets().await["6351"], 2_900_000);
    assert_eq!(
        vals(&env, "B02", jan.0, jan.1, &old).await,
        [2_900_000, 900_000],
        "bút toán chuyển số dư không là chi phí đi vay phát sinh"
    );
    assert_eq!(
        vals(&env, "B03", jan.0, jan.1, &["04", "07", "45"]).await,
        [-2_000_000, 0, 0]
    );
    assert_eq!(
        vals(&env, "B03G", jan.0, jan.1, &["06", "14", "45"]).await,
        [2_900_000, -2_000_000, 0]
    );
    let feb = date!(2026 - 02 - 10);
    post(&env, feb, "6351", "112", 700_000).await;
    post(&env, feb, "6358", "112", 50_000).await;
    let r = (date!(2026 - 02 - 01), date!(2026 - 02 - 28));
    assert_eq!(vals(&env, "B02", r.0, r.1, &old).await, [750_000, 700_000]);
    assert_eq!(
        vals(&env, "B03", r.0, r.1, &["04", "07", "45"]).await,
        [-700_000, -50_000, 0]
    );
}

#[tokio::test]
async fn rep_023_cash_equivalents_are_cash_on_both_methods() {
    for (package, bank) in [("VN-TT99-2026", "112"), ("VN-TT133-2016", "1121")] {
        let env = env_of(package, false).await;
        mark_cash_equivalent(&env, "1281").await;
        let d = date!(2026 - 03 - 10);
        post(&env, d, bank, "4118", 50_000_000).await;
        post(&env, d, "1281", bank, 20_000_000).await;
        post(&env, d, bank, "1281", 5_000_000).await;
        post(&env, d, "1281", "515", 100_000).await;
        post(&env, d, "6422", "1281", 400_000).await;
        post(&env, d, "1288", bank, 7_000_000).await;
        post(&env, d, "1281", "1288", 1_000_000).await;
        if package.contains("TT99") {
            post(&env, d, "113", bank, 600_000).await;
            post(&env, d, "6428", "113", 150_000).await;
        }
        let other = if package.contains("TT99") {
            -550_000
        } else {
            -400_000
        };
        let end = 50_000_000 + 100_000 + other - 7_000_000 + 1_000_000;
        let codes = ["20", "23", "24", "27", "31", "45", "50", "60", "70"];
        let want = [
            other, -7_000_000, 1_000_000, 100_000, 50_000_000, 0, end, 0, end,
        ];
        assert_eq!(vals(&env, "B03", FROM, TO, &codes).await, want, "{package}");
        assert_eq!(
            vals(&env, "B03G", FROM, TO, &codes).await,
            want,
            "{package} gián tiếp"
        );
        assert_eq!(
            vals(&env, "B01", FROM, TO, &["110"]).await,
            [end],
            "{package}"
        );
    }
}

#[tokio::test]
async fn rep_023_a_tagged_transfer_between_cash_accounts_is_not_a_flow() {
    let env = env().await;
    mark_cash_equivalent(&env, "1281").await;
    post(&env, date!(2026 - 03 - 01), "112", "4118", 50_000_000).await;
    let v = voucher(
        "BN",
        date!(2026 - 03 - 10),
        vec![line("1281", "112", 20_000_000), line("6422", "112", 90_000)],
    );
    post_tagged(&env, &v, "23").await;
    assert_eq!(
        vals(&env, "B03", FROM, TO, &["02", "23", "45", "70"]).await,
        [0, -90_000, 0, 49_910_000]
    );
}

#[tokio::test]
async fn rep_024_opening_cash_comes_from_the_ledger() {
    for (package, cash, bank) in [
        ("VN-TT99-2026", "111", "112"),
        ("VN-TT133-2016", "1111", "1121"),
    ] {
        let env = env_of(package, false).await;
        let op = |account, side: &str, amount| OpeningLineInput {
            account,
            side: side.into(),
            amount,
            object_id: None,
            currency: None,
            original: None,
            rate: None,
        };
        let (c, b, e) = (
            env.account(cash).await,
            env.account(bank).await,
            env.account("4118").await,
        );
        env.db
            .closing_ops()
            .set_opening(
                &env.admin,
                &[
                    op(c, "debit", 1_000_000),
                    op(b, "debit", 9_000_000),
                    op(e, "credit", 10_000_000),
                ],
            )
            .await
            .unwrap();
        for s in ["B03", "B03G"] {
            assert_eq!(
                vals(&env, s, FROM, TO, &["50", "60", "70"]).await,
                [0, 10_000_000, 10_000_000]
            );
        }
        post(&env, date!(2026 - 02 - 10), bank, cash, 3_000_000).await;
        post(&env, date!(2026 - 02 - 11), bank, "711", 500_000).await;
        for s in ["B03", "B03G"] {
            assert_eq!(
                vals(&env, s, FROM, TO, &["50", "60", "70"]).await,
                [500_000, 10_000_000, 12_500_000],
                "{package} {s}"
            );
            assert_eq!(
                vals(&env, s, date!(2026 - 03 - 01), TO, &["50", "60", "70"]).await,
                [0, 10_500_000, 12_500_000],
                "{package} {s} kỳ sau"
            );
        }
    }
}

#[tokio::test]
async fn rep_024_saved_comparatives_without_line_60_still_show_it() {
    let env = env().await;
    let input = vab_app::comparative::ComparativeInput {
        statement: "B03".into(),
        from: date!(2025 - 01 - 01),
        to: date!(2025 - 12 - 31),
        note: String::new(),
        figures: [("01", 5_000_000), ("61", 100_000), ("70", 7_100_000)]
            .into_iter()
            .map(|(code, amount)| vab_app::comparative::ComparativeFigure {
                code: code.into(),
                amount,
            })
            .collect(),
    };
    env.db
        .comparative()
        .save_comparative(&env.admin, &input)
        .await
        .unwrap();
    let cat = env.db.rule_catalog().await.unwrap();
    let r = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    let prev = |c: &str| r.rows.iter().find(|x| x.code == c).unwrap().values[1];
    assert_eq!(
        (prev("50"), prev("60"), prev("70")),
        (5_000_000, 2_000_000, 7_100_000)
    );
}

#[tokio::test]
async fn rep_025_paid_accrued_interest_is_a_borrowing_cost_paid() {
    for (package, bank) in [("VN-TT99-2026", "112"), ("VN-TT133-2016", "1121")] {
        let env = env_of(package, false).await;
        let nh = env.object("NH1", "supplier").await;
        let kt = env.object("KT1", "supplier").await;
        let with = |dr: &str, cr: &str, amount, obj| {
            let mut l = line(dr, cr, amount);
            if dr == "335" {
                l.debit_object = Some(obj);
            } else {
                l.credit_object = Some(obj);
            }
            l
        };
        let env = &env;
        let put = |d, l| async move {
            env.db
                .save_and_post(&env.admin, &voucher("PKT", d, vec![l]), None)
                .await
                .unwrap_or_else(|e| panic!("{e:?}"));
        };
        post(env, date!(2026 - 01 - 02), bank, "4118", 50_000_000).await;
        put(date!(2026 - 01 - 31), with("6351", "335", 800_000, nh)).await;
        put(date!(2026 - 01 - 31), with("6422", "335", 3_000_000, kt)).await;
        let jan = (FROM, date!(2026 - 01 - 31));
        assert_eq!(
            vals(env, "B03G", jan.0, jan.1, &["06", "11", "14", "20", "45"]).await,
            [800_000, 3_000_000, 0, 0, 0],
            "{package}"
        );
        put(date!(2026 - 02 - 10), with("335", bank, 800_000, nh)).await;
        put(date!(2026 - 02 - 12), with("335", bank, 3_000_000, kt)).await;
        let feb = (date!(2026 - 02 - 01), date!(2026 - 02 - 28));
        assert_eq!(
            vals(env, "B03G", feb.0, feb.1, &["11", "14", "20", "45"]).await,
            [-3_000_000, -800_000, -3_800_000, 0],
            "{package}"
        );
        assert_eq!(
            vals(env, "B03", feb.0, feb.1, &["02", "04", "20", "45"]).await,
            [-3_000_000, -800_000, -3_800_000, 0],
            "{package}"
        );
        assert_eq!(
            vals(env, "B03G", FROM, TO, &["06", "11", "14", "20", "45"]).await,
            [800_000, 0, -800_000, -3_800_000, 0],
            "{package}"
        );
    }
}

#[tokio::test]
async fn rep_025_interest_paid_from_a_loan_contract_is_recognised() {
    let env = env().await;
    env.object("NH1", "supplier").await;
    post(&env, date!(2026 - 01 - 02), "112", "4118", 50_000_000).await;
    post(&env, date!(2026 - 01 - 31), "6428", "335", 3_000_000).await;
    let k = env
        .db
        .loans()
        .create_loan(&env.admin, &loan("KU1"))
        .await
        .unwrap();
    draw_and_accrue(&env, k.id).await;
    let pay = serde_json::from_value(serde_json::json!({
        "kind": "settle", "date": "2026-03-05", "cash_account": "112", "principal": 10_000_000, "accrued": 767_123
    }))
    .unwrap();
    env.db
        .loans()
        .create_loan_voucher(&env.admin, k.id, &pay)
        .await
        .unwrap();
    post(&env, date!(2026 - 03 - 06), "335", "112", 3_000_000).await;
    assert_eq!(
        vals(&env, "B03G", FROM, TO, &["11", "14", "33", "34", "45"]).await,
        [0, -767_123, 100_000_000, -10_000_000, 0]
    );
    assert_eq!(
        vals(&env, "B03", FROM, TO, &["02", "04", "33", "34", "45"]).await,
        [-3_000_000, -767_123, 100_000_000, -10_000_000, 0]
    );
}

#[tokio::test]
async fn rep_025_a_mixed_335_needs_a_sign() {
    let env = env().await;
    post(&env, date!(2026 - 01 - 02), "112", "4118", 50_000_000).await;
    post(&env, date!(2026 - 01 - 31), "6351", "335", 800_000).await;
    post(&env, date!(2026 - 01 - 31), "6428", "335", 3_000_000).await;
    post(&env, date!(2026 - 02 - 12), "335", "112", 1_000_000).await;
    let codes_g = ["11", "14", "45"];
    let codes_d = ["02", "04", "45"];
    assert_eq!(
        vals(&env, "B03G", FROM, TO, &codes_g).await,
        [2_000_000, 0, 0]
    );
    assert_eq!(
        vals(&env, "B03", FROM, TO, &codes_d).await,
        [-1_000_000, 0, 0]
    );
    let v = voucher(
        "BN",
        date!(2026 - 02 - 10),
        vec![line("335", "112", 800_000)],
    );
    post_tagged(&env, &v, "04").await;
    assert_eq!(
        vals(&env, "B03G", FROM, TO, &codes_g).await,
        [2_000_000, -800_000, 0]
    );
    assert_eq!(
        vals(&env, "B03", FROM, TO, &codes_d).await,
        [-1_000_000, -800_000, 0]
    );
    let env = env_of("VN-TT99-2026", false).await;
    add_child(&env, "335", "3351", "Lãi vay phải trả").await;
    add_child(&env, "335", "3358", "Chi phí phải trả khác").await;
    post(&env, date!(2026 - 01 - 02), "112", "4118", 50_000_000).await;
    post(&env, date!(2026 - 01 - 31), "6351", "3351", 800_000).await;
    post(&env, date!(2026 - 01 - 31), "6428", "3358", 3_000_000).await;
    post(&env, date!(2026 - 02 - 10), "3351", "112", 500_000).await;
    post(&env, date!(2026 - 02 - 11), "3358", "112", 1_000_000).await;
    assert_eq!(
        vals(&env, "B03G", FROM, TO, &codes_g).await,
        [2_000_000, -500_000, 0]
    );
    assert_eq!(
        vals(&env, "B03", FROM, TO, &codes_d).await,
        [-1_000_000, -500_000, 0]
    );
}
