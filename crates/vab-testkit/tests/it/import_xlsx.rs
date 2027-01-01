use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use serde_json::Value;
use time::macros::date;
use tower::ServiceExt;
use vab_testkit::*;

enum C<'a> {
    S(&'a str),
    N(f64),
    D(u16, u8, u8),
}

fn xlsx(header: &[&str], rows: &[Vec<C>]) -> Vec<u8> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let datef = Format::new().set_num_format("dd/mm/yyyy");
    for (i, h) in header.iter().enumerate() {
        ws.write_string(0, i as u16, *h).unwrap();
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let (r, c) = (r as u32 + 1, c as u16);
            match cell {
                C::S(s) => ws.write_string(r, c, *s).map(|_| ()).unwrap(),
                C::N(n) => ws.write_number(r, c, *n).map(|_| ()).unwrap(),
                C::D(y, m, d) => ws
                    .write_datetime_with_format(
                        r,
                        c,
                        ExcelDateTime::from_ymd(*y, *m, *d).unwrap(),
                        &datef,
                    )
                    .map(|_| ())
                    .unwrap(),
            }
        }
    }
    wb.save_to_buffer().unwrap()
}

async fn post(app: &Router, path: &str, tok: &str, body: Vec<u8>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", format!("Bearer test~{tok}"))
        .header("content-type", "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    let s = r.status();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

async fn setup() -> (TestEnv, Router) {
    let env = env().await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let app = vab_api::router(state);
    (env, app)
}

#[tokio::test]
async fn rates_accept_real_dates_text_dates_and_comma_decimals() {
    let (env, app) = setup().await;
    let f = xlsx(
        &["a", "b", "c"],
        &[
            vec![C::S("usd"), C::D(2026, 3, 5), C::N(24000.0)],
            vec![C::S("USD"), C::S("06/03/2026"), C::S("24050,5")],
            vec![C::S("EUR"), C::S("2026-03-07"), C::N(26000.0)],
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/rates", &env.admin_token, f).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 3);
    let rates = env
        .db
        .catalog_ops()
        .list_rates(&env.admin, Some("USD"))
        .await
        .unwrap();
    assert_eq!(rates.len(), 2);
    assert!(
        rates
            .iter()
            .any(|r| r.date == "2026-03-05" && r.rate == "24000"),
        "{rates:?}"
    );
}

#[tokio::test]
async fn a_bad_file_names_every_bad_row_and_writes_nothing() {
    let (env, app) = setup().await;
    let f = xlsx(
        &["Mã", "Tên", "Loại", "MST", "Địa chỉ"],
        &[
            vec![
                C::S("KH01"),
                C::S("Khách 01"),
                C::S("customer"),
                C::S("0309876543"),
                C::S("HN"),
            ],
            vec![
                C::S("KH02"),
                C::S("Khách 02"),
                C::S("khach"),
                C::S(""),
                C::S(""),
            ],
            vec![C::S("KH03"), C::S(""), C::S("customer"), C::S(""), C::S("")],
            vec![
                C::S("KH04"),
                C::S("Khách 04"),
                C::S("supplier"),
                C::S("123"),
                C::S(""),
            ],
            vec![
                C::S("KH01"),
                C::S("Trùng"),
                C::S("customer"),
                C::S(""),
                C::S(""),
            ],
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/objects", &env.admin_token, f).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["code"], "import_invalid");
    let errs: Vec<String> = v["details"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_owned())
        .collect();
    assert!(
        errs.iter()
            .any(|e| e.starts_with("Dòng 3") && e.contains("loại")),
        "{errs:?}"
    );
    assert!(errs.iter().any(|e| e.starts_with("Dòng 4")), "{errs:?}");
    assert!(
        errs.iter().all(|e| !e.contains("mã số thuế")),
        "tax format must not block the import: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.starts_with("Dòng 6") && e.contains("trùng")),
        "{errs:?}"
    );
    assert!(
        env.db
            .catalog_ops()
            .list_objects(&env.admin)
            .await
            .unwrap()
            .is_empty(),
        "nothing was written, not even the good row"
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/objects",
        &env.admin_token,
        b"hello".to_vec(),
    )
    .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("import_invalid"))
    );
    let ok = xlsx(
        &["a", "b", "c", "d", "e"],
        &[vec![
            C::S("KH01"),
            C::S("Khách 01"),
            C::S("Customer"),
            C::S("0309876543"),
            C::S("HN"),
        ]],
    );
    assert_eq!(
        post(&app, "/api/v1/import/objects", &env.admin_token, ok.clone())
            .await
            .0,
        StatusCode::OK
    );
    let (s, v) = post(&app, "/api/v1/import/objects", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
}

#[tokio::test]
async fn a_malformed_tax_code_warns_but_still_imports() {
    let (env, app) = setup().await;
    let f = xlsx(
        &["Mã", "Tên", "Loại", "MST", "Địa chỉ"],
        &[vec![
            C::S("NCC01"),
            C::S("Nhà cung cấp 01"),
            C::S("supplier"),
            C::S("123"),
            C::S("HN"),
        ]],
    );
    let (s, v) = post(&app, "/api/v1/import/objects", &env.admin_token, f).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 1);
    let warnings: Vec<String> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_owned())
        .collect();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("mã số thuế") && w.contains("123")),
        "{warnings:?}"
    );
    assert!(
        env.db
            .catalog_ops()
            .list_objects(&env.admin)
            .await
            .unwrap()
            .iter()
            .any(|o| o.code == "NCC01"),
        "the row with the bad tax code was still stored"
    );
}

#[tokio::test]
async fn opening_balances_import_by_object_code_and_report_the_difference() {
    let (env, app) = setup().await;
    let a = env.object("KH01", "customer").await;
    let _ = a;
    let head = [
        "Tài khoản",
        "Bên",
        "Số tiền",
        "Đối tượng",
        "Tiền tệ",
        "Nguyên tệ",
        "Tỷ giá",
    ];
    let rows = |credit: f64| {
        vec![
            vec![C::S("111"), C::S("Nợ"), C::N(5_000_000.0)],
            vec![C::S("131"), C::S("Nợ"), C::S("2.000.000"), C::S("KH01")],
            vec![C::S("4118"), C::S("Có"), C::N(credit)],
        ]
    };
    let (s, v) = post(
        &app,
        "/api/v1/import/opening",
        &env.admin_token,
        xlsx(&head, &rows(6_000_000.0)),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["difference"], 1_000_000, "{v}");
    assert!(
        v["warnings"][0].as_str().unwrap().contains("1.000.000"),
        "{v}"
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/opening?replace=all",
        &env.admin_token,
        xlsx(&head, &rows(7_000_000.0)),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(env.nets().await["131"], 2_000_000);
    let bad = xlsx(
        &head,
        &[
            vec![C::S("999"), C::S("Nợ"), C::N(1.0)],
            vec![C::S("131"), C::S("Nợ"), C::N(1.0), C::S("NOPE")],
            vec![C::S("111"), C::S("sideways"), C::N(1.0)],
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/opening", &env.admin_token, bad).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(v["message_vi"].as_str().unwrap().contains("Dòng"), "{v}");
    env.verify_clean().await;
}

#[tokio::test]
async fn import_needs_the_right_and_templates_open() {
    let (env, app) = setup().await;
    let _tq = env.user("tq", &["TQ"], false).await;
    let l = env.db.login("tq", "matkhau-456").await.unwrap();
    let f = xlsx(
        &["a", "b", "c"],
        &[vec![C::S("USD"), C::D(2026, 3, 5), C::N(24000.0)]],
    );
    assert_eq!(
        post(&app, "/api/v1/import/rates", &l.token, f).await.0,
        StatusCode::FORBIDDEN
    );
    for kind in ["rates", "objects", "opening"] {
        let req = Request::builder()
            .uri(format!("/api/v1/import/template/{kind}"))
            .header("authorization", format!("Bearer test~{}", env.admin_token))
            .body(Body::empty())
            .unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{kind}");
        let b = r.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&b[..2], b"PK");
    }
    let req = Request::builder()
        .uri("/api/v1/import/template/zzz")
        .header("authorization", format!("Bearer test~{}", env.admin_token))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(req).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn importing_twice_rates_overwrite_opening_replaces_and_a_locked_period_refuses() {
    let (env, app) = setup().await;
    let rates = |r: f64| {
        xlsx(
            &["a", "b", "c"],
            &[vec![C::S("USD"), C::D(2026, 3, 5), C::N(r)]],
        )
    };
    assert_eq!(
        post(
            &app,
            "/api/v1/import/rates",
            &env.admin_token,
            rates(24000.0)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        post(
            &app,
            "/api/v1/import/rates",
            &env.admin_token,
            rates(24100.0)
        )
        .await
        .0,
        StatusCode::OK
    );
    let r = env
        .db
        .catalog_ops()
        .list_rates(&env.admin, Some("USD"))
        .await
        .unwrap();
    assert_eq!(
        (r.len(), r[0].rate.as_str()),
        (1, "24100"),
        "same day twice = one row, latest value"
    );

    let head = ["a", "b", "c"];
    let opening = |amt: f64| {
        xlsx(
            &head,
            &[
                vec![C::S("111"), C::S("Nợ"), C::N(amt)],
                vec![C::S("4118"), C::S("Có"), C::N(amt)],
            ],
        )
    };
    assert_eq!(
        post(
            &app,
            "/api/v1/import/opening",
            &env.admin_token,
            opening(1_000_000.0)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        post(
            &app,
            "/api/v1/import/opening?replace=all",
            &env.admin_token,
            opening(3_000_000.0)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        env.nets().await["111"],
        1_000_000 + 3_000_000 - 1_000_000,
        "the first opening was reversed, not added to"
    );
    let jan = env
        .db
        .catalog_ops()
        .list_periods(&env.admin)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.number == 1)
        .unwrap();
    env.db
        .catalog_ops()
        .lock_period(&env.admin, jan.id)
        .await
        .unwrap();
    let (s, v) = post(
        &app,
        "/api/v1/import/opening?replace=all",
        &env.admin_token,
        opening(5_000_000.0),
    )
    .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("period_closed")),
        "{v}"
    );
    assert_eq!(
        env.nets().await["111"],
        3_000_000,
        "unchanged after the refusal"
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn stock_items_and_opening_stock_import_all_or_nothing() {
    let (env, app) = setup().await;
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
    let h = &["a", "b", "c", "d", "e", "f"];
    let bad_items = xlsx(
        h,
        &[
            vec![
                C::S("H1"),
                C::S("Hàng 1"),
                C::S("cái"),
                C::S(""),
                C::S("156"),
                C::S("632"),
            ],
            vec![
                C::S("H2"),
                C::S("Hàng 2"),
                C::S("kg"),
                C::S("fifo"),
                C::S("9999"),
                C::S("632"),
            ],
        ],
    );
    let (s, _) = post(
        &app,
        "/api/v1/import/stock-items",
        &env.admin_token,
        bad_items,
    )
    .await;
    assert_ne!(s, StatusCode::OK);
    assert!(
        env.db
            .stock()
            .list_stock_items(&env.admin)
            .await
            .unwrap()
            .is_empty()
    );

    let bad_rows = xlsx(
        h,
        &[
            vec![
                C::S("H1"),
                C::S("Hàng 1"),
                C::S("cái"),
                C::S("lifo"),
                C::S(""),
                C::S(""),
            ],
            vec![
                C::S("H1"),
                C::S("Hàng 1b"),
                C::S("cái"),
                C::S(""),
                C::S(""),
                C::S(""),
            ],
        ],
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/stock-items",
        &env.admin_token,
        bad_rows,
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["details"]["errors"].as_array().unwrap().len(), 2, "{v}");

    let ok_items = xlsx(
        h,
        &[
            vec![
                C::S("H1"),
                C::S("Hàng 1"),
                C::S("cái"),
                C::S(""),
                C::S(""),
                C::S(""),
            ],
            vec![
                C::S("H2"),
                C::S("Hàng 2"),
                C::S("kg"),
                C::S("fifo"),
                C::S("156"),
                C::S("632"),
            ],
        ],
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/stock-items",
        &env.admin_token,
        ok_items.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 2);
    let items = env.db.stock().list_stock_items(&env.admin).await.unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].method, "moving_average");
    let (s, _) = post(
        &app,
        "/api/v1/import/stock-items",
        &env.admin_token,
        ok_items,
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let oh = &["a", "b", "c", "d", "e"];
    let bad_open = xlsx(
        oh,
        &[
            vec![
                C::S("H1"),
                C::S("K1"),
                C::D(2026, 1, 1),
                C::S("10,5"),
                C::N(1_050_000.0),
            ],
            vec![
                C::S("H2"),
                C::S("KX"),
                C::D(2026, 1, 1),
                C::N(3.0),
                C::N(300_000.0),
            ],
        ],
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/stock-opening",
        &env.admin_token,
        bad_open,
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let ok_open = xlsx(
        oh,
        &[
            vec![
                C::S("H1"),
                C::S("K1"),
                C::D(2026, 1, 1),
                C::S("10,5"),
                C::N(1_050_000.0),
            ],
            vec![
                C::S("H2"),
                C::S("K1"),
                C::D(2026, 1, 1),
                C::N(3.0),
                C::N(300_000.0),
            ],
        ],
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/stock-opening",
        &env.admin_token,
        ok_open.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 2);
    let sum = env
        .db
        .stock()
        .stock_summary(
            &env.admin,
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(sum.iter().map(|r| r.closing_amount).sum::<i64>(), 1_350_000);
    for k in ["stock-items", "stock-opening"] {
        let req = Request::builder()
            .uri(format!("/api/v1/import/template/{k}"))
            .header("authorization", format!("Bearer test~{}", env.admin_token))
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn assets_and_employees_import_all_or_nothing_with_row_numbers() {
    let (env, app) = setup().await;
    let ah: Vec<&str> = vec!["a"; 13];
    let asset = |code: &'static str, cost: f64, acct: &'static str| {
        vec![
            C::S(code),
            C::S("Máy cắt"),
            C::S("fixed"),
            C::S("211"),
            C::S(""),
            C::S(acct),
            C::N(cost),
            C::N(0.0),
            C::N(12.0),
            C::D(2026, 3, 15),
            C::S(""),
            C::S(""),
            C::S("ghi chú"),
        ]
    };
    let bad = xlsx(
        &ah,
        &[
            asset("TS1", 12_000_000.0, "6424"),
            asset("TS2", 6_000_000.0, "9999"),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/assets", &env.admin_token, bad).await;
    assert_ne!(s, StatusCode::OK, "{v}");
    assert!(v.to_string().contains("Dòng 3"), "{v}");
    assert!(
        env.db
            .assets()
            .list_assets(&env.admin, None, false)
            .await
            .unwrap()
            .is_empty()
    );
    let ok = xlsx(
        &ah,
        &[
            asset("TS1", 12_000_000.0, "6424"),
            asset("TS2", 6_000_000.0, "6424"),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/assets", &env.admin_token, ok.clone()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 2);
    assert_eq!(
        env.db
            .assets()
            .list_assets(&env.admin, None, false)
            .await
            .unwrap()
            .len(),
        2
    );
    let (s, _) = post(&app, "/api/v1/import/assets", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "mã thẻ đã có");

    let eh: Vec<&str> = vec!["a"; 13];
    let emp = |code: &'static str, group: &'static str, insured: &'static str, ins: f64| {
        vec![
            C::S(code),
            C::S("Nguyễn Văn A"),
            C::S(""),
            C::S(group),
            C::S(""),
            C::S(insured),
            C::S(insured),
            C::S(""),
            C::N(15_000_000.0),
            C::N(ins),
            C::D(2026, 1, 2),
            C::S(""),
            C::S(""),
        ]
    };
    let bad = xlsx(
        &eh,
        &[
            emp("NV1", "admin", "x", 10_000_000.0),
            emp("NV2", "boss", "", 0.0),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/employees", &env.admin_token, bad).await;
    assert_ne!(s, StatusCode::OK, "{v}");
    assert!(v.to_string().contains("Dòng 3"), "{v}");
    assert!(
        env.db
            .payroll()
            .list_employees(&env.admin, None)
            .await
            .unwrap()
            .is_empty()
    );
    let bad = xlsx(&eh, &[emp("NV1", "admin", "maybe", 10_000_000.0)]);
    let (s, _) = post(&app, "/api/v1/import/employees", &env.admin_token, bad).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let ok = xlsx(
        &eh,
        &[
            emp("NV1", "admin", "x", 10_000_000.0),
            emp("NV2", "production", "", 0.0),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/employees", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 2);
    assert_eq!(
        env.db
            .payroll()
            .list_employees(&env.admin, None)
            .await
            .unwrap()
            .len(),
        2
    );
    for k in ["assets", "employees"] {
        let req = Request::builder()
            .uri(format!("/api/v1/import/template/{k}"))
            .header("authorization", format!("Bearer test~{}", env.admin_token))
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn einvoice_xml_is_read_into_a_draft_and_matched_to_the_supplier() {
    let (env, app) = setup().await;
    env.db
        .catalog_ops()
        .add_object(
            &env.admin,
            &vab_app::input::NewObjectInput {
                code: "NCC1".into(),
                name: "Công ty A".into(),
                kind: "supplier".into(),
                tax_code: "0101234567".into(),
                address: String::new(),
                roles: None,
            },
        )
        .await
        .unwrap();
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?><HDon><DLHDon><TTChung><KHMSHDon>1</KHMSHDon><KHHDon>C26TAA</KHHDon><SHDon>77</SHDon><NLap>2026-03-05</NLap><DVTTe>VND</DVTTe></TTChung><NDHDon><NBan><Ten>Công ty A</Ten><MST>0101234567</MST></NBan><NMua><Ten>ABC</Ten><MST>0109999999</MST></NMua><DSHHDVu><HHDVu><THHDVu>Thép</THHDVu><SLuong>10</SLuong><ThTien>1000000</ThTien><TSuat>10%</TSuat><TThue>100000</TThue></HHDVu></DSHHDVu><TToan><TgTCThue>1000000</TgTCThue><TgTThue>100000</TgTThue><TgTTTBSo>1100000</TgTTTBSo></TToan></NDHDon></DLHDon></HDon>"#;
    let (s, v) = post(
        &app,
        "/api/v1/import/einvoice",
        &env.admin_token,
        xml.as_bytes().to_vec(),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["number"], "77");
    assert_eq!(v["date"], "2026-03-05");
    assert_eq!(v["supplier_code"], "NCC1");
    assert_eq!(v["lines"][0]["vat_code"], "10");
    assert_eq!(v["lines"][0]["amount"], 1_000_000);
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let (s, _) = post(
        &app,
        "/api/v1/import/einvoice",
        &env.admin_token,
        b"<x/>".to_vec(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn vouchers_import_groups_rows_posts_them_and_is_all_or_nothing() {
    let (env, app) = setup().await;
    let h: Vec<&str> = vec!["a"; 10];
    let row = |no: &'static str,
               d: (u16, u8, u8),
               debit: &'static str,
               credit: &'static str,
               amt: f64| {
        vec![
            C::S(""),
            C::S(no),
            C::D(d.0, d.1, d.2),
            C::S("Chi phí tháng 1"),
            C::S(debit),
            C::S(credit),
            C::N(amt),
            C::S(""),
            C::S(""),
            C::S("dòng"),
        ]
    };
    let bad = xlsx(
        &h,
        &[
            row("PKT-A1", (2026, 1, 10), "621", "111", 1_000_000.0),
            row("PKT-A2", (2026, 1, 11), "9999", "111", 500_000.0),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/vouchers", &env.admin_token, bad).await;
    assert_ne!(s, StatusCode::OK, "{v}");
    assert!(env.nets().await.get("621").copied().unwrap_or(0) == 0);

    let ok = xlsx(
        &h,
        &[
            row("PKT-A1", (2026, 1, 10), "621", "111", 1_000_000.0),
            row("PKT-A1", (2026, 1, 10), "622", "111", 400_000.0),
            row("PKT-A2", (2026, 1, 11), "6271", "111", 100_000.0),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/vouchers", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 2);
    let nets = env.nets().await;
    assert_eq!(nets.get("621").copied().unwrap_or(0), 1_000_000);
    assert_eq!(nets.get("622").copied().unwrap_or(0), 400_000);
    assert_eq!(nets.get("111").copied().unwrap_or(0), -1_500_000);
    env.verify_clean().await;

    let mixed = xlsx(
        &h,
        &[
            row("PKT-B1", (2026, 1, 12), "621", "111", 1.0),
            row("PKT-B1", (2026, 1, 13), "622", "111", 1.0),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/vouchers", &env.admin_token, mixed).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(v.to_string().contains("Dòng 3"), "{v}");
}

#[tokio::test]
async fn bank_statement_import_signs_the_amounts_and_skips_repeats() {
    let (env, app) = setup().await;
    let h: Vec<&str> = vec!["a"; 5];
    let f = xlsx(
        &h,
        &[
            vec![
                C::D(2026, 3, 6),
                C::S("Nộp tiền"),
                C::S("FT01"),
                C::N(1_000_000.0),
                C::S(""),
            ],
            vec![
                C::D(2026, 3, 10),
                C::S("Chi"),
                C::S("FT02"),
                C::S(""),
                C::N(300_000.0),
            ],
        ],
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/bank-statement?account=112",
        &env.admin_token,
        f.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["imported"].as_i64(), v["skipped"].as_i64()),
        (Some(2), Some(0))
    );
    let (_, v) = post(
        &app,
        "/api/v1/import/bank-statement?account=112",
        &env.admin_token,
        f,
    )
    .await;
    assert_eq!(
        (v["imported"].as_i64(), v["skipped"].as_i64()),
        (Some(0), Some(2))
    );
    let view = env
        .db
        .bank()
        .bank_view(
            &env.admin,
            "112",
            "",
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
        )
        .await
        .unwrap();
    assert_eq!(view.stmt_unmatched, 700_000);
    let bad = xlsx(
        &h,
        &[vec![
            C::D(2026, 3, 6),
            C::S("x"),
            C::S(""),
            C::N(1.0),
            C::N(1.0),
        ]],
    );
    let (s, _) = post(
        &app,
        "/api/v1/import/bank-statement?account=112",
        &env.admin_token,
        bad.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = post(&app, "/api/v1/import/bank-statement", &env.admin_token, bad).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn dependents_and_attendance_import_all_or_nothing_and_attendance_replaces() {
    let (env, app) = setup().await;
    let eh: Vec<&str> = vec!["a"; 13];
    let emp = |code: &'static str| {
        vec![
            C::S(code),
            C::S("Nhân viên thử"),
            C::S(""),
            C::S("admin"),
            C::S(""),
            C::S("x"),
            C::S("x"),
            C::S(""),
            C::N(15_000_000.0),
            C::N(10_000_000.0),
            C::D(2026, 1, 2),
            C::S(""),
            C::S(""),
        ]
    };
    let ok = xlsx(&eh, &[emp("NV1"), emp("NV2")]);
    let (s, v) = post(&app, "/api/v1/import/employees", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let nv1 = env
        .db
        .payroll()
        .list_employees(&env.admin, None)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.code == "NV1")
        .unwrap();

    let dh: Vec<&str> = vec!["a"; 6];
    let dep = |code: &'static str, name: &'static str, from: C<'static>, to: C<'static>| {
        vec![C::S(code), C::S(name), C::S("con"), C::S(""), from, to]
    };
    let bad = xlsx(
        &dh,
        &[
            dep("NV1", "Bé An", C::S("01/2026"), C::S("")),
            dep("NV9", "Bé Bình", C::S("01/2026"), C::S("")),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/dependents", &env.admin_token, bad).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(v.to_string().contains("Dòng 3"), "{v}");
    assert!(
        env.db
            .payroll()
            .get_employee(&env.admin, nv1.id)
            .await
            .unwrap()
            .dependents
            .is_empty()
    );
    for row in [
        dep("NV1", "Bé An", C::S("13/2026"), C::S("")),
        dep("NV1", "Bé An", C::S("06/2026"), C::S("03/2026")),
    ] {
        let (s, _) = post(
            &app,
            "/api/v1/import/dependents",
            &env.admin_token,
            xlsx(&dh, &[row]),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }
    let ok = xlsx(
        &dh,
        &[
            dep("NV1", "Bé An", C::S("01/2026"), C::S("")),
            dep("NV1", "Bé Bình", C::D(2026, 3, 15), C::S("2026-12")),
        ],
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/dependents",
        &env.admin_token,
        ok.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 2);
    let d = env
        .db
        .payroll()
        .get_employee(&env.admin, nv1.id)
        .await
        .unwrap()
        .dependents;
    assert_eq!(d.len(), 2);
    assert!(d.iter().any(|x| x.name == "Bé Bình"
        && x.from_month == "2026-03"
        && x.to_month.as_deref() == Some("2026-12")));
    let (s, v) = post(&app, "/api/v1/import/dependents", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(v.to_string().contains("đã có"), "{v}");
    assert_eq!(
        env.db
            .payroll()
            .get_employee(&env.admin, nv1.id)
            .await
            .unwrap()
            .dependents
            .len(),
        2
    );

    let ah: Vec<&str> = vec!["a"; 12];
    let att = |month: C<'static>, code: &'static str, worked: C<'static>, ot: C<'static>| {
        vec![
            month,
            C::S(code),
            C::N(26.0),
            worked,
            C::S(""),
            ot,
            C::S(""),
            C::S(""),
            C::S(""),
            C::N(500_000.0),
            C::S(""),
            C::S("thử"),
        ]
    };
    for (rows, needle) in [
        (
            vec![
                att(C::S("03/2026"), "NV1", C::N(26.0), C::S("")),
                att(C::S("12/2025"), "NV2", C::N(26.0), C::S("")),
            ],
            "Dòng 3",
        ),
        (
            vec![att(C::S("03/2026"), "NV1", C::S("-1"), C::S(""))],
            "Dòng 2",
        ),
        (
            vec![
                att(C::S("03/2026"), "NV1", C::N(26.0), C::S("")),
                att(C::S("03/2026"), "NV1", C::N(20.0), C::S("")),
            ],
            "trùng trong tệp",
        ),
    ] {
        let (s, v) = post(
            &app,
            "/api/v1/import/attendance",
            &env.admin_token,
            xlsx(&ah, &rows),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert!(v.to_string().contains(needle), "{needle}: {v}");
    }
    assert!(
        env.db
            .payroll()
            .list_attendance(&env.admin, "2026-03")
            .await
            .unwrap()
            .is_empty()
    );
    let ok = xlsx(
        &ah,
        &[
            att(C::S("03/2026"), "NV1", C::S("24,5"), C::N(3.5)),
            att(C::D(2026, 3, 1), "NV2", C::N(26.0), C::S("")),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/attendance", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 2);
    let list = env
        .db
        .payroll()
        .list_attendance(&env.admin, "2026-03")
        .await
        .unwrap();
    assert_eq!(list.len(), 2);
    let a1 = list.iter().find(|x| x.code == "NV1").unwrap();
    assert_eq!(a1.worked_days, "24.5");
    assert_eq!(a1.ot_weekday_hours, "3.5");
    assert_eq!(a1.pay.as_ref().unwrap().extra_taxable, 500_000);
    let again = xlsx(&ah, &[att(C::S("03/2026"), "NV1", C::N(20.0), C::S(""))]);
    let (s, v) = post(&app, "/api/v1/import/attendance", &env.admin_token, again).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let list = env
        .db
        .payroll()
        .list_attendance(&env.admin, "2026-03")
        .await
        .unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(
        list.iter().find(|x| x.code == "NV1").unwrap().worked_days,
        "20"
    );
    for k in ["dependents", "attendance"] {
        let req = Request::builder()
            .uri(format!("/api/v1/import/template/{k}"))
            .header("authorization", format!("Bearer test~{}", env.admin_token))
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn employee_import_takes_the_bhxh_and_id_columns_and_checks_them() {
    let (env, app) = setup().await;
    let eh: Vec<&str> = vec!["a"; 15];
    let emp = |code: &'static str, bhxh: C<'static>, id: C<'static>| {
        vec![
            C::S(code),
            C::S("Nguyễn Văn A"),
            C::S(""),
            C::S("admin"),
            C::S(""),
            C::S("x"),
            C::S("x"),
            C::S(""),
            C::N(15_000_000.0),
            C::N(10_000_000.0),
            C::D(2026, 1, 2),
            C::S(""),
            C::S(""),
            bhxh,
            id,
        ]
    };

    let req = Request::builder()
        .uri("/api/v1/import/template/employees")
        .header("authorization", format!("Bearer test~{}", env.admin_token))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let mut wb: calamine::Xlsx<_> =
        calamine::open_workbook_from_rs(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let name = calamine::Reader::sheet_names(&wb)[0].clone();
    let range = calamine::Reader::worksheet_range(&mut wb, &name).unwrap();
    let head: Vec<String> = range
        .rows()
        .next()
        .unwrap()
        .iter()
        .map(|c| c.to_string())
        .collect();
    assert_eq!(head.len(), 15);
    assert!(head[13].starts_with("Mã số BHXH"), "{head:?}");
    assert!(head[14].starts_with("Số CCCD"), "{head:?}");

    let bad = xlsx(
        &eh,
        &[
            emp("NV1", C::S("123"), C::S("")),
            emp("NV2", C::S("12ab567890"), C::S("")),
            emp("NV3", C::S("0123456789"), C::S("")),
            emp("NV4", C::S("0123456789"), C::S("")),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/employees", &env.admin_token, bad).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let errs = v["details"]["errors"]
        .as_array()
        .expect("danh sách lỗi")
        .clone();
    let joined = errs
        .iter()
        .map(|e| e.as_str().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("|");
    assert_eq!(errs.len(), 3, "{joined}");
    assert!(
        joined.contains("Dòng 2: mã số BHXH gồm đúng 10 chữ số"),
        "{joined}"
    );
    assert!(
        joined.contains("Dòng 3: mã số BHXH gồm đúng 10 chữ số"),
        "{joined}"
    );
    assert!(
        joined.contains("Dòng 5: mã số BHXH 0123456789 bị trùng trong tệp"),
        "{joined}"
    );
    assert!(
        env.db
            .payroll()
            .list_employees(&env.admin, None)
            .await
            .unwrap()
            .is_empty()
    );
    let (s, v) = post(
        &app,
        "/api/v1/import/employees",
        &env.admin_token,
        xlsx(&eh, &[emp("NV1", C::S(""), C::S("00120 0000001"))]),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(v.to_string().contains("Dòng 2: số CCCD/hộ chiếu"), "{v}");

    let ok = xlsx(
        &eh,
        &[
            emp("NV1", C::S("0123456789"), C::S("001200000001")),
            emp("NV2", C::N(1_234_567_890.0), C::N(1_200_000_002.0)),
            emp("NV3", C::N(23_456_789.0), C::N(79_200_000_003.0)),
            emp("NV4", C::S(""), C::S("")),
        ],
    );
    let (s, v) = post(&app, "/api/v1/import/employees", &env.admin_token, ok).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 4);
    let list = env
        .db
        .payroll()
        .list_employees(&env.admin, None)
        .await
        .unwrap();
    let get = |c: &str| list.iter().find(|e| e.code == c).unwrap();
    assert_eq!(
        (get("NV1").bhxh_no.as_str(), get("NV1").id_number.as_str()),
        ("0123456789", "001200000001")
    );
    assert_eq!(
        (get("NV2").bhxh_no.as_str(), get("NV2").id_number.as_str()),
        ("1234567890", "001200000002")
    );
    assert_eq!(
        (get("NV3").bhxh_no.as_str(), get("NV3").id_number.as_str()),
        ("0023456789", "079200000003")
    );
    assert_eq!(
        (get("NV4").bhxh_no.as_str(), get("NV4").id_number.as_str()),
        ("", "")
    );

    let (s, v) = post(
        &app,
        "/api/v1/import/employees",
        &env.admin_token,
        xlsx(&eh, &[emp("NV9", C::S("0123456789"), C::S(""))]),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        v.to_string()
            .contains("Mã số BHXH 0123456789 đã gán cho nhân viên NV1"),
        "{v}"
    );
    assert_eq!(
        env.db
            .payroll()
            .list_employees(&env.admin, None)
            .await
            .unwrap()
            .len(),
        4
    );
}
