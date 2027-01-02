use time::macros::date;
use vab_app::stock::*;
use vab_app::stock_doc::*;
use vab_testkit::*;

pub fn line(item: &str, qty: &str, amount: Option<i64>) -> StockDocLineInput {
    StockDocLineInput {
        item: item.into(),
        qty: qty.into(),
        amount,
        ..Default::default()
    }
}

pub fn slip(
    kind: &str,
    reason: &str,
    d: time::Date,
    lines: Vec<StockDocLineInput>,
) -> StockDocInput {
    StockDocInput {
        kind: kind.into(),
        reason: reason.into(),
        doc_no: None,
        date: d,
        warehouse: "K1".into(),
        to_warehouse: (kind == "transfer").then(|| "K2".into()),
        final_warehouse: None,
        object_code: None,
        person: "Anh Ba".into(),
        department: String::new(),
        account: (kind == "receipt").then(|| "1111".into()),
        memo: String::new(),
        ref_no: String::new(),
        ref_date: None,
        attachments: String::new(),
        dims: Default::default(),
        lines,
        post: true,
        version: None,
    }
}

pub fn why(s: &str) -> StockDocAction {
    StockDocAction { reason: s.into() }
}

pub async fn setup() -> TestEnv {
    let env = env_with(false).await;
    let a = &env.admin;
    for code in ["K1", "K2"] {
        env.db
            .stock()
            .add_warehouse(
                a,
                &NewWarehouseInput {
                    code: code.into(),
                    name: format!("Kho {code}"),
                },
            )
            .await
            .expect("warehouse");
    }
    for (code, method, inv) in [
        ("H1", "moving_average", "156"),
        ("H2", "fifo", "156"),
        ("M1", "period_average", "152"),
    ] {
        env.db
            .stock()
            .add_stock_item(
                a,
                &NewStockItemInput {
                    code: code.into(),
                    name: format!("Hàng {code}"),
                    unit: "cái".into(),
                    method: method.into(),
                    inventory_account: inv.into(),
                    cogs_account: "632".into(),
                },
            )
            .await
            .expect("item");
    }
    env
}

async fn net(env: &TestEnv, account: &str) -> i64 {
    env.nets().await.get(account).copied().unwrap_or(0)
}

async fn cash(env: &TestEnv) -> String {
    let r = env
        .db
        .stock_doc()
        .stock_reasons(&env.admin)
        .await
        .expect("reasons");
    assert!(
        r.iter()
            .any(|x| x.code == "NK_MUA" && x.default_account.starts_with("331"))
    );
    let nets = env.db.stock();
    let _ = nets;
    "111".into()
}

#[tokio::test]
async fn every_seeded_reason_has_a_usable_account_in_tt99() {
    let env = setup().await;
    for r in env
        .db
        .stock_doc()
        .stock_reasons(&env.admin)
        .await
        .expect("reasons")
    {
        assert_eq!(
            r.default_account.is_empty(),
            r.account.is_empty(),
            "{}: TK {} không có tài khoản chi tiết dùng được",
            r.code,
            r.account
        );
        match r.code.as_str() {
            "XK_QL" => assert_eq!(r.default_account, "6422"),
            "XK_PX" => assert_eq!(r.default_account, "6272"),
            "XK_PL" => assert_eq!(r.default_account, "3532"),
            _ => {}
        }
    }
    let e = env
        .db
        .stock_doc()
        .set_stock_reason(
            &env.admin,
            "XK_QL",
            &StockReasonInput {
                name: "Xuất văn phòng".into(),
                account: "9999".into(),
                hint: String::new(),
                active: true,
            },
        )
        .await
        .expect_err("unknown account");
    assert_eq!(e.code, "invalid_input");
}

#[tokio::test]
async fn seeded_reasons_follow_the_accounts_of_tt133() {
    let dir = temp_dir("kho-tt133");
    let mut input = create_input("test", false);
    input.rule_package = "VN-TT133-2016".into();
    let db = vab_store_sqlite::create_data(&dir, &input)
        .await
        .expect("create data");
    let login = db.login("admin", "matkhau-123").await.expect("login");
    let admin = db.authenticate(&login.token).await.expect("auth").actor;
    let l = db.stock_doc().stock_reasons(&admin).await.expect("reasons");
    let acc = |code: &str| {
        l.iter()
            .find(|r| r.code == code)
            .unwrap()
            .default_account
            .clone()
    };
    assert_eq!(
        ["XK_SX", "XK_PX", "XK_BH", "XK_QL", "NK_THUA", "XK_BAN"].map(acc),
        ["154", "154", "6421", "6422", "154", "632"]
    );
    for r in &l {
        assert_eq!(
            r.default_account.is_empty(),
            r.account.is_empty(),
            "{} TK {}",
            r.code,
            r.account
        );
    }
}

#[tokio::test]
async fn a_draft_moves_no_stock_then_posts_edits_keep_the_number_and_a_cancelled_number_is_free() {
    let env = setup().await;
    let a = &env.admin;
    let tk = cash(&env).await;
    let s = env.db.stock_doc();
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 05),
        vec![
            line("H1", "10", Some(1_000_000)),
            line("H2", "4", Some(400_000)),
        ],
    );
    r.account = Some(tk.clone());
    r.post = false;
    let v = s.stock_doc_create(a, &r, Some("k1")).await.expect("draft");
    assert_eq!(
        (v.head.doc_no.as_str(), v.head.status.as_str()),
        ("NK2026-00001", "draft")
    );
    assert_eq!(net(&env, "156").await, 0);
    assert!(
        s.stock_on_hand(a, date!(2026 - 01 - 31), None)
            .await
            .unwrap()
            .is_empty()
    );
    let again = s.stock_doc_create(a, &r, Some("k1")).await.expect("retry");
    assert_eq!(again.head.id, v.head.id);

    let id = v.head.id.unwrap();
    let p = s.stock_doc_post(a, id).await.expect("post");
    assert_eq!(p.head.status, "posted");
    assert_eq!(p.head.amount, Some(1_400_000));
    assert_eq!(p.detail[0].debit_account, "156");
    assert_eq!(p.detail[0].credit_account, tk);
    let vno = p.head.voucher_no.clone();
    assert!(!vno.is_empty());
    assert_eq!(net(&env, "156").await, 1_400_000);

    let x = s
        .stock_doc_create(
            a,
            &slip(
                "issue",
                "XK_QL",
                date!(2026 - 01 - 06),
                vec![line("H1", "6", None)],
            ),
            None,
        )
        .await
        .expect("issue");
    assert_eq!(x.head.doc_no, "XK2026-00001");
    assert_eq!((x.head.amount, x.head.uncosted), (None, 1));
    let mut e2 = r.clone();
    e2.post = true;
    e2.lines[0] = line("H1", "7", Some(770_000));
    e2.version = Some(p.version);
    let u = s.stock_doc_update(a, id, &e2).await.expect("edit");
    assert_eq!(
        (u.head.doc_no.as_str(), u.head.voucher_no.as_str()),
        ("NK2026-00001", vno.as_str())
    );
    assert_eq!(net(&env, "156").await, 1_170_000);
    let stale = s
        .stock_doc_update(a, id, &e2)
        .await
        .expect_err("stale version");
    assert_eq!(stale.code, "version_conflict");
    e2.version = None;
    e2.lines[0].qty = "5".into();
    let neg = s.stock_doc_update(a, id, &e2).await.expect_err("negative");
    assert_eq!(neg.code, "would_go_negative");
    assert_eq!(net(&env, "156").await, 1_170_000);

    assert_eq!(
        s.stock_doc_unpost(a, id, &why("sai"))
            .await
            .unwrap_err()
            .code,
        "would_go_negative"
    );
    let xid = x.head.id.unwrap();
    assert_eq!(
        s.stock_doc_cancel(a, xid, &why("")).await.unwrap_err().code,
        "reason_required"
    );
    s.stock_doc_cancel(a, xid, &why("lập nhầm"))
        .await
        .expect("cancel issue");
    let back = s
        .stock_doc_unpost(a, id, &why("sai giá"))
        .await
        .expect("unpost");
    assert_eq!(back.head.status, "draft");
    assert_eq!(net(&env, "156").await, 0);
    let mut n = slip(
        "issue",
        "XK_QL",
        date!(2026 - 01 - 07),
        vec![line("H1", "1", None)],
    );
    n.doc_no = Some("XK2026-00001".into());
    n.post = false;
    s.stock_doc_create(a, &n, None).await.expect("reuse");
    assert_eq!(
        s.stock_doc_create(a, &n, None).await.unwrap_err().code,
        "slip_no_taken"
    );
    let list = s
        .stock_docs(
            a,
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
            Some("issue"),
        )
        .await
        .unwrap();
    assert_eq!(
        list.iter().map(|d| d.status.as_str()).collect::<Vec<_>>(),
        ["cancelled", "draft"]
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_backdated_issue_cannot_take_goods_that_arrive_later() {
    let env = setup().await;
    let a = &env.admin;
    let tk = cash(&env).await;
    let s = env.db.stock_doc();
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 20),
        vec![line("H1", "10", Some(1_000_000))],
    );
    r.account = Some(tk);
    s.stock_doc_create(a, &r, None).await.expect("receipt");
    let e = s
        .stock_doc_create(
            a,
            &slip(
                "issue",
                "XK_BAN",
                date!(2026 - 01 - 10),
                vec![line("H1", "1", None)],
            ),
            None,
        )
        .await
        .expect_err("before the receipt");
    assert_eq!(e.code, "insufficient_stock_at_date");
    s.stock_doc_create(
        a,
        &slip(
            "issue",
            "XK_BAN",
            date!(2026 - 01 - 25),
            vec![line("H1", "8", None)],
        ),
        None,
    )
    .await
    .expect("later");
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 28),
        vec![line("H1", "5", Some(500_000))],
    );
    r.account = Some(cash(&env).await);
    s.stock_doc_create(a, &r, None)
        .await
        .expect("later receipt");
    let e = s
        .stock_doc_create(
            a,
            &slip(
                "issue",
                "XK_BAN",
                date!(2026 - 01 - 21),
                vec![line("H1", "3", None)],
            ),
            None,
        )
        .await
        .expect_err("would starve the later issue");
    assert_eq!(e.code, "insufficient_stock_at_date");
    let h = s
        .stock_on_hand(a, date!(2026 - 01 - 21), Some("K1"))
        .await
        .unwrap();
    assert_eq!((h[0].qty.as_str(), h[0].available.as_str()), ("10", "2"));
}

#[tokio::test]
async fn goods_sent_to_an_agent_move_to_157_and_are_sold_from_there() {
    let env = setup().await;
    let a = &env.admin;
    let tk = cash(&env).await;
    let s = env.db.stock_doc();
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 05),
        vec![line("H1", "10", Some(1_000_000))],
    );
    r.account = Some(tk);
    s.stock_doc_create(a, &r, None).await.expect("receipt");
    let mut t = slip(
        "transfer",
        "CK_GUI",
        date!(2026 - 01 - 08),
        vec![line("H1", "6", None)],
    );
    t.account = Some("157".into());
    let v = s.stock_doc_create(a, &t, None).await.expect("consign");
    assert_eq!(v.head.doc_no, "CK2026-00001");
    let mut x = slip(
        "issue",
        "XK_BAN",
        date!(2026 - 01 - 15),
        vec![line("H1", "4", None)],
    );
    x.warehouse = "K2".into();
    s.stock_doc_create(a, &x, None)
        .await
        .expect("sold by agent");
    let mut b = slip(
        "transfer",
        "CK_VE",
        date!(2026 - 01 - 20),
        vec![line("H1", "2", None)],
    );
    b.warehouse = "K2".into();
    b.to_warehouse = Some("K1".into());
    s.stock_doc_create(a, &b, None).await.expect("back");
    let lines = s
        .stock_costing_lines(a, date!(2026 - 01 - 31), &[])
        .await
        .unwrap();
    assert_eq!(
        lines
            .iter()
            .map(|l| (l.debit_account.as_str(), l.credit_account.as_str(), l.cost))
            .collect::<Vec<_>>(),
        [
            ("157", "156", 600_000),
            ("632", "157", 400_000),
            ("156", "157", 200_000)
        ]
    );
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("costing");
    assert_eq!(net(&env, "156").await, 600_000);
    assert_eq!(net(&env, "157").await, 0);
    assert_eq!(net(&env, "632").await, 400_000);
    for r in env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .unwrap()
    {
        assert_eq!(r.difference, 0, "TK {}", r.account);
    }
    env.verify_clean().await;
}

#[tokio::test]
async fn warehouses_that_send_goods_back_and_forth_are_costed_together() {
    let env = setup().await;
    let a = &env.admin;
    let tk = cash(&env).await;
    let s = env.db.stock_doc();
    let doc = |kind: &str,
               reason: &str,
               day: u8,
               from: &str,
               to: Option<&str>,
               item: &str,
               qty: &str,
               amount| {
        let d = time::Date::from_calendar_date(2026, time::Month::January, day).unwrap();
        let mut x = slip(kind, reason, d, vec![line(item, qty, amount)]);
        x.warehouse = from.into();
        x.to_warehouse = to.map(Into::into);
        if kind == "receipt" {
            x.account = Some(tk.clone());
        }
        x
    };
    for item in ["M1", "H1", "H2"] {
        for x in [
            doc(
                "receipt",
                "NK_KHAC",
                3,
                "K1",
                None,
                item,
                "100",
                Some(1_000_003),
            ),
            doc("transfer", "CK_KHO", 5, "K1", Some("K2"), item, "60", None),
            doc(
                "receipt",
                "NK_KHAC",
                7,
                "K2",
                None,
                item,
                "30",
                Some(450_001),
            ),
            doc("transfer", "CK_KHO", 9, "K2", Some("K1"), item, "40", None),
            doc("transfer", "CK_KHO", 11, "K1", Some("K2"), item, "35", None),
            doc("issue", "XK_SX", 20, "K1", None, item, "20", None),
            doc("issue", "XK_SX", 21, "K2", None, item, "85", None),
        ] {
            s.stock_doc_create(a, &x, None).await.expect("slip");
        }
    }
    let end = date!(2026 - 01 - 31);
    env.db
        .stock()
        .stock_costing_post(a, end)
        .await
        .expect("costing");
    for r in env.db.stock().stock_reconciliation(a, end).await.unwrap() {
        assert_eq!(
            (r.difference, r.uncosted_issues),
            (0, 0),
            "TK {}",
            r.account
        );
    }
    for x in s.stock_on_hand(a, end, Some("K2")).await.unwrap() {
        assert_eq!(x.qty, "0", "{}", x.item);
    }
    assert!(s.stock_costing_lines(a, end, &[]).await.unwrap().is_empty());
    env.verify_clean().await;
}

#[tokio::test]
async fn an_account_kept_by_object_needs_the_object_when_the_slip_is_written() {
    let env = setup().await;
    let a = &env.admin;
    let s = env.db.stock_doc();
    env.object("NCC1", "supplier").await;
    let mut r = slip(
        "receipt",
        "NK_MUA",
        date!(2026 - 01 - 05),
        vec![line("H1", "10", Some(1_000_000))],
    );
    r.account = Some("331".into());
    assert_eq!(
        s.stock_doc_create(a, &r, None).await.unwrap_err().code,
        "object_required"
    );
    r.object_code = Some("NCC1".into());
    let v = s.stock_doc_create(a, &r, None).await.expect("with object");
    assert_eq!(v.head.object_code, "NCC1");
    let e = env
        .db
        .stock()
        .stock_cancel_receipt(
            a,
            v.detail[0].move_id,
            &StockCancelInput {
                reason: "x".into(),
                date: None,
            },
        )
        .await
        .expect_err("owned by the slip");
    assert_eq!(e.code, "owned_by_slip");
}

#[tokio::test]
async fn slips_of_one_day_can_be_put_in_order() {
    let env = setup().await;
    let a = &env.admin;
    let tk = cash(&env).await;
    let s = env.db.stock_doc();
    let d = date!(2026 - 01 - 10);
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 02),
        vec![line("H1", "10", Some(1_000_000))],
    );
    r.account = Some(tk);
    s.stock_doc_create(a, &r, None)
        .await
        .expect("first receipt");
    s.stock_doc_create(
        a,
        &slip("issue", "XK_BAN", d, vec![line("H1", "5", None)]),
        None,
    )
    .await
    .expect("issue");
    r.date = d;
    r.lines = vec![line("H1", "10", Some(2_000_000))];
    s.stock_doc_create(a, &r, None)
        .await
        .expect("second receipt");
    let cost = |v: Vec<CostingLine>| v[0].cost;
    assert_eq!(
        cost(s.stock_costing_lines(a, d, &[]).await.unwrap()),
        500_000
    );
    let keys: Vec<String> = s
        .stock_docs(a, d, d, None)
        .await
        .unwrap()
        .into_iter()
        .map(|x| x.key)
        .collect();
    let back: Vec<String> = keys.iter().rev().cloned().collect();
    s.stock_doc_reorder(
        a,
        &StockOrderInput {
            date: d,
            keys: back.clone(),
        },
    )
    .await
    .expect("reorder");
    assert_eq!(
        cost(s.stock_costing_lines(a, d, &[]).await.unwrap()),
        750_000
    );
    let now: Vec<String> = s
        .stock_docs(a, d, d, None)
        .await
        .unwrap()
        .into_iter()
        .map(|x| x.key)
        .collect();
    assert_eq!(now, back);
    let e = s
        .stock_doc_reorder(
            a,
            &StockOrderInput {
                date: d,
                keys: back[..1].to_vec(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "order_changed");
}

#[tokio::test]
async fn lots_are_tracked_by_quantity_with_their_expiry() {
    let env = setup().await;
    let a = &env.admin;
    let tk = cash(&env).await;
    let s = env.db.stock_doc();
    let lot = |q: &str, amount, no: &str, exp: Option<&str>| StockDocLineInput {
        lot_no: no.into(),
        expiry: exp.map(str::to_owned),
        ..line("H1", q, amount)
    };
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 05),
        vec![
            lot("5", Some(500_000), "L1", Some("2026-02-01")),
            lot("5", Some(500_000), "L2", Some("2026-06-01")),
        ],
    );
    r.account = Some(tk);
    s.stock_doc_create(a, &r, None).await.expect("receipt");
    let e = s
        .stock_doc_create(
            a,
            &slip(
                "issue",
                "XK_BAN",
                date!(2026 - 01 - 10),
                vec![lot("6", None, "L1", None)],
            ),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "insufficient_lot");
    s.stock_doc_create(
        a,
        &slip(
            "issue",
            "XK_BAN",
            date!(2026 - 01 - 10),
            vec![lot("4", None, "L1", None)],
        ),
        None,
    )
    .await
    .expect("issue from the lot");
    let b = s
        .stock_lot_balance(a, date!(2026 - 02 - 10), None)
        .await
        .unwrap();
    assert_eq!(
        b.iter()
            .map(|x| (x.lot_no.as_str(), x.qty.as_str(), x.days_left))
            .collect::<Vec<_>>(),
        [("L1", "1", Some(-9)), ("L2", "5", Some(111))]
    );
}

#[tokio::test]
async fn the_norm_of_a_product_is_replaced_as_a_whole() {
    let env = setup().await;
    let a = &env.admin;
    let s = env.db.stock_doc();
    let l = |c: &str, q: &str| NormLine {
        component: c.into(),
        qty: q.into(),
        note: String::new(),
    };
    let v = s
        .set_item_norm(
            a,
            "H1",
            &NormInput {
                lines: vec![l("M1", "0.25"), l("H2", "2")],
            },
        )
        .await
        .expect("norm");
    assert_eq!(v.lines.len(), 2);
    assert!(
        s.set_item_norm(
            a,
            "H1",
            &NormInput {
                lines: vec![l("H1", "1")]
            }
        )
        .await
        .is_err()
    );
    s.set_item_norm(a, "H1", &NormInput { lines: vec![] })
        .await
        .expect("clear");
    assert!(s.item_norms(a).await.unwrap().is_empty());
}
