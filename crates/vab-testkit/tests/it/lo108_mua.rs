use time::macros::date;
use vab_app::purchase::*;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_testkit::*;

fn inv(number: &str, d: time::Date) -> TradeInvoice {
    TradeInvoice {
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: number.into(),
        date: d,
        kind: String::new(),
    }
}

fn goods(item: &str, qty: &str, amount: i64, vat: Option<&str>) -> TradeLine {
    TradeLine {
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: vat.map(str::to_owned),
        ..Default::default()
    }
}

fn direct(item: &str, amount: i64) -> TradeLine {
    TradeLine {
        mode: Some("direct".into()),
        account: Some("6428".into()),
        warehouse: None,
        ..goods(item, "1", amount, None)
    }
}

fn svc(amount: i64, vat: Option<&str>) -> TradeLine {
    TradeLine {
        description: "Dịch vụ".into(),
        amount,
        account: Some("6428".into()),
        vat_code: vat.map(str::to_owned),
        ..Default::default()
    }
}

fn doc(
    partner: &str,
    d: time::Date,
    invoice: Option<TradeInvoice>,
    lines: Vec<TradeLine>,
) -> TradeInput {
    TradeInput {
        invoice,
        ..TradeInput::new(d, partner.into(), lines)
    }
}

fn typed(mut i: TradeInput, t: &str, m: Option<&str>) -> TradeInput {
    i.doc_type = Some(t.into());
    i.invoice_mode = m.map(str::to_owned);
    i
}

fn customs(d: time::Date) -> Option<TradeInvoice> {
    Some(TradeInvoice {
        form_no: String::new(),
        series: String::new(),
        number: "105123456789".into(),
        date: d,
        kind: String::new(),
    })
}

async fn setup(env: &TestEnv) {
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho chính".into(),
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
                name: "Hàng H1".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();
    for p in ["NCC1", "NNK"] {
        env.object(p, "supplier").await;
    }
    env.object("KH1", "customer").await;
}

fn net(n: &std::collections::HashMap<String, i64>, a: &str) -> i64 {
    n.get(a).copied().unwrap_or(0)
}

async fn buy(env: &TestEnv, i: TradeInput) -> TradeView {
    env.db
        .trade()
        .post_purchase(&env.admin, &i, None)
        .await
        .expect("purchase")
}

async fn refused(env: &TestEnv, i: TradeInput, want: &str) {
    let e = env.db.trade().post_purchase(&env.admin, &i, None).await;
    let msg = match e {
        Ok(v) => panic!("phải bị chặn ({want}), nhưng đã ghi {}", v.voucher_no),
        Err(e) => format!("{e:?}"),
    };
    assert!(msg.contains(want), "thông báo {msg:?} không có {want:?}");
}

#[tokio::test]
async fn lo108_doc_type_decides_how_lines_are_booked() {
    let env = env().await;
    setup(&env).await;
    let d = date!(2026 - 03 - 05);
    refused(
        &env,
        typed(
            doc("NCC1", d, None, vec![goods("H1", "1", 1_000_000, None)]),
            "domestic_direct",
            Some("later"),
        ),
        "ghi dùng ngay",
    )
    .await;
    refused(
        &env,
        typed(
            doc("NCC1", d, None, vec![direct("H1", 1_000_000)]),
            "domestic_stock",
            Some("later"),
        ),
        "ghi hàng vào kho",
    )
    .await;
    refused(
        &env,
        typed(
            doc("NCC1", d, None, vec![goods("H1", "1", 1_000_000, None)]),
            "service",
            Some("later"),
        ),
        "Mua dịch vụ không chọn mã hàng",
    )
    .await;
    let mut x = typed(
        doc("NCC1", d, None, vec![direct("H1", 1_000_000)]),
        "domestic_direct",
        Some("later"),
    );
    x.costs = vec![TradeCost {
        description: "Vận chuyển".into(),
        amount: 100_000,
        ..Default::default()
    }];
    refused(&env, x, "chỉ phân bổ vào hàng nhập kho").await;
    refused(
        &env,
        typed(
            doc(
                "NCC1",
                d,
                None,
                vec![TradeLine {
                    import_duty: Some(10),
                    ..goods("H1", "1", 1_000_000, None)
                }],
            ),
            "domestic_stock",
            None,
        ),
        "không có thuế nhập khẩu",
    )
    .await;
    let mut y = typed(
        doc("NCC1", d, None, vec![goods("H1", "1", 1_000_000, None)]),
        "domestic_stock",
        None,
    );
    y.customs = customs(d);
    refused(&env, y, "không có tờ khai hải quan").await;
    refused(
        &env,
        doc("NCC1", d, None, vec![goods("H1", "1", 1_000_000, None)]).tap_rate(),
        "chỉ nhập khi có tờ khai",
    )
    .await;
    refused(
        &env,
        typed(
            doc("NCC1", d, None, vec![svc(500_000, None)]),
            "hang_hoa",
            None,
        ),
        "Loại chứng từ hang_hoa không hợp lệ",
    )
    .await;

    let s = buy(
        &env,
        typed(
            doc(
                "NCC1",
                d,
                Some(inv("0000901", d)),
                vec![svc(2_000_000, Some("10"))],
            ),
            "service",
            Some("with"),
        ),
    )
    .await;
    assert_eq!(
        (s.doc_type.as_str(), s.invoice_mode.as_str()),
        ("service", "with")
    );
    assert_eq!(s.vat_amount, 200_000);
    let k = buy(
        &env,
        typed(
            doc("NCC1", d, None, vec![direct("H1", 3_000_000)]),
            "domestic_direct",
            Some("none"),
        ),
    )
    .await;
    assert!(
        k.stock_moves.is_empty(),
        "không qua kho thì không có phiếu nhập"
    );
    let g = buy(
        &env,
        typed(
            doc("NCC1", d, None, vec![goods("H1", "4", 4_000_000, None)]),
            "domestic_stock",
            Some("later"),
        ),
    )
    .await;
    assert_eq!(g.stock_moves.len(), 1);
    let n = env.nets().await;
    assert_eq!(net(&n, "6428"), 5_000_000);
    assert_eq!(net(&n, "156"), 4_000_000);
    assert_eq!(net(&n, "331"), -9_200_000);
}

trait TapRate {
    fn tap_rate(self) -> Self;
}
impl TapRate for TradeInput {
    fn tap_rate(mut self) -> Self {
        self.customs_rate = Some("25450".into());
        self
    }
}

#[tokio::test]
async fn lo108_invoice_mode_none_never_receives_an_invoice() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let d = date!(2026 - 03 - 05);
    refused(
        &env,
        typed(
            doc("NCC1", d, None, vec![goods("H1", "1", 1_000_000, None)]),
            "domestic_stock",
            Some("with"),
        ),
        "Nhận kèm hóa đơn",
    )
    .await;
    refused(
        &env,
        typed(
            doc(
                "NCC1",
                d,
                Some(inv("0000700", d)),
                vec![goods("H1", "1", 1_000_000, Some("10"))],
            ),
            "domestic_stock",
            Some("later"),
        ),
        "Không kèm hóa đơn hoặc Không có hóa đơn",
    )
    .await;
    refused(
        &env,
        typed(
            doc("NCC1", d, None, vec![goods("H1", "1", 1_000_000, None)]),
            "domestic_stock",
            Some("maybe"),
        ),
        "Hình thức hóa đơn maybe",
    )
    .await;
    let none = buy(
        &env,
        typed(
            doc("NCC1", d, None, vec![goods("H1", "1", 1_000_000, None)]),
            "domestic_stock",
            Some("none"),
        ),
    )
    .await;
    let later = buy(
        &env,
        typed(
            doc("NCC1", d, None, vec![goods("H1", "2", 2_000_000, None)]),
            "domestic_stock",
            Some("later"),
        ),
    )
    .await;
    let old = buy(
        &env,
        doc("NCC1", d, None, vec![goods("H1", "3", 3_000_000, None)]),
    )
    .await;
    let cands = env
        .db
        .purchase()
        .invoice_receipt_candidates(
            a,
            Some("NCC1"),
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
        )
        .await
        .unwrap();
    let ids: Vec<&str> = cands.iter().map(|c| c.voucher_id.as_str()).collect();
    assert!(
        !ids.contains(&none.voucher_id.as_str()),
        "chứng từ Không có hóa đơn không được chọn"
    );
    assert!(ids.contains(&later.voucher_id.as_str()) && ids.contains(&old.voucher_id.as_str()));
    let rd = date!(2026 - 03 - 12);
    let r = InvoiceReceiptInput {
        exchange_rate: None,
        date: rd,
        partner: "NCC1".into(),
        invoice: inv("0000123", rd),
        sources: vec![none.voucher_id.clone()],
        lines: vec![InvoiceReceiptLineInput {
            voucher_id: none.voucher_id.clone(),
            line_no: 1,
            vat_code: "10".into(),
            vat_amount: None,
            non_deductible: None,
        }],
        vat_reason: None,
        settlement: "credit".into(),
        settlement_account: None,
        memo: String::new(),
    };
    let e = env
        .db
        .purchase()
        .post_invoice_receipt(a, &r, None)
        .await
        .expect_err("không có hóa đơn");
    assert!(format!("{e:?}").contains("Không có hóa đơn"), "{e:?}");
    let r2 = InvoiceReceiptInput {
        exchange_rate: None,
        sources: vec![later.voucher_id.clone()],
        lines: vec![InvoiceReceiptLineInput {
            voucher_id: later.voucher_id.clone(),
            line_no: 1,
            vat_code: "10".into(),
            vat_amount: None,
            non_deductible: None,
        }],
        ..r
    };
    env.db
        .purchase()
        .post_invoice_receipt(a, &r2, None)
        .await
        .expect("nhận hóa đơn");
}

#[tokio::test]
async fn lo108_payment_method_matches_settlement() {
    let env = env().await;
    setup(&env).await;
    let d = date!(2026 - 03 - 05);
    let mut x = typed(
        doc("NCC1", d, None, vec![svc(500_000, None)]),
        "service",
        Some("none"),
    );
    x.payment_method = Some("unc".into());
    refused(&env, x.clone(), "Thanh toán ngay bằng tiền gửi").await;
    x.settlement = "cash".into();
    refused(&env, x.clone(), "Thanh toán ngay bằng tiền gửi").await;
    x.payment_method = Some("cash".into());
    let c = buy(&env, x.clone()).await;
    assert_eq!(c.payment_method, "cash");
    x.settlement = "bank".into();
    refused(&env, x.clone(), "Thanh toán ngay bằng tiền mặt").await;
    x.payment_method = Some("check_transfer".into());
    let b = buy(&env, x.clone()).await;
    assert_eq!(
        (b.settlement.as_str(), b.payment_method.as_str()),
        ("bank", "check_transfer")
    );
    x.payment_method = Some("vi_dien_tu".into());
    refused(&env, x, "Phương thức thanh toán vi_dien_tu").await;
}

#[tokio::test]
async fn lo108_import_with_antidumping_duty_and_customs_rate() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let d = date!(2026 - 03 - 10);
    let line = TradeLine {
        import_duty: Some(10_000_000),
        antidumping_duty: Some(5_000_000),
        import_vat_code: Some("10".into()),
        ..goods("H1", "10", 100_000_000, None)
    };
    let mut x = typed(
        doc("NNK", d, None, vec![line.clone()]),
        "import_stock",
        None,
    );
    x.customs = customs(d);
    x.customs_rate = Some("25450".into());
    let mut bad_inv = x.clone();
    bad_inv.invoice = Some(inv("0000001", d));
    refused(&env, bad_inv, "không nhập hóa đơn GTGT").await;
    let mut bad_vat = x.clone();
    bad_vat.lines[0].vat_code = Some("10".into());
    refused(&env, bad_vat, "không ghi % thuế GTGT theo hóa đơn").await;
    let mut bad_rate = x.clone();
    bad_rate.customs_rate = Some("-1".into());
    refused(&env, bad_rate, "Tỷ giá hải quan -1").await;
    let v = buy(&env, x).await;
    assert_eq!(v.doc_type, "import_stock");
    let n = env.nets().await;
    assert_eq!(net(&n, "156"), 115_000_000);
    assert_eq!(net(&n, "3333"), -10_000_000);
    assert_eq!(net(&n, "3339"), -5_000_000);
    assert_eq!(net(&n, "331"), -100_000_000);
    assert_eq!(net(&n, "1331"), 11_500_000);
    let mut y = typed(
        doc(
            "NNK",
            d,
            None,
            vec![TradeLine {
                antidumping_duty: Some(1_000_000),
                ..direct("H1", 20_000_000)
            }],
        ),
        "import_direct",
        None,
    );
    y.customs = customs(d);
    buy(&env, y).await;
    let n = env.nets().await;
    assert_eq!(net(&n, "6428"), 21_000_000);
    assert_eq!(net(&n, "3339"), -6_000_000);
    let sale = TradeInput {
        lines: vec![TradeLine {
            account: Some("511".into()),
            unreasonable: Some(true),
            ..svc(1_000_000, None)
        }],
        ..doc("KH1", d, None, vec![])
    };
    let e = env
        .db
        .trade()
        .post_sale(a, &sale, None)
        .await
        .expect_err("bán hàng");
    assert!(format!("{e:?}").contains("chỉ có ở chứng từ mua"), "{e:?}");
    let u = buy(
        &env,
        typed(
            doc(
                "NCC1",
                d,
                None,
                vec![TradeLine {
                    unreasonable: Some(true),
                    ..svc(700_000, None)
                }],
            ),
            "service",
            Some("none"),
        ),
    )
    .await;
    assert!(u.active);
}

#[tokio::test]
async fn lo108_antidumping_account_is_chosen_by_the_accountant() {
    let env = env().await;
    env.account_rules("block").await;
    setup(&env).await;
    let d = date!(2026 - 03 - 10);
    let mk = |acct: Option<&str>| {
        let mut y = typed(
            doc(
                "NNK",
                d,
                None,
                vec![TradeLine {
                    antidumping_duty: Some(2_000_000),
                    antidumping_account: acct.map(str::to_owned),
                    ..direct("H1", 10_000_000)
                }],
            ),
            "import_direct",
            None,
        );
        y.customs = customs(d);
        y
    };
    refused(&env, mk(Some("6428")), "thuộc TK 333").await;
    assert!(
        env.db
            .trade()
            .post_purchase(&env.admin, &mk(Some("333")), None)
            .await
            .is_err(),
        "TK tổng hợp 333 không ghi được"
    );
    buy(&env, mk(Some("3332"))).await;
    let n = env.nets().await;
    assert_eq!(net(&n, "3332"), -2_000_000);
    assert_eq!(net(&n, "3339"), 0);
    buy(&env, mk(None)).await;
    let n = env.nets().await;
    assert_eq!(net(&n, "3339"), -2_000_000);
}
