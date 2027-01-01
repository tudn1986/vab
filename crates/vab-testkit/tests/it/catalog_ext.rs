use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use std::collections::BTreeMap;
use vab_app::catalog_ext::*;
use vab_app::stock::{NewStockItemInput, NewWarehouseInput};
use vab_testkit::*;

fn data(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[tokio::test]
async fn side_lists_add_edit_delete_and_reject_unknown_lists_and_duplicates() {
    let env = env().await;
    let a = &env.admin;
    let s = env.db.catalog_ext();
    let r = s
        .add_catalog(
            a,
            "payment_term",
            &CatalogListInput {
                code: "N30".into(),
                name: "Thanh toán trong 30 ngày".into(),
                data: data(&[("days", "30")]),
            },
        )
        .await
        .expect("add");
    assert_eq!(r.data["days"], "30");
    assert!(r.active);
    let dup = s
        .add_catalog(
            a,
            "payment_term",
            &CatalogListInput {
                code: "n30".into(),
                name: "Trùng".into(),
                data: BTreeMap::new(),
            },
        )
        .await;
    assert!(dup.is_err(), "trùng mã không phân biệt hoa thường");
    assert!(
        s.add_catalog(
            a,
            "nope",
            &CatalogListInput {
                code: "X".into(),
                name: "X".into(),
                data: BTreeMap::new()
            }
        )
        .await
        .is_err()
    );
    let bad_key = s
        .add_catalog(
            a,
            "unit",
            &CatalogListInput {
                code: "KG".into(),
                name: "Ki lô gam".into(),
                data: data(&[("Bad Key", "1")]),
            },
        )
        .await;
    assert!(bad_key.is_err());
    let u = s
        .update_catalog(
            a,
            "payment_term",
            "N30",
            &CatalogListUpdate {
                name: "Trả sau 30 ngày".into(),
                data: data(&[("days", "30"), ("note", "")]),
                active: false,
            },
        )
        .await
        .expect("update");
    assert_eq!(u.name, "Trả sau 30 ngày");
    assert!(!u.active);
    assert!(!u.data.contains_key("note"), "trường rỗng bị bỏ");
    assert_eq!(s.list_catalog(a, "payment_term").await.unwrap().len(), 1);
    s.delete_catalog(a, "payment_term", "N30")
        .await
        .expect("delete");
    assert!(s.list_catalog(a, "payment_term").await.unwrap().is_empty());
    env.verify_clean().await;
}

#[tokio::test]
async fn extra_info_needs_an_existing_object_item_or_warehouse() {
    let env = env().await;
    let a = &env.admin;
    env.object("KH01", "customer").await;
    let s = env.db.catalog_ext();
    let row = s
        .put_object_ext(
            a,
            "KH01",
            &ExtInput {
                data: data(&[("phone", "0912345678"), ("due_days", "30")]),
            },
        )
        .await
        .expect("object ext");
    assert_eq!(row.key, "KH01");
    assert!(
        s.put_object_ext(
            a,
            "KHONGCO",
            &ExtInput {
                data: BTreeMap::new()
            }
        )
        .await
        .is_err()
    );
    assert!(
        s.put_stock_ext(
            a,
            "item",
            "H1",
            &ExtInput {
                data: BTreeMap::new()
            }
        )
        .await
        .is_err()
    );
    let list = s.list_ext(a, "object").await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].data["phone"], "0912345678");
    s.put_object_ext(
        a,
        "KH01",
        &ExtInput {
            data: data(&[("email", "a@b.vn")]),
        },
    )
    .await
    .unwrap();
    let list = s.list_ext(a, "object").await.unwrap();
    assert_eq!(list[0].data, data(&[("email", "a@b.vn")]));
}

#[tokio::test]
async fn company_info_edits_name_tax_code_address_and_extra_only() {
    let env = env().await;
    let a = &env.admin;
    let s = env.db.catalog_ext();
    let before = s.get_company(a).await.unwrap();
    assert_eq!(before.tax_code, "0101234567");
    let after = s
        .update_company(
            a,
            &CompanyInput {
                name: "Công ty TNHH Thử Nghiệm Mới".into(),
                tax_code: "0101234567-001".into(),
                address: "2 Phố Thử".into(),
                extra: data(&[("director", "Nguyễn Văn A"), ("phone", "024 1234")]),
                foreign_enabled: None,
                expected_version: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(after.name, "Công ty TNHH Thử Nghiệm Mới");
    assert_eq!(after.extra["director"], "Nguyễn Văn A");
    assert_eq!(after.books_start_date, before.books_start_date);
    assert!(
        s.update_company(
            a,
            &CompanyInput {
                name: "X".into(),
                tax_code: "ABC".into(),
                address: String::new(),
                extra: BTreeMap::new(),
                foreign_enabled: None,
                expected_version: None,
            }
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn number_rules_are_listed_with_their_voucher_types() {
    let env = env().await;
    let rules = env
        .db
        .catalog_ext()
        .list_number_rules(&env.admin)
        .await
        .unwrap();
    assert!(!rules.is_empty());
    assert!(rules.iter().any(|r| !r.voucher_types.is_empty()));
    assert!(rules.iter().all(|r| r.pattern.contains("{seq:")));
}

#[tokio::test]
async fn items_and_warehouses_can_be_renamed_and_accounts_changed() {
    let env = env().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho 1".into(),
            },
        )
        .await
        .unwrap();
    env.db
        .stock()
        .add_stock_item(
            a,
            &NewStockItemInput {
                code: "H1".into(),
                name: "Hàng 1".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();
    let s = env.db.catalog_ext();
    let it = s
        .update_stock_item(
            a,
            "H1",
            &UpdateStockItemInput {
                name: "Hàng một".into(),
                unit: "chiếc".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
                method: "fifo".into(),
            },
        )
        .await
        .expect("edit item");
    assert_eq!(it.method, "fifo");
    assert_eq!(it.unit, "chiếc");
    let bad = s
        .update_stock_item(
            a,
            "H1",
            &UpdateStockItemInput {
                name: "Hàng một".into(),
                unit: "chiếc".into(),
                inventory_account: "1".into(),
                cogs_account: "632".into(),
                method: "fifo".into(),
            },
        )
        .await;
    assert!(bad.is_err(), "TK kho không tồn tại");
    let w = s
        .update_warehouse(
            a,
            "K1",
            &UpdateWarehouseInput {
                name: "Kho chính".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(w.name, "Kho chính");
    s.put_stock_ext(
        a,
        "warehouse",
        "K1",
        &ExtInput {
            data: data(&[("address", "Hà Nội")]),
        },
    )
    .await
    .unwrap();
    s.put_stock_ext(
        a,
        "item",
        "H1",
        &ExtInput {
            data: data(&[("sale_price", "15000")]),
        },
    )
    .await
    .unwrap();
    assert_eq!(s.list_ext(a, "item").await.unwrap().len(), 1);
}

#[tokio::test]
async fn opening_invoices_replace_one_account_and_check_object_and_dates() {
    let env = env().await;
    let a = &env.admin;
    let kh1 = env.object("KH01", "customer").await;
    let kh2 = env.object("KH02", "customer").await;
    let (a131, a4118) = (env.account("131").await, env.account("4118").await);
    let op = |account, side: &str, amount, object_id| vab_app::input::OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id,
        currency: None,
        original: None,
        rate: None,
    };
    env.db
        .closing_ops()
        .set_opening(
            a,
            &[
                op(a131, "debit", 5_000_000, Some(kh1)),
                op(a131, "debit", 2_000_000, Some(kh2)),
                op(a4118, "credit", 7_000_000, None),
            ],
        )
        .await
        .expect("opening");
    let s = env.db.catalog_ext();
    let line = |obj: &str, no: &str, date: &str, amount: i64| OpeningInvoiceLine {
        currency: None,
        original: None,
        rate: None,
        object_code: obj.into(),
        invoice_no: no.into(),
        invoice_date: date.into(),
        due_date: String::new(),
        amount,
        note: String::new(),
    };
    let rows = s
        .save_opening_invoices(
            a,
            &OpeningInvoicesInput {
                account: "131".into(),
                lines: vec![
                    line("KH01", "0000123", "2025-12-10", 5_000_000),
                    line("KH02", "0000124", "2025-12-20", 2_000_000),
                ],
            },
        )
        .await
        .expect("save");
    assert_eq!(rows.len(), 2);
    assert!(!rows[0].object_name.is_empty());
    let rows = s
        .save_opening_invoices(
            a,
            &OpeningInvoicesInput {
                account: "131".into(),
                lines: vec![line("KH01", "0000123", "2025-12-10", 4_000_000)],
            },
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].amount, 4_000_000);
    for (acct, l) in [
        ("131", line("KHONGCO", "1", "2025-12-10", 1)),
        ("131", line("KH01", "1", "2026-02-01", 1)),
        ("131", line("KH01", "1", "2025-12-10", 0)),
        ("1111", line("KH01", "1", "2025-12-10", 1)),
        ("131", line("KH01", "1", "2025-12-10", 5_000_001)),
    ] {
        let r = s
            .save_opening_invoices(
                a,
                &OpeningInvoicesInput {
                    account: acct.into(),
                    lines: vec![l],
                },
            )
            .await;
        assert!(r.is_err(), "{acct}");
    }
    assert_eq!(s.list_opening_invoices(a).await.unwrap().len(), 1);
    env.verify_clean().await;
}

#[tokio::test]
async fn the_api_serves_the_new_endpoints() {
    let api = Api::setup("catalog_ext").await;
    let kinds = api.ok("GET", "/api/v1/catalog/lists", None).await;
    assert!(
        kinds
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["code"] == "unit")
    );
    api.ok(
        "POST",
        "/api/v1/catalog/lists/unit",
        Some(json!({"code": "KG", "name": "Ki lô gam"})),
    )
    .await;
    let units = api.ok("GET", "/api/v1/catalog/lists/unit", None).await;
    assert_eq!(units[0]["code"], "KG");
    let (st, _) = api.call("GET", "/api/v1/catalog/lists/khongco", None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let c = api.ok("GET", "/api/v1/company", None).await;
    assert!(c["name"].as_str().is_some());
    let rules = api.ok("GET", "/api/v1/number-rules", None).await;
    assert!(!rules.as_array().unwrap().is_empty());
    let inv = api.ok("GET", "/api/v1/opening/invoices", None).await;
    assert!(inv.as_array().unwrap().is_empty());
    api.ok("DELETE", "/api/v1/catalog/lists/unit/KG", None)
        .await;
}
