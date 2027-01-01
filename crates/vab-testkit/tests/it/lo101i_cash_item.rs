use time::macros::date;
use vab_app::cash_item::{CashItemInput, CashItemPick};
use vab_catalog::Catalog;
use vab_domain::workflow::WorkflowAction;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

fn item(code: &str, kind: &str, b03: &str) -> CashItemInput {
    CashItemInput {
        id: None,
        code: code.into(),
        name: format!("Mục {code}"),
        kind: kind.into(),
        b03: b03.into(),
        note: String::new(),
        active: true,
    }
}

fn pick(code: &str) -> CashItemPick {
    CashItemPick { item: code.into() }
}

fn val(r: &StatementResult, code: &str) -> i64 {
    r.rows.iter().find(|x| x.code == code).unwrap().values[0]
}

#[tokio::test]
async fn tagged_vouchers_go_to_the_b03_line_of_their_item() {
    let env = env().await;
    let a = &env.admin;
    let svc = env.db.cash_items();
    let list = env.db.list_cash_items().await.unwrap();
    assert_eq!(list.len(), 20);
    assert!(list.iter().any(|i| i.code == "CHI02" && i.b03 == "03"));
    assert!(
        svc.save_cash_item(a, &item("thu01", "thu", "01"))
            .await
            .is_err()
    );
    assert!(
        svc.save_cash_item(a, &item("X20", "chi", "20"))
            .await
            .is_err()
    );
    assert!(
        svc.save_cash_item(a, &item("X21", "khac", ""))
            .await
            .is_err()
    );
    svc.save_cash_item(a, &item("CHI99", "chi", ""))
        .await
        .unwrap();
    svc.save_cash_item(a, &item("X1", "ca", "07"))
        .await
        .unwrap();

    let d = date!(2026 - 03 - 10);
    env.db
        .save_and_post(
            a,
            &voucher("PC", d, vec![line("6428", "111", 500_000)]),
            None,
        )
        .await
        .unwrap();
    let draft = |v: vab_app::input::VoucherInput| {
        let env = &env;
        async move {
            env.db
                .save_voucher(&env.admin, None, &v, None)
                .await
                .unwrap()
                .voucher
                .id
        }
    };
    let pc = draft(voucher("PC", d, vec![line("6428", "111", 300_000)])).await;
    let pt = draft(voucher("PT", d, vec![line("111", "3388", 200_000)])).await;
    let pc2 = draft(voucher("PC", d, vec![line("6428", "111", 50_000)])).await;
    assert!(
        svc.set_voucher_cash_item(a, pc, &pick("THU07"))
            .await
            .is_err()
    );
    assert!(
        svc.set_voucher_cash_item(a, pc, &pick("KHONGCO"))
            .await
            .is_err()
    );
    assert_eq!(
        svc.set_voucher_cash_item(a, pc, &pick("CHI02"))
            .await
            .unwrap()
            .item,
        "CHI02"
    );
    svc.set_voucher_cash_item(a, pt, &pick("THU07"))
        .await
        .unwrap();
    svc.set_voucher_cash_item(a, pc2, &pick("CHI99"))
        .await
        .unwrap();
    for id in [pc, pt, pc2] {
        env.db
            .voucher_action(a, id, WorkflowAction::SelfPost, "", None)
            .await
            .unwrap();
    }
    assert!(svc.set_voucher_cash_item(a, pc, &pick("")).await.is_err());
    assert!(svc.delete_cash_item(a, "CHI02").await.is_err());
    svc.delete_cash_item(a, "X1").await.unwrap();
    assert_eq!(svc.voucher_cash_item(a, pt).await.unwrap().item, "THU07");

    let cat = Catalog::tt99().unwrap();
    let r = run_statement(
        &env.db,
        &cat,
        "B03",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    assert_eq!(val(&r, "02"), -550_000);
    assert_eq!(val(&r, "03"), -300_000);
    assert_eq!(val(&r, "06"), 0);
    assert_eq!(val(&r, "31"), 200_000);
    assert_eq!(val(&r, "20"), -850_000);
    assert_eq!(val(&r, "40"), 200_000);
    assert_eq!(val(&r, "45"), 0);
    assert_eq!(val(&r, "50"), -650_000);
    assert!(r.checks.iter().all(|c| c.ok));
    let g = run_statement(
        &env.db,
        &cat,
        "B03G",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    assert_eq!(val(&g, "50"), -650_000);

    let s = svc
        .cash_item_summary(a, date!(2026 - 03 - 01), date!(2026 - 03 - 31))
        .await
        .unwrap();
    let row = |c: &str| s.iter().find(|x| x.code == c).cloned().unwrap();
    assert_eq!((row("CHI02").payments, row("CHI02").vouchers), (300_000, 1));
    assert_eq!(row("THU07").receipts, 200_000);
    assert_eq!(row("CHI99").payments, 50_000);
    assert_eq!(
        (row("").payments, row("").name.as_str()),
        (500_000, "Chưa gắn mục thu chi")
    );
    assert_eq!(s.last().unwrap().code, "");
    env.verify_clean().await;
}
