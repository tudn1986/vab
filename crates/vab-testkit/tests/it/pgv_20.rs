use crate::stock_docs::{line, setup, slip};
use std::collections::BTreeSet;
use time::Date;
use time::macros::date;
use vab_app::AppError;
use vab_app::deferred::*;
use vab_app::input::{NewAccountInput, OpeningLineInput};
use vab_app::stock::*;
use vab_testkit::*;

async fn open_child(
    env: &TestEnv,
    parent: &str,
    code: &str,
    on: Option<Date>,
) -> Result<(), AppError> {
    env.db
        .catalog_ops()
        .add_account(
            &env.admin,
            &NewAccountInput {
                code: code.into(),
                name: format!("TK {code}"),
                parent: env.account(parent).await,
                policy_note: "kiểm thử".into(),
                move_balance: on,
            },
        )
        .await
        .map(|_| ())
}

async fn item(env: &TestEnv, code: &str, inventory: &str) {
    env.db
        .stock()
        .add_stock_item(
            &env.admin,
            &NewStockItemInput {
                code: code.into(),
                name: format!("Hàng {code}"),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: inventory.into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .expect("item");
}

async fn receive(env: &TestEnv, item: &str, d: Date) {
    env.db
        .stock()
        .stock_receipt(
            &env.admin,
            &StockReceiptInput {
                item: item.into(),
                warehouse: "K1".into(),
                date: d,
                qty: "10".into(),
                amount: 1_000_000,
                counter_account: "111".into(),
                object_code: None,
                memo: String::new(),
                inventory_account: None,
            },
            None,
        )
        .await
        .expect("receipt");
}

async fn issue(env: &TestEnv, item: &str, d: Date) {
    env.db
        .stock()
        .stock_issue(
            &env.admin,
            &StockIssueInput {
                item: item.into(),
                warehouse: "K1".into(),
                date: d,
                qty: "2".into(),
                memo: String::new(),
                lots: vec![],
                inventory_account: None,
                debit_account: None,
            },
        )
        .await
        .expect("issue");
}

async fn cost(env: &TestEnv, to: Date) {
    env.db
        .stock()
        .stock_costing_post(&env.admin, to)
        .await
        .expect("costing");
}

async fn book(env: &TestEnv, account: &str, d: Date) -> (i64, i64) {
    env.db
        .stock()
        .stock_reconciliation(&env.admin, d)
        .await
        .expect("reconciliation")
        .into_iter()
        .find(|r| r.account == account)
        .map_or((0, 0), |r| (r.ledger, r.sub_ledger))
}

async fn count(env: &TestEnv, sql: &'static str) -> i64 {
    let mut c = env.db.write_conn().await.unwrap();
    let (n,): (i64,) = sqlx::query_as(sql).fetch_one(&mut *c).await.unwrap();
    n
}

async fn run(env: &TestEnv, sql: &'static str) {
    let mut c = env.db.write_conn().await.unwrap();
    sqlx::raw_sql(sql).execute(&mut *c).await.expect(sql);
}

#[tokio::test]
async fn rep_001_stock_follows_the_child_account_and_earlier_periods_keep_the_old_one() {
    for (parent, child) in [
        ("152", "1521"),
        ("155", "1551"),
        ("156", "1561"),
        ("157", "1571"),
    ] {
        let env = setup().await;
        let a = &env.admin;
        item(&env, "T1", parent).await;
        receive(&env, "T1", date!(2026 - 01 - 05)).await;
        issue(&env, "T1", date!(2026 - 01 - 08)).await;
        cost(&env, date!(2026 - 01 - 08)).await;
        issue(&env, "T1", date!(2026 - 01 - 10)).await;

        open_child(&env, parent, child, Some(date!(2026 - 01 - 31)))
            .await
            .unwrap_or_else(|e| panic!("{child}: {e}"));
        issue(&env, "T1", date!(2026 - 02 - 05)).await;
        cost(&env, date!(2026 - 02 - 28)).await;

        let nets = env.nets().await;
        assert_eq!(nets.get("632").copied(), Some(600_000), "{child}");
        assert_eq!(nets.get(child).copied(), Some(400_000), "{child}");
        assert_eq!(nets.get(parent).copied().unwrap_or(0), 0, "{child}");
        for d in [
            date!(2026 - 01 - 07),
            date!(2026 - 01 - 09),
            date!(2026 - 01 - 30),
            date!(2026 - 01 - 31),
            date!(2026 - 02 - 28),
        ] {
            for account in [parent, child] {
                let (ledger, sub) = book(&env, account, d).await;
                assert_eq!(ledger, sub, "TK {account} đến {d}");
            }
        }
        assert_eq!(book(&env, parent, date!(2026 - 01 - 07)).await.1, 1_000_000);
        assert_eq!(book(&env, child, date!(2026 - 02 - 28)).await.1, 400_000);

        let card = env.db.stock().stock_card(a, "T1", None).await.unwrap();
        let accounts: Vec<(&str, &str)> = card
            .iter()
            .map(|l| {
                (
                    l.movement.inventory_account.as_str(),
                    l.contra_account.as_str(),
                )
            })
            .collect();
        assert_eq!(
            accounts,
            vec![
                (parent, "111"),
                (parent, "632"),
                (child, "632"),
                (child, "632")
            ],
            "{child}"
        );
        let lines = env
            .db
            .stock_doc()
            .stock_doc_lines(a, date!(2026 - 01 - 01), date!(2026 - 02 - 28), None)
            .await
            .unwrap();
        assert_eq!(
            (
                lines[0].debit_account.as_str(),
                lines[1].credit_account.as_str(),
                lines[3].credit_account.as_str()
            ),
            (parent, parent, child),
            "{child}"
        );
        for (to, want) in [
            (date!(2026 - 01 - 30), parent),
            (date!(2026 - 02 - 28), child),
        ] {
            let rows = env
                .db
                .stock()
                .stock_summary(a, date!(2026 - 01 - 01), to, Some("T1"), None)
                .await
                .unwrap();
            assert_eq!(rows[0].account, want, "đến {to}");
        }
        env.verify_clean().await;
    }
}

#[tokio::test]
async fn rep_001_a_stock_book_that_differs_from_the_ledger_stops_the_move() {
    let env = setup().await;
    receive(&env, "H1", date!(2026 - 01 - 05)).await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 01 - 06),
                vec![vab_testkit::line("156", "111", 50_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let e = open_child(&env, "156", "1561", Some(date!(2026 - 01 - 31)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "account_move_stock_mismatch");
    assert!(e.message_vi.contains("50.000 đồng"), "{}", e.message_vi);
    assert_eq!(
        count(&env, "SELECT COUNT(*) FROM account WHERE code = '1561'").await,
        0
    );
    assert_eq!(
        count(
            &env,
            "SELECT COUNT(*) FROM stock_item WHERE inventory_account = '1561'"
        )
        .await
            + count(
                &env,
                "SELECT COUNT(*) FROM stock_move WHERE inventory_account = '1561'"
            )
            .await,
        0
    );
    assert_eq!(env.nets().await["156"], 1_050_000);
}

#[tokio::test]
async fn rep_001_opening_stock_still_agrees_with_the_opening_entry() {
    let env = setup().await;
    let a = &env.admin;
    let mut lines = Vec::new();
    for (account, side) in [("156", "debit"), ("4118", "credit")] {
        lines.push(OpeningLineInput {
            account: env.account(account).await,
            side: side.into(),
            amount: 500_000,
            object_id: None,
            currency: None,
            original: None,
            rate: None,
        });
    }
    env.db
        .closing_ops()
        .set_opening(a, &lines)
        .await
        .expect("opening");
    env.db
        .stock()
        .stock_opening(
            a,
            &StockOpeningInput {
                item: "H1".into(),
                warehouse: "K1".into(),
                date: date!(2026 - 01 - 01),
                qty: "5".into(),
                amount: 500_000,
                memo: String::new(),
                replace: false,
            },
        )
        .await
        .expect("stock opening");
    open_child(&env, "156", "1561", Some(date!(2026 - 01 - 31)))
        .await
        .expect("1561");
    assert_eq!(
        count(
            &env,
            "SELECT COUNT(*) FROM stock_move WHERE kind = 'opening' AND inventory_account = '1561' AND inventory_account_was = '156'"
        )
        .await,
        1
    );
    let view = env.db.closing_ops().get_opening(a).await.unwrap();
    assert!(
        view.checks
            .iter()
            .any(|c| c.key == "stock:156" && c.difference == 0),
        "{:?}",
        view.checks
            .iter()
            .map(|c| (&c.key, c.difference))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn gl_015_settings_and_unfinished_work_move_to_the_child_account() {
    let env = setup().await;
    let a = &env.admin;
    let mut draft = slip(
        "issue",
        "XK_KHAC",
        date!(2026 - 01 - 09),
        vec![vab_app::stock_doc::StockDocLineInput {
            account: Some("1388".into()),
            ..line("H1", "1", None)
        }],
    );
    draft.account = Some("1388".into());
    draft.post = false;
    env.db
        .stock_doc()
        .stock_doc_create(a, &draft, None)
        .await
        .expect("draft slip");
    run(
        &env,
        "INSERT INTO stock_reason (code, kind, name, account, sort) VALUES ('T_X', 'issue', 'thử', '1388', 99);
         INSERT INTO cash_count (year, seq, count_date, gl_account, status, counted, surplus_account, shortage_account, created_by, created_at)
           VALUES (2026, 1, '2026-01-05', '1388', 'draft', 0, '1388', '1388', 'admin', '2026-01-05T00:00:00Z'),
                  (2026, 2, '2026-01-06', '1388', 'cancelled', 0, '1388', '1388', 'admin', '2026-01-06T00:00:00Z');
         INSERT INTO assembly (kind, year, seq, doc_no, doc_date, status, transit_account, extra_account, created_by, created_at)
           VALUES ('assemble', 2026, 1, 'LR1', '2026-01-05', 'open', '1388', '1388', 'admin', '2026-01-05T00:00:00Z'),
                  ('assemble', 2026, 2, 'LR2', '2026-01-05', 'cancelled', '1388', '1388', 'admin', '2026-01-05T00:00:00Z');
         INSERT OR REPLACE INTO cit_setting (id, rate_bp, acct_expense, acct_payable) VALUES (1, 2000, '1388', '1388');
         UPDATE accounting_policy SET value = '1388' WHERE key = 'opening_unbalanced';
         INSERT INTO bank_stmt_balance (account, as_of, balance, updated_by, updated_at) VALUES ('1388', '2026-01-31', 5, 'admin', '2026-01-31T00:00:00Z');
         INSERT INTO opening_wip (dim_id, account, material) VALUES (x'00000000000000000000000000000001', '1388', 7);
         INSERT INTO catalog_list (list, code, name, data, updated_at) VALUES
           ('asset_category', 'TS', 'x', '{\"cost_account\":\"1388\",\"dep_account\":\"1388\",\"expense_account\":\"1388\"}', '2026-01-01'),
           ('tool_category', 'CC', 'x', '{\"account\":\"1388\",\"expense_account\":\"1388\"}', '2026-01-01');
         INSERT INTO catalog_ext (kind, key, data, updated_at, updated_by) VALUES
           ('item', 'H1', '{\"revenue_account\":\"1388\",\"discount_account\":\"1388\",\"return_account\":\"1388\"}', '2026-01-01', 'admin'),
           ('warehouse', 'K1', '{\"account\":\"1388\"}', '2026-01-01', 'admin'),
           ('company', 'closing', '{\"pairs\":[{\"from\":[\"621\"],\"to\":\"1388\",\"memo\":\"x\"}]}', '2026-01-01', 'admin');
         INSERT INTO recurring_voucher (code, name, voucher_type, day_of_month, start_month, template, created_by, created_at)
           SELECT 'DK', 'x', 'PKT', 1, '2026-01', json_object('memo', '', 'object_id', NULL, 'currency', NULL,
             'lines', json_array(json_object('debit_code', '1388', 'credit_code', '111', 'amount', 1),
               json_object('credit_account', lower(substr(hex(id), 1, 8) || '-' || substr(hex(id), 9, 4) || '-'
                 || substr(hex(id), 13, 4) || '-' || substr(hex(id), 17, 4) || '-' || substr(hex(id), 21)), 'amount', 1)),
             'invoice', json_object('vat_code', '10', 'vat_account', '1388', 'party_name', 'x')), 'admin', '2026-01-01T00:00:00Z'
           FROM account WHERE code = '1388';",
    )
    .await;

    open_child(&env, "1388", "13881", None)
        .await
        .expect("13881");

    for (want, sql) in [
        (
            1,
            "SELECT COUNT(*) FROM stock_doc WHERE json_extract(input, '$.account') = '13881' AND json_extract(input, '$.lines[0].account') = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM stock_reason WHERE code = 'T_X' AND account = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM cash_count WHERE status = 'draft' AND gl_account = '13881' AND surplus_account = '13881' AND shortage_account = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM cash_count WHERE status = 'cancelled' AND gl_account = '1388'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM assembly WHERE status = 'open' AND transit_account = '13881' AND extra_account = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM assembly WHERE status = 'cancelled' AND transit_account = '1388'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM cit_setting WHERE acct_expense = '13881' AND acct_payable = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM accounting_policy WHERE key = 'opening_unbalanced' AND value = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM bank_stmt_balance WHERE account = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM opening_wip WHERE account = '13881'",
        ),
        (
            2,
            "SELECT COUNT(*) FROM catalog_list WHERE code IN ('TS', 'CC') AND instr(data, '\"1388\"') = 0 AND instr(data, '\"13881\"') > 0",
        ),
        (
            3,
            "SELECT COUNT(*) FROM catalog_ext WHERE key IN ('H1', 'K1', 'closing') AND instr(data, '\"1388\"') = 0 AND instr(data, '\"13881\"') > 0",
        ),
        (
            1,
            "SELECT COUNT(*) FROM recurring_voucher WHERE json_extract(template, '$.lines[0].debit_code') = '13881' AND json_extract(template, '$.invoice.vat_account') = '13881'",
        ),
        (
            1,
            "SELECT COUNT(*) FROM recurring_voucher r JOIN account a ON a.code = '13881' WHERE replace(json_extract(r.template, '$.lines[1].credit_account'), '-', '') = lower(hex(a.id))",
        ),
    ] {
        assert_eq!(count(&env, sql).await, want, "{sql}");
    }
}

fn deferred(code: &str, account: &str) -> DeferredRevenueInput {
    DeferredRevenueInput {
        code: code.into(),
        name: format!("Khoản {code}"),
        object_code: String::new(),
        deferred_account: account.into(),
        revenue_account: "511".into(),
        amount: 120_000_000,
        months: 12,
        start_month: "2026-01".into(),
        note: String::new(),
        expected_version: None,
    }
}

#[tokio::test]
async fn gl_015_deferred_revenue_keeps_releasing_after_3387_gets_a_child() {
    let env = env().await;
    let a = &env.admin;
    let d = env.db.deferred();
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 01 - 02),
                vec![vab_testkit::line("112", "3387", 120_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let t = d
        .create_deferred_revenue(a, &deferred("DT01", ""))
        .await
        .unwrap();
    d.deferred_run_post(a, "2026-01").await.unwrap();
    open_child(&env, "3387", "33871", Some(date!(2026 - 02 - 01)))
        .await
        .expect("33871");
    let moved = d.deferred_revenue(a, t.id).await.unwrap();
    assert_eq!(moved.deferred_account, "33871");
    assert!(moved.version > t.version);
    d.deferred_run_post(a, "2026-02").await.expect("tháng 2");
    for (as_of, account, rest) in [
        (date!(2026 - 01 - 31), "3387", 110_000_000),
        (date!(2026 - 02 - 28), "33871", 100_000_000),
    ] {
        let ck = d.deferred_check(a, as_of).await.unwrap();
        assert_eq!(
            ck,
            vec![DeferredCheck {
                account: account.into(),
                schedule: rest,
                ledger: rest,
                difference: 0
            }],
            "{as_of}"
        );
    }
}

#[tokio::test]
async fn gl_015_and_web_010_a_posted_item_may_only_move_down_and_checks_its_version() {
    let env = env().await;
    let a = &env.admin;
    let d = env.db.deferred();
    let t = d
        .create_deferred_revenue(a, &deferred("DT02", ""))
        .await
        .unwrap();
    d.deferred_run_post(a, "2026-01").await.unwrap();
    open_child(&env, "3387", "33871", Some(date!(2026 - 01 - 31)))
        .await
        .expect("33871");
    run(
        &env,
        "UPDATE deferred_revenue SET deferred_account = '3387'",
    )
    .await;
    let now = d.deferred_revenue(a, t.id).await.unwrap();
    let with = |account: &str, version: i64| DeferredRevenueInput {
        expected_version: Some(version),
        ..deferred("", account)
    };
    let e = d
        .update_deferred_revenue(a, t.id, &with("33871", now.version - 1))
        .await
        .unwrap_err();
    assert_eq!(e.code, "version_conflict");
    let e = d
        .update_deferred_revenue(a, t.id, &with("3388", now.version))
        .await
        .unwrap_err();
    assert_eq!(e.code, "deferred_has_runs");
    let done = d
        .update_deferred_revenue(a, t.id, &with("33871", now.version))
        .await
        .unwrap();
    assert_eq!(done.deferred_account, "33871");
    assert_eq!(done.version, now.version + 1);
}

const MOVED: &str = "accounting_policy.value app_setting.value assembly.transit_account assembly.extra_account \
    asset.cost_account asset.credit_account asset.expense_account bank_account.gl_account bank_match.account \
    bank_rule.account bank_rule.contra_account bank_stmt.account bank_stmt_balance.account cash_count.gl_account \
    cash_count.surplus_account cash_count.shortage_account catalog_ext.data catalog_list.data cit_setting.acct_expense \
    cit_setting.acct_payable deferred_revenue.deferred_account deferred_revenue.revenue_account einv_item_map.account \
    loan_contract.account loan_contract.interest_account loan_contract.accrual_account opening_wip.account \
    payroll_setting.acct_direct payroll_setting.acct_production payroll_setting.acct_selling payroll_setting.acct_admin \
    payroll_setting.acct_union_due recurring_voucher.template stock_count_line.inventory_account stock_doc.input \
    stock_item.inventory_account stock_item.cogs_account stock_move.debit_account stock_move.inventory_account \
    stock_reason.account fx_closing_rate.account_id fx_reval_exclusion.account_id";

const KEPT: &[(&str, &str)] = &[
    (
        "sổ cái, số dư, chứng từ: số đã ghi giữ TK cũ, chứng từ nháp người dùng tự sửa",
        "account_balance.account_id account_balance.debit account_balance.credit object_balance.account_id \
         object_balance.debit object_balance.credit ledger_line.account_id ledger_line.contra_account_id \
         voucher_line.debit_account voucher_line.credit_account voucher_line.tax_json",
    ),
    (
        "lịch sử của chứng từ, lần tính đã lập: đi theo bút toán ở TK cũ",
        "advance_settlement.advance_account advance_settlement.input asset_increase.source_account \
         asset_revalue.reserve_account asset_transfer.from_account asset_transfer.to_account asset_upgrade.source_account \
         cost_alloc_cost.account cost_alloc_line.account debt_offset.account invoice_receipt.input jobcost_line.account \
         jobcost_run.acct_wip jobcost_run.acct_finished opening_invoice.account overhead_run.acct_wip \
         overhead_run.acct_idle overhead_source.account payroll_payment.account prodcost_line.account \
         prodcost_run.acct_wip prodcost_run.acct_finished purchase_cost.input salary_advance_doc.account \
         stage_run.acct_wip stage_run.acct_finished stage_run_line.account statement_run.params_json \
         statement_run.values_json stock_provision.account trade_adjust_doc.settle_account trade_doc.settle_account \
         trade_input.input fx_reval_line.account_id fx_reval_rate.account_id fx_reval_skip.account_id",
    ),
    (
        "TK mà dòng sổ kho đã ghi, để in lại kỳ trước",
        "stock_move.inventory_account_was",
    ),
    (
        "so theo đầu mã nên đã gồm TK con",
        "account_pair_rule.debit account_pair_rule.credit voucher_type_numbering.debit_prefixes \
         voucher_type_numbering.credit_prefixes",
    ),
    (
        "không chứa mã tài khoản",
        "ai_file.data ai_message.payload ai_preview.payload ai_skill_file.data ai_tool_call.input cash_count.accountant \
         cit_run.accounting_profit contract_info.value custody_line.value einv_inbox.detail_json meta.value \
         report_signers.chief_accountant_name tax_override.value user_pref.value",
    ),
];

#[tokio::test]
async fn gl_015_every_account_column_is_either_moved_or_kept_for_a_reason() {
    let env = env().await;
    let columns: Vec<(String, String)> = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_as(
            "SELECT m.name, p.name FROM main.sqlite_master m JOIN pragma_table_info(m.name) p \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'",
        )
        .fetch_all(&mut *c)
        .await
        .unwrap()
    };
    let holds_account = |c: &str| {
        c.contains("account")
            || c.contains("acct")
            || [
                "debit",
                "credit",
                "template",
                "input",
                "data",
                "value",
                "payload",
                "detail_json",
                "tax_json",
                "params_json",
                "values_json",
                "debit_prefixes",
                "credit_prefixes",
            ]
            .contains(&c)
    };
    let found: BTreeSet<String> = columns
        .iter()
        .filter(|(_, c)| holds_account(c))
        .map(|(t, c)| format!("{t}.{c}"))
        .collect();
    let known: BTreeSet<String> = KEPT
        .iter()
        .map(|(_, list)| *list)
        .chain([MOVED])
        .flat_map(str::split_whitespace)
        .map(str::to_owned)
        .collect();
    let new: Vec<&String> = found.difference(&known).collect();
    let gone: Vec<&String> = known.difference(&found).collect();
    assert!(new.is_empty(), "cột chưa quyết chuyển hay giữ: {new:?}");
    assert!(gone.is_empty(), "cột không còn trong lược đồ: {gone:?}");
}
