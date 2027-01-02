use time::macros::date;
use vab_app::input::VoucherInput;
use vab_domain::tax::{InvoiceInfo, LineTax, TaxDirection, TaxRole};
use vab_domain::*;
use vab_store_sqlite::Db;
use vab_testkit::*;

pub fn invoice(dir: TaxDirection, number: &str) -> InvoiceInfo {
    InvoiceInfo {
        direction: dir,
        kind: "gtgt".into(),
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: number.into(),
        date: date!(2026 - 03 - 05),
        authority_code: None,
        party_tax_code: "0309876543".into(),
        party_name: "Bên kia".into(),
        party_address: String::new(),
    }
}

pub fn purchase(number: &str, base: i64, obj: ObjectId, d: time::Date) -> VoucherInput {
    let mut goods = line("156", "331", base);
    goods.credit_object = Some(obj);
    goods.tax = Some(LineTax {
        role: TaxRole::Goods,
        group: "g1".into(),
        vat_code: Some("10".into()),
        manual: false,
        invoice: Some(invoice(TaxDirection::Input, number)),
    });
    let mut vat = line("1331", "331", base / 10);
    vat.credit_object = Some(obj);
    vat.tax = Some(LineTax {
        role: TaxRole::Vat,
        group: "g1".into(),
        vat_code: None,
        manual: false,
        invoice: None,
    });
    voucher("PKT", d, vec![goods, vat])
}

#[tokio::test]
async fn a_v1_file_is_backed_up_then_migrated_and_stays_valid() {
    let env = env().await;
    let supplier = env.object("NCC1", "supplier").await;
    env.db
        .save_and_post(
            &env.admin,
            &purchase("0000001", 1_000_000, supplier, date!(2026 - 03 - 05)),
            None,
        )
        .await
        .unwrap();
    {
        let mut c = env.db.write_conn().await.unwrap();
        for t in ["ledger_line", "voucher_line"] {
            for k in [
                "department",
                "expense_item",
                "project",
                "contract",
                "cost_object",
                "statistic",
            ] {
                if t == "ledger_line" {
                    sqlx::query(sqlx::AssertSqlSafe(format!(
                        "DROP INDEX ledger_line_dim_{k}"
                    )))
                    .execute(&mut *c)
                    .await
                    .unwrap();
                }
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "ALTER TABLE {t} DROP COLUMN dim_{k}"
                )))
                .execute(&mut *c)
                .await
                .unwrap();
            }
        }
        for q in crate::hoan_thien::WITHOUT_0073
            .iter()
            .chain(&crate::hoan_thien::WITHOUT_0072)
            .chain(&crate::hoan_thien::WITHOUT_0069)
            .chain(&crate::hoan_thien::WITHOUT_0068)
        {
            sqlx::query(*q).execute(&mut *c).await.unwrap();
        }
        for q in [
            "DROP TABLE stock_doc_line_source",
            "DROP TABLE bank_stmt_balance",
            "DROP TABLE einv_skip",
            "DROP TABLE user_pref",
            "DROP INDEX stock_move_doc",
            "DROP INDEX stock_move_date",
            "ALTER TABLE stock_move DROP COLUMN doc_id",
            "ALTER TABLE stock_move DROP COLUMN ord",
            "ALTER TABLE stock_move DROP COLUMN lot_no",
            "ALTER TABLE stock_move DROP COLUMN expiry",
            "DROP TABLE stock_doc",
            "DROP TABLE stock_reason",
            "DROP TABLE stock_count_resolution",
            "DROP TABLE stock_count_line",
            "DROP TABLE stock_count",
            "DROP TABLE stock_provision_line",
            "DROP TABLE stock_provision",
            "DROP TABLE item_norm",
            "DELETE FROM number_rule WHERE code IN ('NK','XK','CK','KK')",
            "DROP INDEX voucher_reversal_of",
            "ALTER TABLE voucher DROP COLUMN reversal_of",
            "DROP TABLE voucher_snapshot",
            "DROP INDEX voucher_cancelled",
            "ALTER TABLE voucher DROP COLUMN cancelled_no",
            "ALTER TABLE voucher DROP COLUMN cancelled_at",
            "ALTER TABLE voucher DROP COLUMN cancelled_by",
            "ALTER TABLE voucher DROP COLUMN cancel_reason",
            "ALTER TABLE voucher DROP COLUMN copied_from",
            "DROP TABLE ai_draft",
            "DROP TABLE ai_preview",
            "DROP TABLE ai_tool_call",
            "DROP TABLE ai_turn",
            "DROP TABLE ai_file",
            "DROP TABLE ai_message",
            "DROP TABLE ai_conversation",
            "DROP TABLE ai_skill_file",
            "DROP TABLE ai_skill",
            "DROP TABLE ai_plugin",
            "DROP TABLE ai_memory",
            "DROP TABLE ai_setting",
            "DROP TABLE account_pair_rule",
            "ALTER TABLE trade_doc DROP COLUMN settle_account",
            "ALTER TABLE trade_adjust_doc DROP COLUMN settle_account",
            "DELETE FROM role_grant WHERE function = 'account_override'",
            "DROP TABLE custody_line",
            "DROP TABLE custody_doc",
            "DROP TABLE stock_transit_line",
            "DELETE FROM number_rule WHERE code IN ('GN','GX')",
            "DROP TABLE stage_run_line",
            "DROP TABLE stage_run_cost",
            "DROP TABLE stage_run_step",
            "DROP TABLE stage_run",
            "DROP TABLE stage_step",
            "DROP TABLE stage_route",
            "DROP TABLE overhead_target",
            "DROP TABLE overhead_source",
            "DROP TABLE overhead_run",
            "DROP TABLE loan_interest",
            "DROP TABLE loan_voucher",
            "DROP TABLE loan_rate",
            "DROP TABLE cash_plan",
            "DROP TABLE bank_rule",
            "DROP TABLE bank_match_book",
            "DROP TABLE bank_match",
            "DROP TABLE advance_settlement_item",
            "DROP TABLE advance_settlement",
            "DROP TABLE cost_alloc_line",
            "DROP TABLE cost_alloc_cost",
            "DROP TABLE cost_alloc",
            "DROP TABLE comparative_figure",
            "DROP TABLE comparative_set",
            "DROP TABLE retro_adjustment",
            "DROP TABLE fx_issue_pick",
            "DROP TABLE contract_stage",
            "DROP TABLE contract_info",
            "DROP TABLE loan_installment",
            "DROP TABLE loan_contract",
            "DROP TABLE deferred_revenue_run",
            "DROP TABLE deferred_revenue",
            "DROP TABLE opening_wip",
            "DROP TABLE jobcost_output",
            "DROP TABLE production_order_line",
            "DROP TABLE production_order",
            "ALTER TABLE stock_move DROP COLUMN dims",
            "DROP TABLE dim_category",
            "DROP TABLE dim_budget",
            "DROP TABLE voucher_cash_item",
            "DROP TABLE cash_item",
            "DROP TRIGGER voucher_branch_default",
            "DROP TABLE user_branch",
            "DROP TABLE branch",
            "DROP INDEX voucher_branch",
            "DROP INDEX voucher_line_credit_object",
            "DROP INDEX voucher_line_credit_account",
            "ALTER TABLE voucher DROP COLUMN branch_id",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(q.to_owned()))
                .execute(&mut *c)
                .await
                .unwrap();
        }
        sqlx::query("ALTER TABLE account DROP COLUMN dim_required")
            .execute(&mut *c)
            .await
            .unwrap();
        for t in [
            "view_template",
            "view_template_history",
            "view_template_default",
            "vat_period_change",
            "app_setting",
            "accounting_policy",
            "dimension_value",
            "bank_account",
            "cash_count",
            "cash_count_denom",
            "order_doc",
            "order_line",
            "order_link",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE {t}")))
                .execute(&mut *c)
                .await
                .unwrap();
        }
        for t in [
            "purchase_cost_alloc",
            "purchase_cost",
            "transit_arrival_line",
            "transit_arrival",
            "invoice_receipt_line",
            "invoice_receipt",
            "voucher_due",
            "asset_disposal_voucher",
            "debt_offset",
            "opening_invoice",
            "catalog_merge",
            "slip_request",
            "trade_input",
            "asset_increase",
            "catalog_ext",
            "catalog_list",
            "pit_authorization",
            "report_signers",
            "review_item",
            "report_note_text_interim",
            "report_note_text",
            "tax_return",
            "jobcost_line",
            "jobcost_run",
            "assembly_line",
            "assembly",
            "asset_count_extra",
            "asset_count_line",
            "asset_count",
            "asset_revalue",
            "asset_output",
            "asset_upgrade",
            "asset_disposal_doc",
            "asset_transfer",
            "recurring_run",
            "recurring_voucher",
            "bank_stmt",
            "cash_control",
            "prodcost_output",
            "prodcost_line",
            "prodcost_run",
            "cit_loss_use",
            "cit_loss",
            "cit_run",
            "cit_adjustment",
            "cit_setting",
            "invoice_line",
            "trade_adjust_tax",
            "trade_adjust_doc",
            "object_role",
            "trade_line",
            "einv_inbox",
            "einv_item_map",
            "trade_doc",
            "payroll_deduction",
            "payroll_payment_line",
            "payroll_payment",
            "payroll_line",
            "payroll_run",
            "payroll_param",
            "attendance",
            "dependent",
            "employee_leave",
            "employee",
            "payroll_setting",
            "vat_offset",
            "asset_run",
            "asset",
            "stock_issue_lot",
            "stocktake",
            "stock_move",
            "stock_item",
            "warehouse",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE {t}")))
                .execute(&mut *c)
                .await
                .unwrap();
        }
        sqlx::query("UPDATE meta SET value = '1' WHERE key = 'schema_version'")
            .execute(&mut *c)
            .await
            .unwrap();
    }
    env.db.close().await;
    let path = env.dir.join("test.vab");
    let db = Db::open_file(&path).await.expect("migrates");
    let backups: Vec<String> = std::fs::read_dir(vab_store_sqlite::backup::backups_dir(&env.dir))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups.iter().any(|n| n.contains("before-migrate-v1")),
        "{backups:?}"
    );
    let rows: (i64, i64) = {
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_as("SELECT COUNT(*), SUM(role = 'goods') FROM invoice_line")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(
        rows,
        (2, 1),
        "rebuilt from the stored JSON of the old voucher"
    );
    let v: (String,) = {
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_as("SELECT value FROM meta WHERE key = 'schema_version'")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(v.0, vab_store_sqlite::SCHEMA_VERSION.to_string());
    assert!(db.verify().await.unwrap().ok());
    db.close().await;
    let bk = backups
        .iter()
        .find(|n| n.contains("before-migrate-v1"))
        .unwrap();
    let copy = env.dir.join("copy.vab");
    std::fs::copy(
        vab_store_sqlite::backup::backups_dir(&env.dir).join(bk),
        &copy,
    )
    .unwrap();
    let again = Db::open_file(&copy).await.unwrap();
    assert!(again.verify().await.unwrap().ok());
    again.close().await;
}

#[tokio::test]
async fn a_v1_file_with_no_tax_lines_also_migrates() {
    let dir = temp_dir("v1-empty");
    let path = dir.join("old.vab");
    let d = Db::create_file_at_version(&path, 1).await.unwrap();
    d.close().await;
    let db = Db::open_file(&path).await.unwrap();
    let n: (i64,) = {
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_as("SELECT COUNT(*) FROM invoice_line")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(n.0, 0);
    db.close().await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_same_input_invoice_twice_warns_but_does_not_block() {
    let env = env().await;
    let supplier = env.object("NCC1", "supplier").await;
    let first = env
        .db
        .save_and_post(
            &env.admin,
            &purchase("0000007", 2_000_000, supplier, date!(2026 - 03 - 05)),
            None,
        )
        .await
        .unwrap();
    assert!(first.warnings.is_empty());
    let second = env
        .db
        .save_voucher(
            &env.admin,
            None,
            &purchase("0000007", 2_000_000, supplier, date!(2026 - 03 - 06)),
            None,
        )
        .await
        .unwrap();
    assert!(
        second.warnings.iter().any(|w| w.code == "invoice_duplicate"
            && w.message.contains(first.voucher.voucher_no.as_str())),
        "{:?}",
        second.warnings
    );
    let other = env
        .db
        .save_voucher(
            &env.admin,
            None,
            &purchase("0000008", 1_000_000, supplier, date!(2026 - 03 - 06)),
            None,
        )
        .await
        .unwrap();
    assert!(other.warnings.is_empty());
    env.db
        .delete_voucher(&env.admin, second.voucher.id)
        .await
        .unwrap();
    env.db
        .voucher_action(
            &env.admin,
            first.voucher.id,
            vab_domain::workflow::WorkflowAction::Cancel,
            "sai",
            None,
        )
        .await
        .unwrap();
    let third = env
        .db
        .save_voucher(
            &env.admin,
            None,
            &purchase("0000007", 2_000_000, supplier, date!(2026 - 03 - 07)),
            None,
        )
        .await
        .unwrap();
    assert!(third.warnings.is_empty(), "{:?}", third.warnings);
}

#[tokio::test]
async fn an_unreadable_data_file_gets_a_specific_message() {
    let dir = temp_dir("unreadable");
    let path = dir.join("hong.vab");
    std::fs::write(&path, vec![0u8; 4096]).unwrap();
    let e = Db::open_file(&path).await.map(|_| ()).unwrap_err();
    assert_eq!(e.code, "data_unreadable");
    assert!(e.message_vi.contains(".vab-wal"), "{}", e.message_vi);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn two_upgrades_in_the_same_minute_both_keep_a_backup() {
    for tag in ["twice-a", "twice-b"] {
        let dir = temp_dir(tag);
        let path = dir.join("same-name.vab");
        let d = Db::create_file_at_version(&path, 1).await.unwrap();
        d.close().await;
        let db = Db::open_file(&path).await.expect("migrates");
        assert!(db.verify().await.unwrap().ok());
        db.close().await;
    }
    let names: Vec<String> = std::fs::read_dir(std::env::temp_dir().join("backups"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("same-name-") && n.contains("before-migrate-v1"))
        .collect();
    assert!(names.len() >= 2, "{names:?}");
}
