use time::macros::date;
use vab_domain::workflow::WorkflowAction;
use vab_reports::notes_interim::build;
use vab_reports::notes_securities::securities_tables;
use vab_testkit::*;

const M: i64 = 1_000_000;

async fn on(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("{debit}/{credit} {d}: {e:?}"));
}

fn cell(tables: &[vab_reports::notes::NoteTable], table: &str, label: &str, col: usize) -> i64 {
    tables
        .iter()
        .find(|t| t.id == table)
        .unwrap_or_else(|| panic!("không có bảng {table}"))
        .rows
        .iter()
        .find(|r| r.label.starts_with(label))
        .unwrap_or_else(|| panic!("không có dòng {label}"))
        .cells[col]
        .unwrap_or_else(|| panic!("ô trống {label}"))
}

async fn seed(env: &TestEnv) {
    on(env, date!(2026 - 01 - 15), "112", "41111", 100 * M).await;
    on(env, date!(2026 - 01 - 20), "112", "41112", 20 * M).await;
    on(env, date!(2026 - 02 - 10), "112", "4112", 5 * M).await;
    on(env, date!(2026 - 03 - 01), "112", "3431", 50 * M).await;
    on(env, date!(2026 - 03 - 25), "112", "3432", 6 * M).await;
    on(env, date!(2026 - 03 - 31), "419", "112", 8 * M).await;
    on(env, date!(2026 - 04 - 01), "112", "419", 3 * M).await;
    on(env, date!(2026 - 04 - 30), "4211", "3388", 12 * M).await;
    on(env, date!(2026 - 05 - 05), "4211", "41111", 2 * M).await;
    on(env, date!(2026 - 05 - 15), "41111", "112", 2 * M).await;
    on(env, date!(2026 - 06 - 10), "3431", "112", 10 * M).await;
    on(env, date!(2026 - 06 - 20), "3432", "41111", 4 * M).await;
    on(env, date!(2026 - 06 - 25), "3388", "112", 7 * M).await;
    on(env, date!(2026 - 06 - 30), "4211", "414", M).await;
}

#[tokio::test]
async fn the_tables_classify_issues_buybacks_repayments_and_dividends_by_contra_account() {
    let env = env_with(false).await;
    seed(&env).await;
    let (ys, q2s, q2e) = (
        date!(2026 - 01 - 01),
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    );
    let t = securities_tables(&env.db, ys, q2s, q2e).await.unwrap();
    assert_eq!(t.iter().map(|x| x.id).collect::<Vec<_>>(), ["VI.5", "VI.6"]);
    assert_eq!(t[0].columns.len(), 2);
    assert_eq!(cell(&t, "VI.5", "Phát hành cổ phiếu, góp thêm vốn", 0), 0);
    assert_eq!(
        cell(&t, "VI.5", "Phát hành cổ phiếu, góp thêm vốn", 1),
        120 * M
    );
    assert_eq!(cell(&t, "VI.5", "trong đó: cổ phiếu ưu đãi", 1), 20 * M);
    assert_eq!(
        cell(&t, "VI.5", "Phát hành cổ phiếu để trả cổ tức", 0),
        2 * M
    );
    assert_eq!(
        cell(&t, "VI.5", "Phát hành cổ phiếu do chuyển đổi", 0),
        4 * M
    );
    assert_eq!(
        cell(&t, "VI.5", "Phát hành cổ phiếu do chuyển đổi", 1),
        4 * M
    );
    assert_eq!(cell(&t, "VI.5", "Thặng dư vốn tăng", 0), 0);
    assert_eq!(cell(&t, "VI.5", "Thặng dư vốn tăng", 1), 5 * M);
    assert_eq!(cell(&t, "VI.5", "Mua lại cổ phiếu", 0), 0);
    assert_eq!(cell(&t, "VI.5", "Mua lại cổ phiếu", 1), 8 * M);
    assert_eq!(cell(&t, "VI.5", "Bán lại, tái phát hành", 0), 3 * M);
    assert_eq!(cell(&t, "VI.5", "Giảm vốn góp", 0), 2 * M);
    assert_eq!(cell(&t, "VI.5", "Phát hành trái phiếu", 0), 0);
    assert_eq!(cell(&t, "VI.5", "Phát hành trái phiếu", 1), 56 * M);
    assert_eq!(cell(&t, "VI.5", "Hoàn trả trái phiếu", 0), 10 * M);
    assert_eq!(
        cell(&t, "VI.5", "Chuyển trái phiếu thành cổ phiếu", 1),
        4 * M
    );
    assert_eq!(
        cell(&t, "VI.6", "Cổ tức, lợi nhuận được chia bằng tiền", 0),
        12 * M
    );
    assert_eq!(cell(&t, "VI.6", "Cổ tức bằng cổ phiếu", 0), 2 * M);
    assert_eq!(cell(&t, "VI.6", "Đã chi trả bằng tiền", 0), 7 * M);
    assert_eq!(cell(&t, "VI.6", "Đã chi trả bằng tiền", 1), 7 * M);

    let q1 = securities_tables(&env.db, ys, ys, date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(cell(&q1, "VI.5", "Mua lại cổ phiếu", 0), 8 * M);
    assert_eq!(cell(&q1, "VI.5", "Bán lại, tái phát hành", 1), 0);
    assert_eq!(cell(&q1, "VI.5", "Phát hành trái phiếu", 0), 56 * M);
    assert_eq!(
        cell(&q1, "VI.6", "Cổ tức, lợi nhuận được chia bằng tiền", 1),
        0
    );
}

#[tokio::test]
async fn voided_entries_and_the_closing_are_left_out_and_an_empty_ledger_gives_zero_rows() {
    let env = env_with(false).await;
    let (ys, to) = (date!(2026 - 01 - 01), date!(2026 - 06 - 30));
    let t = securities_tables(&env.db, ys, ys, to).await.unwrap();
    assert_eq!(t[0].rows.len(), 13);
    assert_eq!(t[1].rows.len(), 4);
    assert!(
        t.iter()
            .flat_map(|x| &x.rows)
            .filter(|r| r.kind != "heading")
            .all(|r| r.cells == [Some(0), Some(0)])
    );
    let id = env
        .db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 02 - 02),
                vec![line("112", "41111", 10 * M)],
            ),
            None,
        )
        .await
        .unwrap()
        .voucher
        .id;
    let t = securities_tables(&env.db, ys, ys, to).await.unwrap();
    assert_eq!(
        cell(&t, "VI.5", "Phát hành cổ phiếu, góp thêm vốn", 1),
        10 * M
    );
    env.db
        .voucher_action(&env.admin, id, WorkflowAction::Unpost, "Nhập nhầm", None)
        .await
        .unwrap();
    let t = securities_tables(&env.db, ys, ys, to).await.unwrap();
    assert_eq!(cell(&t, "VI.5", "Phát hành cổ phiếu, góp thêm vốn", 1), 0);
}

#[tokio::test]
async fn the_interim_form_carries_the_two_tables() {
    let env = env_with(false).await;
    seed(&env).await;
    let f = build(
        &env.db,
        &env.admin,
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(
        f.securities.iter().map(|x| x.id).collect::<Vec<_>>(),
        ["VI.5", "VI.6"]
    );
    assert_eq!(f.equity.len(), 2);
    assert_eq!(
        cell(&f.securities, "VI.6", "Cổ tức bằng cổ phiếu", 0),
        2 * M
    );
    let cashier = env.user("tq", &["TQ"], false).await;
    assert!(
        build(
            &env.db,
            &cashier,
            date!(2026 - 04 - 01),
            date!(2026 - 06 - 30)
        )
        .await
        .is_err()
    );
}
