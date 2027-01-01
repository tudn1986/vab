use crate::common::Api;
use crate::stock_docs::{line, setup, slip, why};
use serde_json::json;
use time::macros::date;
use vab_app::AppError;
use vab_app::dimensions::NewDimensionInput;
use vab_app::stock::*;
use vab_app::stock_doc::*;
use vab_app::trade::*;
use vab_domain::{DimId, DimKind, Dims, VoucherId};
use vab_store_sqlite::Db;
use vab_testkit::*;

async fn world() -> TestEnv {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "KDD".into(),
                name: "Hàng đi đường".into(),
            },
        )
        .await
        .expect("KDD");
    item(&env, "S1", "specific").await;
    env.object("NCC1", "supplier").await;
    env
}

async fn item(env: &TestEnv, code: &str, method: &str) {
    env.db
        .stock()
        .add_stock_item(
            &env.admin,
            &NewStockItemInput {
                code: code.into(),
                name: format!("Hàng {code}"),
                unit: "cái".into(),
                method: method.into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .expect("item");
}

fn goods(item: &str, qty: &str, amount: i64) -> TradeLine {
    TradeLine {
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        ..Default::default()
    }
}

fn purchase(d: time::Date, lines: Vec<TradeLine>) -> TradeInput {
    TradeInput::new(d, "NCC1".into(), lines)
}

async fn buy(env: &TestEnv, d: time::Date, lines: Vec<TradeLine>) -> TradeView {
    env.db
        .trade()
        .post_purchase(&env.admin, &purchase(d, lines), None)
        .await
        .expect("purchase")
}

fn vid(v: &TradeView) -> VoucherId {
    v.voucher_id.parse().expect("voucher id")
}

fn key(v: &TradeView) -> String {
    format!("v{}", v.voucher_id)
}

fn from(key: &str, n: i64) -> Option<StockLineSource> {
    Some(StockLineSource {
        key: key.into(),
        line: n,
    })
}

fn take(item: &str, qty: &str, src: Option<StockLineSource>) -> StockDocLineInput {
    StockDocLineInput {
        item: item.into(),
        qty: qty.into(),
        source: src,
        ..Default::default()
    }
}

fn issue(d: time::Date, lines: Vec<StockDocLineInput>) -> StockDocInput {
    slip("issue", "XK_QL", d, lines)
}

fn gone(r: &str) -> StockCancelInput {
    StockCancelInput {
        reason: r.into(),
        date: None,
    }
}

async fn opening(env: &TestEnv, item: &str, qty: &str, amount: i64, d: time::Date) -> StockDocView {
    let mut r = slip("receipt", "NK_KHAC", d, vec![line(item, qty, Some(amount))]);
    r.account = Some("111".into());
    env.db
        .stock_doc()
        .stock_doc_create(&env.admin, &r, None)
        .await
        .expect("opening")
}

async fn make(env: &TestEnv, input: StockDocInput) -> StockDocView {
    env.db
        .stock_doc()
        .stock_doc_create(&env.admin, &input, None)
        .await
        .expect("slip")
}

async fn refused(env: &TestEnv, input: StockDocInput) -> AppError {
    env.db
        .stock_doc()
        .stock_doc_create(&env.admin, &input, None)
        .await
        .expect_err("refused")
}

fn draft(mut i: StockDocInput) -> StockDocInput {
    i.post = false;
    i
}

async fn rows(env: &TestEnv, keys: &[&str], as_of: Option<time::Date>) -> Vec<IssueSourceRow> {
    env.db
        .stock_doc()
        .stock_issue_sources(
            &env.admin,
            &IssueSourceQuery {
                keys: keys.iter().map(|k| (*k).to_owned()).collect(),
                as_of,
                ..Default::default()
            },
        )
        .await
        .expect("sources")
}

async fn rows_ex(env: &TestEnv, k: &str, except_doc: Option<i64>) -> Vec<IssueSourceRow> {
    env.db
        .stock_doc()
        .stock_issue_sources(
            &env.admin,
            &IssueSourceQuery {
                keys: vec![k.to_owned()],
                except_doc,
                ..Default::default()
            },
        )
        .await
        .expect("sources")
}

async fn preview(env: &TestEnv) -> Vec<(String, i64)> {
    let lines = env
        .db
        .stock_doc()
        .stock_costing_lines(&env.admin, date!(2026 - 12 - 31), &[])
        .await
        .expect("preview");
    let mut v: Vec<(String, i64)> = lines.iter().map(|l| (l.item.clone(), l.cost)).collect();
    v.sort();
    v
}

async fn listed(env: &TestEnv, f: impl FnOnce(&mut IssueSourceQuery)) -> Vec<IssueSourceRow> {
    let mut q = IssueSourceQuery {
        from: Some(date!(2026 - 12 - 01)),
        to: Some(date!(2026 - 12 - 31)),
        ..Default::default()
    };
    f(&mut q);
    env.db
        .stock_doc()
        .stock_issue_sources(&env.admin, &q)
        .await
        .expect("list")
}

async fn dim(env: &TestEnv, kind: DimKind, code: &str) -> DimId {
    let input = NewDimensionInput {
        kind,
        code: code.into(),
        name: format!("Chiều {code}"),
        note: String::new(),
    };
    env.db
        .dimensions()
        .add_dimension(&env.admin, &input)
        .await
        .expect("dimension")
        .id
}

fn row<'a>(rs: &'a [IssueSourceRow], item: &str) -> &'a IssueSourceRow {
    rs.iter()
        .find(|r| r.item == item)
        .unwrap_or_else(|| panic!("không có dòng {item}"))
}

fn counts(r: &IssueSourceRow) -> [&str; 5] {
    [
        r.received.as_str(),
        r.issued.as_str(),
        r.drafted.as_str(),
        r.remaining.as_str(),
        r.over.as_str(),
    ]
}

fn nos(v: &[StockLinkView]) -> Vec<&str> {
    v.iter().map(|d| d.doc_no.as_str()).collect()
}

async fn count_of(db: &Db, table: &str) -> i64 {
    let mut c = db.write_conn().await.expect("conn");
    sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
        .fetch_one(&mut *c)
        .await
        .expect("count")
}

async fn db_nets(db: &Db) -> std::collections::HashMap<String, i64> {
    let mut c = db.write_conn().await.expect("conn");
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT a.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) FROM ledger_line l JOIN account a ON a.id = l.account_id GROUP BY a.code",
    )
    .fetch_all(&mut *c)
    .await
    .expect("nets");
    rows.into_iter().collect()
}

fn net(n: &std::collections::HashMap<String, i64>, a: &str) -> i64 {
    n.get(a).copied().unwrap_or(0)
}

#[tokio::test]
async fn an_issue_takes_goods_from_a_purchase_and_the_receipt_keeps_count() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000), goods("H2", "50", 1_000_000)],
    )
    .await;
    let k = key(&p);
    let ledger = env.nets().await;

    let r = rows(&env, &[&k], None).await;
    assert_eq!(r.len(), 2);
    let h1 = row(&r, "H1");
    assert_eq!(
        (
            h1.line,
            h1.doc_no.as_str(),
            h1.source.as_str(),
            h1.warehouse.as_str(),
            h1.account.as_str()
        ),
        (1, p.voucher_no.as_str(), "purchase", "K1", "156")
    );
    assert_eq!(
        (
            h1.method.as_str(),
            h1.partner.as_str(),
            h1.unit_price,
            h1.amount
        ),
        ("moving_average", "NCC1", Some(26_000), Some(2_600_000))
    );
    assert_eq!(counts(h1), ["100", "0", "0", "100", "0"]);
    assert_eq!(
        (
            h1.available.as_str(),
            h1.suggest.as_str(),
            h1.blocked.as_str()
        ),
        ("100", "100", "")
    );
    assert_eq!(
        (row(&r, "H2").line, row(&r, "H2").remaining.as_str()),
        (2, "50")
    );

    let x1 = make(
        &env,
        issue(date!(2026 - 12 - 10), vec![take("H1", "40", from(&k, 1))]),
    )
    .await;
    assert_eq!(
        (x1.head.doc_no.as_str(), x1.head.status.as_str()),
        ("XK2026-00001", "posted")
    );
    assert_eq!(nos(&x1.sources), [p.voucher_no.as_str()]);
    assert_eq!(
        (
            x1.sources[0].key.as_str(),
            x1.sources[0].status.as_str(),
            x1.sources[0].source.as_str()
        ),
        (k.as_str(), "posted", "purchase")
    );
    let l = &x1.sources[0].lines[0];
    assert_eq!(
        (l.line, l.source_line, l.item.as_str(), l.qty.as_str()),
        (1, 1, "H1", "40")
    );
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "40", "0", "60", "0"]);
    assert_eq!(
        (
            row(&r, "H1").available.as_str(),
            row(&r, "H1").suggest.as_str()
        ),
        ("60", "60")
    );

    let x2 = make(
        &env,
        draft(issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "25", from(&k, 1))],
        )),
    )
    .await;
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "40", "25", "60", "0"]);
    assert_eq!(row(&r, "H1").suggest, "35");
    let x3 = make(
        &env,
        draft(issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "35", from(&k, 1))],
        )),
    )
    .await;
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "40", "60", "60", "0"]);
    assert_eq!(row(&r, "H1").suggest, "0");
    let own = s
        .stock_issue_sources(
            a,
            &IssueSourceQuery {
                keys: vec![k.clone()],
                except_doc: x2.head.id,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            row(&own, "H1").drafted.as_str(),
            row(&own, "H1").suggest.as_str()
        ),
        ("35", "25")
    );

    s.stock_doc_post(a, x2.head.id.unwrap())
        .await
        .expect("post x2");
    s.stock_doc_post(a, x3.head.id.unwrap())
        .await
        .expect("post x3");
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "100", "0", "0", "0"]);
    assert_eq!(
        (
            row(&r, "H1").available.as_str(),
            row(&r, "H1").suggest.as_str()
        ),
        ("0", "0")
    );

    s.stock_doc_cancel(a, x1.head.id.unwrap(), &why("lập nhầm"))
        .await
        .expect("cancel x1");
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "60", "0", "40", "0"]);
    assert_eq!(
        (
            row(&r, "H1").available.as_str(),
            row(&r, "H1").suggest.as_str()
        ),
        ("40", "40")
    );
    let pv = s.stock_doc_get(a, &k).await.expect("receipt view");
    assert_eq!(nos(&pv.issued), ["XK2026-00002", "XK2026-00003"]);
    assert_eq!(pv.issued[0].lines[0].qty, "25");
    assert_eq!(
        nos(&env.db.trade().get_trade(a, vid(&p)).await.unwrap().issued),
        ["XK2026-00002", "XK2026-00003"]
    );
    assert_eq!(
        s.stock_doc_get(a, &x1.head.key).await.unwrap().head.status,
        "cancelled"
    );

    assert_eq!(env.nets().await, ledger, "liên kết không ghi bút toán nào");
    env.verify_clean().await;
}

#[tokio::test]
async fn one_issue_takes_goods_from_several_receipts() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    let mut nk = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 12 - 01),
        vec![line("H1", "30", Some(600_000))],
    );
    nk.account = Some("111".into());
    let nk = s.stock_doc_create(a, &nk, None).await.expect("nk");
    let p1 = buy(
        &env,
        date!(2026 - 12 - 05),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let p2 = buy(
        &env,
        date!(2026 - 12 - 08),
        vec![goods("H1", "50", 1_500_000), goods("H2", "20", 400_000)],
    )
    .await;
    let (kn, k1, k2) = (nk.head.key.clone(), key(&p1), key(&p2));
    let all = [kn.as_str(), k1.as_str(), k2.as_str()];
    let ledger = env.nets().await;

    let lines = vec![
        take("H1", "30", from(&kn, 1)),
        take("H1", "70", from(&k1, 1)),
        take("H1", "10", from(&k2, 1)),
        take("H2", "5", from(&k2, 2)),
    ];
    let x = make(&env, issue(date!(2026 - 12 - 10), lines)).await;
    let mut got: Vec<&str> = nos(&x.sources);
    got.sort_unstable();
    let mut want = vec![
        nk.head.doc_no.as_str(),
        p1.voucher_no.as_str(),
        p2.voucher_no.as_str(),
    ];
    want.sort_unstable();
    assert_eq!(got, want);
    let of = |no: &str| {
        x.sources
            .iter()
            .find(|d| d.doc_no == no)
            .unwrap_or_else(|| panic!("không có nguồn {no}"))
    };
    let shown = |no: &str| {
        of(no)
            .lines
            .iter()
            .map(|l| (l.line, l.source_line, l.item.as_str(), l.qty.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(&nk.head.doc_no), [(1, 1, "H1", "30")]);
    assert_eq!(shown(&p1.voucher_no), [(2, 1, "H1", "70")]);
    assert_eq!(
        shown(&p2.voucher_no),
        [(3, 1, "H1", "10"), (4, 2, "H2", "5")],
        "số dòng trên phiếu xuất và trên phiếu nhập đi cùng nhau"
    );

    let r = rows(&env, &all, None).await;
    let of_doc = |no: &str, item: &str| {
        r.iter()
            .find(|x| x.doc_no == no && x.item == item)
            .unwrap_or_else(|| panic!("không có dòng {item} của {no}"))
    };
    assert_eq!(
        counts(of_doc(&nk.head.doc_no, "H1")),
        ["30", "30", "0", "0", "0"]
    );
    assert_eq!(
        counts(of_doc(&p1.voucher_no, "H1")),
        ["100", "70", "0", "30", "0"]
    );
    assert_eq!(
        counts(of_doc(&p2.voucher_no, "H1")),
        ["50", "10", "0", "40", "0"]
    );
    assert_eq!(
        counts(of_doc(&p2.voucher_no, "H2")),
        ["20", "5", "0", "15", "0"]
    );
    let hand = s
        .stock_on_hand(a, date!(2026 - 12 - 31), Some("K1"))
        .await
        .unwrap();
    let qty = |item: &str| hand.iter().find(|h| h.item == item).map(|h| h.qty.clone());
    assert_eq!(
        (qty("H1").as_deref(), qty("H2").as_deref()),
        (Some("70"), Some("15"))
    );
    for k in all {
        assert_eq!(
            nos(&s.stock_doc_get(a, k).await.unwrap().issued),
            [x.head.doc_no.as_str()],
            "{k}"
        );
    }
    assert_eq!(
        nos(&env.db.trade().get_trade(a, vid(&p2)).await.unwrap().issued),
        [x.head.doc_no.as_str()]
    );
    assert_eq!(env.nets().await, ledger, "liên kết không ghi bút toán nào");

    s.stock_doc_cancel(a, x.head.id.unwrap(), &why("lập nhầm"))
        .await
        .expect("cancel");
    let r = rows(&env, &all, None).await;
    assert!(
        r.iter()
            .all(|x| x.issued == "0" && x.remaining == x.received),
        "{:?}",
        r.iter().map(counts).collect::<Vec<_>>()
    );
    assert!(s.stock_doc_get(a, &kn).await.unwrap().issued.is_empty());
    env.verify_clean().await;
}

#[tokio::test]
async fn the_second_of_two_drafts_is_refused_when_the_warehouse_runs_short() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let k = key(&p);
    let d1 = make(
        &env,
        draft(issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "70", from(&k, 1))],
        )),
    )
    .await;
    let d2 = make(
        &env,
        draft(issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "70", from(&k, 1))],
        )),
    )
    .await;
    let (i1, i2) = (d1.head.id.unwrap(), d2.head.id.unwrap());
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "0", "140", "100", "0"]);
    assert_eq!(
        row(&r, "H1").suggest,
        "0",
        "phần nằm ở hai nháp đã trừ khỏi gợi ý"
    );

    s.stock_doc_post(a, i1).await.expect("first post");
    let e = s.stock_doc_post(a, i2).await.unwrap_err();
    assert!(
        e.code.starts_with("insufficient_stock"),
        "{}: {}",
        e.code,
        e.message_vi
    );
    let still = s.stock_doc_get(a, &d2.head.key).await.unwrap();
    assert_eq!(still.head.status, "draft");
    assert_eq!(
        nos(&still.sources),
        [p.voucher_no.as_str()],
        "nháp bị từ chối vẫn gắn với phiếu nhập"
    );
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["100", "70", "70", "30", "0"]
    );

    s.stock_doc_cancel(a, i1, &why("lập nhầm"))
        .await
        .expect("cancel first");
    s.stock_doc_post(a, i2)
        .await
        .expect("second post once the goods are back");
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["100", "70", "0", "30", "0"]
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn issuing_more_than_the_receipt_is_allowed_while_the_warehouse_has_goods() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    opening(&env, "H1", "50", 1_000_000, date!(2026 - 12 - 01)).await;
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let k = key(&p);
    make(
        &env,
        issue(date!(2026 - 12 - 11), vec![take("H1", "120", from(&k, 1))]),
    )
    .await;
    let r = rows(&env, &[&k], Some(date!(2026 - 12 - 11))).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "120", "0", "0", "20"]);
    assert_eq!(
        (
            row(&r, "H1").available.as_str(),
            row(&r, "H1").suggest.as_str()
        ),
        ("30", "0")
    );
    let e = refused(
        &env,
        issue(date!(2026 - 12 - 12), vec![take("H1", "40", from(&k, 1))]),
    )
    .await;
    assert_eq!(e.code, "insufficient_stock", "{}", e.message_vi);
    opening(&env, "H1", "100", 2_000_000, date!(2026 - 12 - 20)).await;
    let e = refused(
        &env,
        issue(date!(2026 - 12 - 10), vec![take("H1", "100", from(&k, 1))]),
    )
    .await;
    assert_eq!(e.code, "insufficient_stock_at_date", "{}", e.message_vi);
    make(
        &env,
        issue(date!(2026 - 12 - 12), vec![take("H1", "30", from(&k, 1))]),
    )
    .await;
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["100", "150", "0", "0", "50"]);
    assert_eq!(s.stock_doc_get(a, &k).await.unwrap().issued.len(), 2);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_line_can_only_take_from_a_matching_posted_receipt_line() {
    let env = world().await;
    let (a, t) = (&env.admin, env.db.trade());
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000), goods("H2", "50", 1_000_000)],
    )
    .await;
    let (k, no) = (key(&p), p.voucher_no.clone());
    let msg = |e: &AppError| format!("{}: {}", e.code, e.message_vi);

    let e = refused(
        &env,
        issue(date!(2026 - 12 - 10), vec![take("H1", "1", from(&k, 5))]),
    )
    .await;
    assert!(
        e.code == "invalid_input"
            && e.message_vi
                == format!("Dòng 1: phiếu nhập {no} không có dòng hàng nhập kho ở dòng 5."),
        "{}",
        msg(&e)
    );
    let e = refused(
        &env,
        issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "1", from(&k, 1)), take("H2", "1", from(&k, 1))],
        ),
    )
    .await;
    assert!(
        e.message_vi.starts_with("Dòng 2: dòng 1 của phiếu")
            && e.message_vi.contains("là mặt hàng H1, không phải H2"),
        "{}",
        msg(&e)
    );
    let mut other = issue(date!(2026 - 12 - 10), vec![take("H1", "1", from(&k, 1))]);
    other.warehouse = "K2".into();
    let e = refused(&env, other).await;
    assert!(
        e.message_vi.contains("hàng nhập vào kho K1") && e.message_vi.contains("khác kho K2"),
        "{}",
        msg(&e)
    );
    let e = refused(
        &env,
        issue(date!(2026 - 12 - 09), vec![take("H1", "1", from(&k, 1))]),
    )
    .await;
    assert!(
        e.message_vi
            .contains("ngày xuất 09/12/2026 trước ngày nhập 10/12/2026")
            && e.message_vi.contains(&no),
        "{}",
        msg(&e)
    );
    let e = refused(
        &env,
        issue(
            date!(2026 - 12 - 10),
            vec![take(
                "H1",
                "1",
                Some(StockLineSource {
                    key: "x1".into(),
                    line: 1,
                }),
            )],
        ),
    )
    .await;
    assert!(
        e.message_vi.contains("Khóa phiếu nhập không hợp lệ"),
        "{}",
        msg(&e)
    );
    let mut tr = slip(
        "transfer",
        "CK_KHO",
        date!(2026 - 12 - 10),
        vec![take("H1", "1", from(&k, 1))],
    );
    tr.to_warehouse = Some("K2".into());
    let e = refused(&env, tr).await;
    assert!(
        e.message_vi
            .contains("Chỉ phiếu xuất kho mới lấy hàng từ phiếu nhập"),
        "{}",
        msg(&e)
    );

    t.unpost_trade(a, vid(&p), &gone("sai giá"))
        .await
        .expect("unpost");
    let e = refused(
        &env,
        issue(date!(2026 - 12 - 10), vec![take("H1", "1", from(&k, 1))]),
    )
    .await;
    assert!(
        e.message_vi
            .contains(&format!("phiếu nhập {no} chưa ghi sổ hoặc đã hủy")),
        "{}",
        msg(&e)
    );
    assert!(
        rows(&env, &[&k], None).await.is_empty(),
        "phiếu chưa ghi sổ không có dòng nhập để lấy"
    );
    assert!(
        rows(
            &env,
            &["v00000000-0000-0000-0000-000000000000", "d9999"],
            None
        )
        .await
        .is_empty()
    );
    assert_eq!(
        env.db
            .stock_doc()
            .stock_issue_sources(
                a,
                &IssueSourceQuery {
                    keys: vec!["zz".into()],
                    ..Default::default()
                }
            )
            .await
            .unwrap_err()
            .code,
        "invalid_input"
    );
}

#[tokio::test]
async fn line_numbers_follow_the_document_and_transit_goods_are_blocked() {
    let env = world().await;
    let service = TradeLine {
        description: "Cước vận chuyển".into(),
        amount: 300_000,
        account: Some("6427".into()),
        ..Default::default()
    };
    let mut transit = goods("H2", "20", 500_000);
    transit.mode = Some("transit".into());
    transit.warehouse = Some("KDD".into());
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![service, goods("H1", "10", 260_000), transit],
    )
    .await;
    let k = key(&p);
    let r = rows(&env, &[&k], None).await;
    assert_eq!(
        r.iter()
            .map(|x| (
                x.item.as_str(),
                x.line,
                x.warehouse.as_str(),
                x.account.as_str()
            ))
            .collect::<Vec<_>>(),
        [("H1", 2, "K1", "156"), ("H2", 3, "KDD", "151")]
    );
    assert_eq!(row(&r, "H1").blocked, "");
    assert!(
        row(&r, "H2").blocked.contains("TK 151"),
        "{}",
        row(&r, "H2").blocked
    );
    let mut x = issue(date!(2026 - 12 - 10), vec![take("H2", "5", from(&k, 3))]);
    x.warehouse = "KDD".into();
    let e = refused(&env, x).await;
    assert!(
        e.message_vi.contains("còn đi đường (TK 151)"),
        "{}",
        e.message_vi
    );
    make(
        &env,
        issue(date!(2026 - 12 - 10), vec![take("H1", "4", from(&k, 2))]),
    )
    .await;
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["10", "4", "0", "6", "0"]
    );
    let e = refused(
        &env,
        issue(date!(2026 - 12 - 10), vec![take("H1", "1", from(&k, 1))]),
    )
    .await;
    assert!(
        e.message_vi
            .contains("không có dòng hàng nhập kho ở dòng 1"),
        "{}",
        e.message_vi
    );
}

#[tokio::test]
async fn a_numbered_receipt_slip_is_a_source_too_and_the_list_filters() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    let mut nk = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 12 - 01),
        vec![
            line("H1", "100", Some(2_000_000)),
            line("H2", "40", Some(800_000)),
        ],
    );
    nk.account = Some("111".into());
    let nk = s.stock_doc_create(a, &nk, None).await.expect("nk");
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "10", 260_000)],
    )
    .await;
    let kd = nk.head.key.clone();
    assert!(kd.starts_with('d'));
    let r = rows(&env, &[&kd], None).await;
    assert_eq!(
        (
            row(&r, "H2").line,
            row(&r, "H2").source.as_str(),
            row(&r, "H2").doc_no.as_str()
        ),
        (2, "slip", nk.head.doc_no.as_str())
    );
    assert_eq!(
        (row(&r, "H2").partner.as_str(), row(&r, "H2").unit_price),
        ("", Some(20_000))
    );
    let x = make(
        &env,
        issue(date!(2026 - 12 - 05), vec![take("H2", "10", from(&kd, 2))]),
    )
    .await;
    assert_eq!(nos(&x.sources), [nk.head.doc_no.as_str()]);
    assert_eq!(
        counts(row(&rows(&env, &[&kd], None).await, "H2")),
        ["40", "10", "0", "30", "0"]
    );
    assert_eq!(
        nos(&s.stock_doc_get(a, &kd).await.unwrap().issued),
        [x.head.doc_no.as_str()]
    );

    let keys = |v: &[IssueSourceRow]| {
        let mut k: Vec<String> = v
            .iter()
            .map(|r| format!("{}#{}", r.doc_no, r.line))
            .collect();
        k.sort();
        k
    };
    let mut want = vec![
        format!("{}#1", nk.head.doc_no),
        format!("{}#2", nk.head.doc_no),
        format!("{}#1", p.voucher_no),
    ];
    want.sort();
    assert_eq!(keys(&listed(&env, |_| {}).await), want);
    assert_eq!(
        keys(&listed(&env, |q| q.partner = Some("NCC1".into())).await),
        [format!("{}#1", p.voucher_no)]
    );
    assert_eq!(listed(&env, |q| q.item = Some("H2".into())).await.len(), 1);
    assert_eq!(
        listed(&env, |q| q.warehouse = Some("K2".into()))
            .await
            .len(),
        0
    );
    assert_eq!(
        listed(&env, |q| q.from = Some(date!(2026 - 12 - 05)))
            .await
            .len(),
        1,
        "chỉ chứng từ mua ngày 10/12"
    );
    assert_eq!(listed(&env, |q| q.only_open = true).await.len(), 3);
    let e = s
        .stock_issue_sources(
            a,
            &IssueSourceQuery {
                from: Some(date!(2026 - 12 - 31)),
                to: Some(date!(2026 - 12 - 01)),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
}

#[tokio::test]
async fn the_issue_cost_is_the_same_with_or_without_the_link_for_the_four_methods() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    let codes = [
        ("FL", "fifo"),
        ("FU", "fifo"),
        ("ML", "moving_average"),
        ("MU", "moving_average"),
        ("PL", "period_average"),
        ("PU", "period_average"),
        ("SL", "specific"),
        ("SU", "specific"),
    ];
    for (c, m) in codes {
        item(&env, c, m).await;
    }
    let mut nk = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 12 - 01),
        codes
            .iter()
            .map(|(c, _)| line(c, "100", Some(2_000_000)))
            .collect(),
    );
    nk.account = Some("111".into());
    s.stock_doc_create(a, &nk, None).await.expect("opening");
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        codes
            .iter()
            .map(|(c, _)| goods(c, "200", 5_200_000))
            .collect(),
    )
    .await;
    let k = key(&p);
    let r = rows(&env, &[&k], None).await;
    let lines: Vec<StockDocLineInput> = codes
        .iter()
        .map(|(c, m)| {
            let linked = c.ends_with('L');
            let mut l = take(
                c,
                "200",
                linked.then(|| StockLineSource {
                    key: k.clone(),
                    line: row(&r, c).line,
                }),
            );
            if *m == "specific" && !linked {
                l.lots = vec![IssueLotInput {
                    receipt_move_id: row(&r, c).receipt_move_id,
                    qty: "200".into(),
                }];
            }
            l
        })
        .collect();
    let x = make(&env, issue(date!(2026 - 12 - 10), lines)).await;
    assert_eq!(x.sources.len(), 1);
    assert_eq!(
        x.sources[0].lines.len(),
        4,
        "bốn dòng có liên kết, bốn dòng lập tay"
    );
    buy(
        &env,
        date!(2026 - 12 - 20),
        codes
            .iter()
            .map(|(c, _)| goods(c, "100", 2_900_000))
            .collect(),
    )
    .await;

    let costs = s
        .stock_costing_lines(a, date!(2026 - 12 - 31), &[])
        .await
        .expect("costing");
    let cost = |c: &str| {
        costs
            .iter()
            .find(|l| l.item == c)
            .unwrap_or_else(|| panic!("chưa tính giá {c}"))
            .cost
    };
    for (c, want) in [
        ("F", 4_600_000),
        ("M", 4_800_000),
        ("P", 5_050_000),
        ("S", 5_200_000),
    ] {
        assert_eq!(
            (cost(&format!("{c}L")), cost(&format!("{c}U"))),
            (want, want),
            "phương pháp {c}"
        );
    }
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 12 - 31))
        .await
        .expect("post costing");
    assert_eq!(
        net(&env.nets().await, "632"),
        2 * (4_600_000 + 4_800_000 + 5_050_000 + 5_200_000),
        "phiếu không khai TK Nợ: Nợ TK giá vốn của mặt hàng"
    );
    env.verify_clean().await;
    for r in env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 12 - 31))
        .await
        .unwrap()
    {
        assert_eq!(r.difference, 0, "TK {}", r.account);
    }
}

#[tokio::test]
async fn lots_expiry_and_the_main_unit_quantities_are_kept() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    opening(&env, "H1", "50", 1_000_000, date!(2026 - 12 - 01)).await;
    let mut l = goods("H1", "30.5", 793_000);
    l.lot_no = "L01".into();
    l.expiry = Some("2027-06-30".into());
    let p = buy(&env, date!(2026 - 12 - 10), vec![l]).await;
    let k = key(&p);
    let r = rows(&env, &[&k], None).await;
    assert_eq!(
        (
            row(&r, "H1").lot_no.as_str(),
            row(&r, "H1").expiry.as_deref(),
            row(&r, "H1").received.as_str()
        ),
        ("L01", Some("2027-06-30"), "30.5")
    );
    let mut x = take("H1", "20.5", from(&k, 1));
    x.lot_no = "L01".into();
    x.expiry = Some("2027-06-30".into());
    x.alt_unit = "thùng".into();
    x.alt_qty = "1.7083".into();
    let v = make(&env, issue(date!(2026 - 12 - 12), vec![x.clone()])).await;
    assert_eq!(v.sources[0].lines[0].qty, "20.5");
    let r = rows(&env, &[&k], None).await;
    assert_eq!(counts(row(&r, "H1")), ["30.5", "20.5", "0", "10", "0"]);
    assert_eq!(
        s.stock_lot_balance(a, date!(2026 - 12 - 31), Some("K1"))
            .await
            .unwrap()
            .iter()
            .map(|b| (b.lot_no.as_str(), b.qty.as_str()))
            .collect::<Vec<_>>(),
        [("L01", "10")]
    );
    let mut more = take("H1", "15", from(&k, 1));
    more.lot_no = "L01".into();
    let e = refused(&env, issue(date!(2026 - 12 - 13), vec![more])).await;
    assert_eq!(e.code, "insufficient_lot");
    let again = s.stock_doc_get(a, &v.head.key).await.unwrap();
    let il = &again.input.as_ref().unwrap().lines[0];
    assert_eq!(
        (il.alt_unit.as_str(), il.alt_qty.as_str(), il.qty.as_str()),
        ("thùng", "1.7083", "20.5")
    );
    assert_eq!(il.source, from(&k, 1));
}

#[tokio::test]
async fn the_inventory_account_and_the_warehouse_follow_the_receipt_line() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    opening(&env, "H1", "10", 200_000, date!(2026 - 12 - 01)).await;
    let mut into152 = goods("H1", "20", 520_000);
    into152.account = Some("152".into());
    let mut into_k2 = goods("H2", "7", 70_000);
    into_k2.warehouse = Some("K2".into());
    let p = buy(&env, date!(2026 - 12 - 10), vec![into152, into_k2]).await;
    let k = key(&p);
    let r = rows(&env, &[&k], None).await;
    assert_eq!(
        (
            row(&r, "H1").account.as_str(),
            row(&r, "H1").available.as_str()
        ),
        ("152", "20"),
        "tính riêng TK 152, không cộng 10 ở TK 156"
    );
    assert_eq!(
        (
            row(&r, "H2").warehouse.as_str(),
            row(&r, "H2").warehouse_name.as_str()
        ),
        ("K2", "Kho K2")
    );
    make(
        &env,
        issue(date!(2026 - 12 - 11), vec![take("H1", "5", from(&k, 1))]),
    )
    .await;
    let on_hand = s
        .stock_on_hand(a, date!(2026 - 12 - 31), Some("K1"))
        .await
        .unwrap();
    let at = |acc: &str| {
        on_hand
            .iter()
            .find(|x| x.item == "H1" && x.account == acc)
            .map(|x| x.qty.clone())
    };
    assert_eq!(
        (at("152").as_deref(), at("156").as_deref()),
        (Some("15"), Some("10"))
    );
    let r = rows(&env, &[&k], None).await;
    assert_eq!(
        (counts(row(&r, "H1")), row(&r, "H1").available.as_str()),
        (["20", "5", "0", "15", "0"], "15")
    );
    let e = refused(
        &env,
        issue(
            date!(2026 - 12 - 11),
            vec![take("H1", "1", from(&k, 1)), take("H2", "1", from(&k, 2))],
        ),
    )
    .await;
    assert!(
        e.message_vi.starts_with("Dòng 2:") && e.message_vi.contains("khác kho K1"),
        "{}",
        e.message_vi
    );
    let mut k2 = issue(date!(2026 - 12 - 11), vec![take("H2", "3", from(&k, 2))]);
    k2.warehouse = "K2".into();
    make(&env, k2).await;
    let only_k2 = s
        .stock_issue_sources(
            a,
            &IssueSourceQuery {
                keys: vec![k.clone()],
                warehouse: Some("K2".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        only_k2
            .iter()
            .map(|x| (x.item.as_str(), x.remaining.as_str()))
            .collect::<Vec<_>>(),
        [("H2", "4")]
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_line_dimension_overrides_the_slip_dimension_for_that_key_only() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    let (kt, sx) = (
        dim(&env, DimKind::Department, "KT").await,
        dim(&env, DimKind::Department, "SX").await,
    );
    let (lsx, vpp) = (
        dim(&env, DimKind::CostObject, "LSX1").await,
        dim(&env, DimKind::ExpenseItem, "VPP").await,
    );
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000), goods("H2", "50", 1_000_000)],
    )
    .await;
    let k = key(&p);
    let mut x = issue(
        date!(2026 - 12 - 10),
        vec![
            StockDocLineInput {
                dims: Dims {
                    department: Some(sx),
                    ..Default::default()
                },
                ..take("H1", "10", from(&k, 1))
            },
            take("H2", "5", from(&k, 2)),
        ],
    );
    x.dims = Dims {
        department: Some(kt),
        cost_object: Some(lsx),
        expense_item: Some(vpp),
        ..Default::default()
    };
    let v = make(&env, x).await;
    let dims = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_scalar::<_, String>(
            "SELECT dims FROM stock_move WHERE kind = 'issue' ORDER BY id",
        )
        .fetch_all(&mut *c)
        .await
        .unwrap()
    };
    let parse = |t: &str| serde_json::from_str::<Dims>(t).expect("dims");
    let (d1, d2) = (parse(&dims[0]), parse(&dims[1]));
    assert_eq!(
        (d1.department, d1.cost_object, d1.expense_item),
        (Some(sx), Some(lsx), Some(vpp)),
        "bộ phận của dòng, còn lại theo phiếu"
    );
    assert_eq!(
        (d2.department, d2.cost_object, d2.expense_item),
        (Some(kt), Some(lsx), Some(vpp)),
        "dòng không đặt thì theo phiếu"
    );
    assert_eq!(
        s.stock_doc_get(a, &v.head.key)
            .await
            .unwrap()
            .input
            .unwrap()
            .lines[0]
            .dims
            .department,
        Some(sx)
    );
    let plain = make(
        &env,
        issue(date!(2026 - 12 - 11), vec![take("H1", "1", None)]),
    )
    .await;
    assert!(plain.sources.is_empty() && plain.input.unwrap().lines[0].dims == Dims::default());
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["100", "10", "0", "90", "0"],
        "phiếu lập tay không tính vào phiếu nhập"
    );
}

#[tokio::test]
async fn editing_the_purchase_after_issuing_keeps_the_links_in_step() {
    let env = world().await;
    let (a, t, s) = (&env.admin, env.db.trade(), env.db.stock_doc());
    opening(&env, "H1", "50", 1_000_000, date!(2026 - 12 - 01)).await;
    opening(&env, "H2", "30", 600_000, date!(2026 - 12 - 01)).await;
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000), goods("H2", "50", 1_000_000)],
    )
    .await;
    let (k, no) = (key(&p), p.voucher_no.clone());
    let x = make(
        &env,
        issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "60", from(&k, 1)), take("H2", "20", from(&k, 2))],
        ),
    )
    .await;
    let xno = x.head.doc_no.clone();
    let costs = vec![("H1".to_owned(), 1_440_000), ("H2".to_owned(), 400_000)];
    assert_eq!(preview(&env).await, costs);
    let mut i = t.trade_input(a, vid(&p)).await.unwrap();

    i.memo = "Sửa diễn giải".into();
    let v = t.update_trade(a, vid(&p), &i).await.expect("memo");
    assert!(v.link_notes.is_empty(), "{:?}", v.link_notes);
    assert_eq!(nos(&v.issued), [xno.as_str()]);
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["100", "60", "0", "40", "0"]
    );
    assert_eq!(
        preview(&env).await,
        costs,
        "sửa diễn giải không đổi giá xuất của ngày đó"
    );

    i.lines[0].qty = Some("150".into());
    i.lines[0].amount = 3_900_000;
    t.update_trade(a, vid(&p), &i).await.expect("more");
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["150", "60", "0", "90", "0"]
    );
    i.lines[0].qty = Some("80".into());
    i.lines[0].amount = 2_080_000;
    let v = t.update_trade(a, vid(&p), &i).await.expect("less");
    assert!(v.link_notes.is_empty(), "{:?}", v.link_notes);
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["80", "60", "0", "20", "0"]
    );
    i.lines[0].qty = Some("50".into());
    i.lines[0].amount = 1_300_000;
    let v = t.update_trade(a, vid(&p), &i).await.expect("under");
    assert_eq!(v.link_notes.len(), 1, "{:?}", v.link_notes);
    assert!(
        v.link_notes[0].contains(&format!(
            "{no} dòng 1: số nhập nay là 50, thấp hơn 60 đã xuất"
        )) && v.link_notes[0].contains(&xno),
        "{:?}",
        v.link_notes
    );
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["50", "60", "0", "0", "10"]
    );
    i.lines[0].qty = Some("5".into());
    i.lines[0].amount = 130_000;
    let e = t.update_trade(a, vid(&p), &i).await.expect_err("negative");
    assert!(
        e.code == "would_go_negative" && e.message_vi.contains(&xno),
        "{}: {}",
        e.code,
        e.message_vi
    );
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["50", "60", "0", "0", "10"]
    );
    i.lines[0].qty = Some("100".into());
    i.lines[0].amount = 2_600_000;
    t.update_trade(a, vid(&p), &i).await.expect("back to 100");

    i.lines.swap(0, 1);
    let v = t.update_trade(a, vid(&p), &i).await.expect("reorder");
    assert_eq!(v.link_notes.len(), 2, "{:?}", v.link_notes);
    assert!(
        v.link_notes[0].contains("nay lấy từ dòng 2")
            && v.link_notes[1].contains("nay lấy từ dòng 1"),
        "{:?}",
        v.link_notes
    );
    let xv = s.stock_doc_get(a, &x.head.key).await.unwrap();
    assert_eq!(
        xv.sources[0]
            .lines
            .iter()
            .map(|l| (l.line, l.source_line, l.item.as_str()))
            .collect::<Vec<_>>(),
        [(1, 2, "H1"), (2, 1, "H2")]
    );
    let r = rows(&env, &[&k], None).await;
    assert_eq!(
        (
            row(&r, "H1").line,
            row(&r, "H1").issued.as_str(),
            row(&r, "H2").line,
            row(&r, "H2").issued.as_str()
        ),
        (2, "60", 1, "20")
    );
    i.lines.remove(0);
    let v = t.update_trade(a, vid(&p), &i).await.expect("drop line");
    assert_eq!(v.link_notes.len(), 2, "{:?}", v.link_notes);
    assert!(
        v.link_notes[0].contains("(H1)")
            && v.link_notes[0].contains("nay lấy từ dòng 1")
            && v.link_notes[0].contains("trước là dòng 2"),
        "{:?}",
        v.link_notes
    );
    assert!(
        v.link_notes[1].contains("(H2)")
            && v.link_notes[1].contains("không còn dòng nhập nào của mặt hàng này")
            && v.link_notes[1].contains(&xno),
        "{:?}",
        v.link_notes
    );
    let xv = s.stock_doc_get(a, &x.head.key).await.unwrap();
    assert_eq!((xv.head.status.as_str(), xv.detail.len()), ("posted", 2));
    assert_eq!(
        xv.sources[0]
            .lines
            .iter()
            .map(|l| (l.item.as_str(), l.source_line))
            .collect::<Vec<_>>(),
        [("H1", 1)]
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn unposting_the_purchase_names_the_issue_slips_or_drops_the_links() {
    let env = world().await;
    let (a, t, s) = (&env.admin, env.db.trade(), env.db.stock_doc());
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let k = key(&p);
    let x1 = make(
        &env,
        issue(date!(2026 - 12 - 10), vec![take("H1", "60", from(&k, 1))]),
    )
    .await;
    let x2 = make(
        &env,
        draft(issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "10", from(&k, 1))],
        )),
    )
    .await;
    for e in [
        t.unpost_trade(a, vid(&p), &gone("sai")).await.unwrap_err(),
        t.cancel_trade(a, vid(&p), &gone("sai")).await.unwrap_err(),
    ] {
        assert_eq!(e.code, "would_go_negative", "{}", e.message_vi);
        assert!(
            e.message_vi.contains(&x1.head.doc_no) && e.message_vi.contains(&x2.head.doc_no),
            "{}",
            e.message_vi
        );
    }
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["100", "60", "10", "40", "0"],
        "bị từ chối thì không đổi gì"
    );
    opening(&env, "H1", "100", 2_000_000, date!(2026 - 12 - 01)).await;
    let u = t
        .unpost_trade(a, vid(&p), &gone("sai giá"))
        .await
        .expect("unpost");
    assert_eq!(u.status, "draft");
    assert!(
        s.stock_doc_get(a, &x1.head.key)
            .await
            .unwrap()
            .sources
            .is_empty()
    );
    assert_eq!(
        s.stock_doc_get(a, &x1.head.key).await.unwrap().head.status,
        "posted"
    );
    assert_eq!(
        s.stock_doc_get(a, &x2.head.key).await.unwrap().head.status,
        "draft"
    );
    t.repost_trade(a, vid(&p)).await.expect("repost");
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["100", "0", "0", "100", "0"]
    );
    let x3 = make(
        &env,
        issue(date!(2026 - 12 - 12), vec![take("H1", "20", from(&k, 1))]),
    )
    .await;
    assert_eq!(nos(&x3.sources), [p.voucher_no.as_str()]);
    t.cancel_trade(a, vid(&p), &gone("lập nhầm"))
        .await
        .expect("cancel");
    assert!(
        s.stock_doc_get(a, &x3.head.key)
            .await
            .unwrap()
            .sources
            .is_empty()
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_numbered_receipt_slip_is_guarded_like_the_purchase() {
    let env = world().await;
    let (a, s) = (&env.admin, env.db.stock_doc());
    let mut nk = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 12 - 01),
        vec![line("H1", "100", Some(2_000_000))],
    );
    nk.account = Some("111".into());
    let nk = s.stock_doc_create(a, &nk, None).await.expect("nk");
    let kd = nk.head.key.clone();
    let x = make(
        &env,
        issue(date!(2026 - 12 - 02), vec![take("H1", "70", from(&kd, 1))]),
    )
    .await;
    let e = s
        .stock_doc_unpost(a, nk.head.id.unwrap(), &why("sai"))
        .await
        .unwrap_err();
    assert!(
        e.code == "would_go_negative" && e.message_vi.contains(&x.head.doc_no),
        "{}: {}",
        e.code,
        e.message_vi
    );
    let mut edit = nk.input.clone().unwrap();
    edit.lines[0].qty = "80".into();
    edit.lines[0].amount = Some(1_600_000);
    edit.version = Some(nk.version);
    let v = s
        .stock_doc_update(a, nk.head.id.unwrap(), &edit)
        .await
        .expect("edit");
    assert!(v.link_notes.is_empty(), "{:?}", v.link_notes);
    assert_eq!(
        counts(row(&rows(&env, &[&kd], None).await, "H1")),
        ["80", "70", "0", "10", "0"]
    );
    edit.lines[0].qty = "60".into();
    edit.version = None;
    let e = s
        .stock_doc_update(a, nk.head.id.unwrap(), &edit)
        .await
        .unwrap_err();
    assert!(
        e.code == "would_go_negative",
        "{}: {}",
        e.code,
        e.message_vi
    );
    s.stock_doc_cancel(a, x.head.id.unwrap(), &why("lập nhầm"))
        .await
        .expect("cancel x");
    s.stock_doc_unpost(a, nk.head.id.unwrap(), &why("sai giá"))
        .await
        .expect("unpost");
    env.verify_clean().await;
}

#[tokio::test]
async fn the_issue_slip_changes_until_it_is_costed_and_then_locks_the_purchase() {
    let env = world().await;
    let (a, t, s) = (&env.admin, env.db.trade(), env.db.stock_doc());
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let k = key(&p);
    let x = make(
        &env,
        draft(issue(
            date!(2026 - 12 - 10),
            vec![take("H1", "60", from(&k, 1))],
        )),
    )
    .await;
    let xid = x.head.id.unwrap();
    assert_eq!(
        counts(row(&rows_ex(&env, &k, None).await, "H1")),
        ["100", "0", "60", "100", "0"]
    );
    let mut e = x.input.clone().unwrap();
    e.lines[0].qty = "30".into();
    s.stock_doc_update(a, xid, &e).await.expect("edit draft");
    assert_eq!(
        counts(row(&rows_ex(&env, &k, None).await, "H1")),
        ["100", "0", "30", "100", "0"]
    );
    s.stock_doc_post(a, xid).await.expect("post");
    assert_eq!(
        counts(row(&rows_ex(&env, &k, None).await, "H1")),
        ["100", "30", "0", "70", "0"]
    );
    s.stock_doc_unpost(a, xid, &why("sửa"))
        .await
        .expect("unpost");
    assert_eq!(
        counts(row(&rows_ex(&env, &k, None).await, "H1")),
        ["100", "0", "30", "100", "0"]
    );
    let mut manual = e.clone();
    manual.lines[0].source = None;
    s.stock_doc_update(a, xid, &manual).await.expect("manual");
    assert_eq!(
        counts(row(&rows_ex(&env, &k, None).await, "H1")),
        ["100", "0", "0", "100", "0"]
    );
    s.stock_doc_update(a, xid, &e).await.expect("linked again");
    s.stock_doc_post(a, xid).await.expect("post again");
    s.stock_costing_post_items(a, date!(2026 - 12 - 31), &[])
        .await
        .expect("costing");
    assert_eq!(
        s.stock_doc_get(a, &x.head.key).await.unwrap().head.amount,
        Some(780_000),
        "30 × 26.000"
    );
    assert_eq!(
        s.stock_doc_update(a, xid, &e).await.unwrap_err().code,
        "issue_costed"
    );
    assert_eq!(
        s.stock_doc_cancel(a, xid, &why("x"))
            .await
            .unwrap_err()
            .code,
        "issue_costed"
    );
    let mut i = t.trade_input(a, vid(&p)).await.unwrap();
    i.memo = "Sửa".into();
    let err = t.update_trade(a, vid(&p), &i).await.unwrap_err();
    assert!(
        err.message_vi.contains(&x.head.doc_no),
        "{}: {}",
        err.code,
        err.message_vi
    );
    let err = t.unpost_trade(a, vid(&p), &gone("sai")).await.unwrap_err();
    assert!(
        err.message_vi.contains(&x.head.doc_no),
        "{}: {}",
        err.code,
        err.message_vi
    );
    env.db
        .stock_doc()
        .stock_costing_redo(
            a,
            &CostingRedoInput {
                from: date!(2026 - 12 - 01),
                to: None,
                reason: "tính lại".into(),
                preview: false,
            },
        )
        .await
        .expect("redo");
    t.update_trade(a, vid(&p), &i)
        .await
        .expect("edit after undo");
    env.verify_clean().await;
}

#[tokio::test]
async fn specific_cost_items_are_bound_to_the_lot_of_the_receipt_line() {
    let env = world().await;
    let (a, t, s) = (&env.admin, env.db.trade(), env.db.stock_doc());
    let p1 = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("S1", "100", 2_600_000)],
    )
    .await;
    let p2 = buy(
        &env,
        date!(2026 - 12 - 11),
        vec![goods("S1", "50", 1_500_000)],
    )
    .await;
    let (k1, k2) = (key(&p1), key(&p2));
    let r = rows(&env, &[&k1, &k2], None).await;
    assert_eq!(
        r.iter()
            .map(|x| (x.method.as_str(), x.receipt_move_id > 0))
            .collect::<Vec<_>>(),
        [("specific", true), ("specific", true)]
    );
    let x = make(
        &env,
        issue(date!(2026 - 12 - 12), vec![take("S1", "30", from(&k2, 1))]),
    )
    .await;
    s.stock_costing_post_items(a, date!(2026 - 12 - 31), &[])
        .await
        .expect("costing");
    assert_eq!(
        s.stock_doc_get(a, &x.head.key).await.unwrap().head.amount,
        Some(900_000)
    );
    s.stock_costing_redo(
        a,
        &CostingRedoInput {
            from: date!(2026 - 12 - 01),
            to: None,
            reason: "thử".into(),
            preview: false,
        },
    )
    .await
    .expect("redo");
    let mut i = t.trade_input(a, vid(&p2)).await.unwrap();
    i.lines[0].qty = Some("60".into());
    i.lines[0].amount = 1_800_000;
    for e in [
        t.update_trade(a, vid(&p2), &i).await.unwrap_err(),
        t.unpost_trade(a, vid(&p2), &gone("sai")).await.unwrap_err(),
    ] {
        assert_eq!(e.code, "receipt_in_use", "{}", e.message_vi);
        assert!(e.message_vi.contains(&x.head.doc_no), "{}", e.message_vi);
    }
    let mut j = t.trade_input(a, vid(&p1)).await.unwrap();
    j.memo = "Sửa".into();
    t.update_trade(a, vid(&p1), &j)
        .await
        .expect("other lot is free");
    s.stock_doc_cancel(a, x.head.id.unwrap(), &why("lập nhầm"))
        .await
        .expect("cancel");
    t.update_trade(a, vid(&p2), &i)
        .await
        .expect("lot is free again");
    env.verify_clean().await;
}

#[tokio::test]
async fn a_locked_period_refuses_linked_issues_and_purchase_edits() {
    let env = world().await;
    let (a, t, s) = (&env.admin, env.db.trade(), env.db.stock_doc());
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let k = key(&p);
    make(
        &env,
        issue(date!(2026 - 12 - 12), vec![take("H1", "10", from(&k, 1))]),
    )
    .await;
    for per in env.db.catalog_ops().list_periods(a).await.unwrap() {
        env.db.catalog_ops().lock_period(a, per.id).await.unwrap();
    }
    let e = s
        .stock_doc_create(
            a,
            &issue(date!(2026 - 12 - 20), vec![take("H1", "5", from(&k, 1))]),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "period_closed", "{}", e.message_vi);
    let mut i = t.trade_input(a, vid(&p)).await.unwrap();
    i.memo = "Sửa".into();
    assert_eq!(
        t.update_trade(a, vid(&p), &i).await.unwrap_err().code,
        "period_closed"
    );
    assert_eq!(
        counts(row(&rows(&env, &[&k], None).await, "H1")),
        ["100", "10", "0", "90", "0"]
    );
}

#[tokio::test]
async fn price_and_supplier_are_hidden_without_the_purchase_right() {
    let env = world().await;
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let k = key(&p);
    let pay = env.user("ketoan", &["KTTT"], false).await;
    let seen = env
        .db
        .stock_doc()
        .stock_issue_sources(
            &pay,
            &IssueSourceQuery {
                keys: vec![k.clone()],
                ..Default::default()
            },
        )
        .await
        .expect("stock right is enough");
    let r = row(&seen, "H1");
    assert_eq!(
        (
            r.partner.as_str(),
            r.partner_name.as_str(),
            r.unit_price,
            r.amount
        ),
        ("", "", None, None)
    );
    assert_eq!(
        (r.received.as_str(), r.remaining.as_str(), r.doc_no.as_str()),
        ("100", "100", p.voucher_no.as_str())
    );
    let full = rows(&env, &[&k], None).await;
    assert_eq!(
        (
            row(&full, "H1").partner.as_str(),
            row(&full, "H1").unit_price
        ),
        ("NCC1", Some(26_000))
    );
}

#[tokio::test]
async fn an_older_file_opens_unchanged_and_old_documents_have_no_links() {
    let env = world().await;
    let a = &env.admin;
    opening(&env, "H1", "20", 400_000, date!(2026 - 12 - 01)).await;
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    let old = make(
        &env,
        issue(date!(2026 - 12 - 11), vec![take("H1", "10", None)]),
    )
    .await;
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 12 - 31))
        .await
        .expect("costing");
    let tables = [
        "voucher",
        "ledger_entry",
        "ledger_line",
        "stock_move",
        "stock_doc",
        "trade_doc",
    ];
    let mut before = Vec::new();
    for tb in tables {
        before.push(count_of(&env.db, tb).await);
    }
    let nets = env.nets().await;
    {
        let mut c = env.db.write_conn().await.unwrap();
        for sql in crate::hoan_thien::WITHOUT_0073
            .iter()
            .chain(&crate::hoan_thien::WITHOUT_0072)
            .chain(&crate::hoan_thien::WITHOUT_0069)
            .chain(&crate::hoan_thien::WITHOUT_0068)
            .chain(&crate::hoan_thien::WITHOUT_0067)
        {
            sqlx::query(*sql).execute(&mut *c).await.unwrap();
        }
        for sql in [
            "DROP TABLE stock_doc_line_source",
            "UPDATE meta SET value = '64' WHERE key = 'schema_version'",
        ] {
            sqlx::query(sql).execute(&mut *c).await.unwrap();
        }
        for sql in WITHOUT_0065 {
            sqlx::query(sql).execute(&mut *c).await.unwrap();
        }
    }
    env.db.close().await;
    let db = Db::open_file(&env.dir.join("test.vab"))
        .await
        .expect("migrates from 64");
    let version: String = {
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_scalar("SELECT value FROM meta WHERE key = 'schema_version'")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(version, vab_store_sqlite::SCHEMA_VERSION.to_string());
    for (tb, n) in tables.iter().zip(&before) {
        assert_eq!(count_of(&db, tb).await, *n, "{tb} không đổi");
    }
    assert_eq!(count_of(&db, "stock_doc_line_source").await, 0);
    assert_eq!(net(&nets, "632"), 250_000);
    assert_eq!(
        db_nets(&db).await.get("632").copied(),
        Some(250_000),
        "sổ cái không đổi sau khi lên cấu trúc mới"
    );
    assert!(db.verify().await.unwrap().ok());
    let sd = db.stock_doc();
    let ov = sd.stock_doc_get(a, &old.head.key).await.unwrap();
    assert!(ov.sources.is_empty() && ov.issued.is_empty());
    assert!(
        db.trade()
            .get_trade(a, vid(&p))
            .await
            .unwrap()
            .issued
            .is_empty()
    );
    let q = IssueSourceQuery {
        keys: vec![key(&p)],
        ..Default::default()
    };
    let r = sd.stock_issue_sources(a, &q).await.unwrap();
    assert_eq!(
        counts(row(&r, "H1")),
        ["100", "0", "0", "100", "0"],
        "phiếu xuất cũ không được đoán để gắn"
    );
    let x = sd
        .stock_doc_create(
            a,
            &issue(
                date!(2026 - 12 - 12),
                vec![take("H1", "40", from(&key(&p), 1))],
            ),
            None,
        )
        .await
        .expect("linked after migration");
    assert_eq!(nos(&x.sources), [p.voucher_no.as_str()]);
    assert_eq!(count_of(&db, "stock_doc_line_source").await, 1);
    db.close().await;
}

#[tokio::test]
async fn a_file_at_66_without_65_gets_the_missing_part_once() {
    let env = world().await;
    let a = &env.admin;
    let p = buy(
        &env,
        date!(2026 - 12 - 10),
        vec![goods("H1", "100", 2_600_000)],
    )
    .await;
    make(
        &env,
        issue(
            date!(2026 - 12 - 12),
            vec![take("H1", "40", from(&key(&p), 1))],
        ),
    )
    .await;
    let nets = env.nets().await;
    {
        let mut c = env.db.write_conn().await.unwrap();
        for sql in crate::hoan_thien::WITHOUT_0073
            .iter()
            .chain(&crate::hoan_thien::WITHOUT_0072)
            .chain(&crate::hoan_thien::WITHOUT_0069)
            .chain(&crate::hoan_thien::WITHOUT_0068)
            .chain(&WITHOUT_0065)
            .chain(&crate::hoan_thien::WITHOUT_0067)
        {
            sqlx::query(*sql).execute(&mut *c).await.unwrap();
        }
        sqlx::query("UPDATE meta SET value = '66' WHERE key = 'schema_version'")
            .execute(&mut *c)
            .await
            .unwrap();
    }
    env.db.close().await;
    let path = env.dir.join("test.vab");
    let copies = || {
        std::fs::read_dir(vab_store_sqlite::backup::backups_dir(&env.dir)).map_or(0, |d| {
            d.filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("before-migrate-v66")
            })
            .count()
        })
    };
    let before = copies();
    for _ in 0..2 {
        let db = Db::open_file(&path).await.expect("fills in 65");
        let mut c = db.write_conn().await.unwrap();
        let version: String =
            sqlx::query_scalar("SELECT value FROM meta WHERE key = 'schema_version'")
                .fetch_one(&mut *c)
                .await
                .unwrap();
        assert_eq!(version, vab_store_sqlite::SCHEMA_VERSION.to_string());
        let unseen: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(unseen), 0) FROM trade_line")
            .fetch_one(&mut *c)
            .await
            .unwrap();
        assert_eq!(unseen, 0);
        drop(c);
        assert_eq!(count_of(&db, "stock_doc_line_source").await, 1);
        assert_eq!(db_nets(&db).await, nets);
        assert!(db.verify().await.unwrap().ok());
        assert_eq!(
            db.trade().get_trade(a, vid(&p)).await.unwrap().unseen_cells,
            0
        );
        db.close().await;
        assert_eq!(
            copies(),
            before + 1,
            "một bản sao lưu, lần mở sau không sao lưu nữa"
        );
    }
}

pub(crate) const WITHOUT_0065: [&str; 8] = [
    "DROP INDEX trade_line_unseen",
    "DROP INDEX trade_doc_partner",
    "DROP INDEX voucher_line_credit_object",
    "DROP INDEX voucher_line_credit_account",
    "ALTER TABLE trade_line DROP COLUMN unseen",
    "ALTER TABLE trade_line DROP COLUMN seller_unit",
    "ALTER TABLE trade_line DROP COLUMN seller_name",
    "ALTER TABLE trade_line DROP COLUMN seller_code",
];

#[tokio::test]
async fn the_issue_sources_endpoint_and_the_two_way_view_over_http() {
    let api = Api::setup("issue_links").await;
    api.ok(
        "POST",
        "/api/v1/stock/warehouses",
        Some(json!({ "code": "K1", "name": "Kho" })),
    )
    .await;
    let item = json!({ "code": "H1", "name": "Hàng", "unit": "cái", "method": "moving_average", "inventory_account": "156", "cogs_account": "632" });
    api.ok("POST", "/api/v1/stock/items", Some(item)).await;
    api.ok("POST", "/api/v1/objects", Some(json!({ "code": "NCC1", "name": "Nhà cung cấp 1", "kind": "supplier", "tax_code": "0100109106" }))).await;
    let p = api
        .ok(
            "POST",
            "/api/v1/trade/purchases",
            Some(
                json!({ "date": "2026-12-10", "partner": "NCC1", "settlement": "credit",
            "lines": [{ "item": "H1", "warehouse": "K1", "qty": "100", "amount": 2_600_000 }] }),
            ),
        )
        .await;
    let k = format!("v{}", p["voucher_id"].as_str().unwrap());
    let base = format!("/api/v1/stock/issue-sources?keys={k}&as_of=2026-12-10");
    let r = api.ok("GET", &base, None).await;
    assert_eq!(
        (
            r[0]["key"].as_str(),
            r[0]["line"].as_i64(),
            r[0]["remaining"].as_str(),
            r[0]["suggest"].as_str()
        ),
        (Some(k.as_str()), Some(1), Some("100"), Some("100"))
    );
    assert_eq!(
        (
            r[0]["unit_price"].as_i64(),
            r[0]["partner"].as_str(),
            r[0]["source"].as_str()
        ),
        (Some(26_000), Some("NCC1"), Some("purchase"))
    );

    let body = json!({ "kind": "issue", "reason": "XK_QL", "date": "2026-12-11", "warehouse": "K1", "post": true,
        "lines": [{ "item": "H1", "qty": "40", "source": { "key": k, "line": 1 } }] });
    let x = api
        .ok("POST", "/api/v1/stock/docs", Some(body.clone()))
        .await;
    assert_eq!(
        (
            x["sources"][0]["doc_no"].as_str(),
            x["sources"][0]["lines"][0]["qty"].as_str()
        ),
        (p["voucher_no"].as_str(), Some("40"))
    );
    let pv = api
        .ok("GET", &format!("/api/v1/stock/docs/{k}"), None)
        .await;
    assert_eq!(pv["issued"][0]["doc_no"], x["doc_no"]);
    let tv = api
        .ok(
            "GET",
            &format!(
                "/api/v1/trade/documents/{}",
                p["voucher_id"].as_str().unwrap()
            ),
            None,
        )
        .await;
    assert_eq!(tv["issued"][0]["doc_no"], x["doc_no"]);
    let r = api.ok("GET", &base, None).await;
    assert_eq!(
        (
            r[0]["issued"].as_str(),
            r[0]["remaining"].as_str(),
            r[0]["available"].as_str()
        ),
        (Some("40"), Some("60"), Some("60"))
    );
    api.ok("POST", "/api/v1/stock/docs", Some(json!({ "kind": "issue", "reason": "XK_QL", "date": "2026-12-11", "warehouse": "K1", "post": true,
        "lines": [{ "item": "H1", "qty": "60", "source": { "key": k, "line": 1 } }] }))).await;
    assert_eq!(
        api.ok("GET", &format!("{base}&only_open=1"), None)
            .await
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let id = x["id"].as_i64().unwrap();
    let r = api
        .ok("GET", &format!("{base}&except_doc={id}"), None)
        .await;
    assert_eq!(
        (r[0]["issued"].as_str(), r[0]["remaining"].as_str()),
        (Some("60"), Some("40"))
    );
    for bad in ["keys=zz", "from=2026-12-31&to=2026-12-01"] {
        let (s, v) = api
            .json("GET", &format!("/api/v1/stock/issue-sources?{bad}"), None)
            .await;
        assert_eq!(s, 400, "{bad}: {v}");
    }
    api.ok("POST", "/api/v1/users", Some(json!({ "username": "ketoan", "password": "matkhau-456", "role_codes": ["KTTT"], "self_posting": false }))).await;
    let mut pay = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    pay.login("ketoan", "matkhau-456").await;
    let r = pay.ok("GET", &base, None).await;
    assert_eq!(
        (
            r[0]["partner"].as_str(),
            r[0]["unit_price"].is_null(),
            r[0]["amount"].is_null(),
            r[0]["received"].as_str()
        ),
        (Some(""), true, true, Some("100"))
    );
}
