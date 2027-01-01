use vab_domain::permission::{Action, Function};
use vab_testkit::*;

#[tokio::test]
async fn child_functions_follow_the_parent_per_role() {
    let env = env().await;
    let crud = Action::USE | Action::CREATE | Action::EDIT | Action::DELETE | Action::PRINT;
    env.db
        .users()
        .set_role_grants(
            &env.admin,
            "KTTH",
            &[
                (Function::Trade, crud | Action::UNPOST),
                (Function::Sale, Action::USE),
                (Function::Reports, Action::USE),
                (Function::DebtReports, Action::empty()),
            ],
        )
        .await
        .expect("grants");
    let u = env.user("muahang", &["KTTH"], true).await;
    assert!(
        u.has(Function::Purchase, Action::CREATE),
        "mua hàng theo quyền Mua bán"
    );
    assert!(u.has(Function::Purchase, Action::UNPOST));
    assert!(
        u.has(Function::Sale, Action::USE) && !u.has(Function::Sale, Action::CREATE),
        "bán hàng bị hạn chế"
    );
    assert!(u.has(Function::CashBooks, Action::USE) && u.has(Function::TaxReports, Action::USE));
    assert!(
        !u.has(Function::DebtReports, Action::USE),
        "bỏ hết quyền báo cáo công nợ"
    );
    assert!(
        !u.has(Function::Depreciation, Action::USE),
        "không có Tài sản thì không có khấu hao"
    );
    let e = env
        .db
        .partner_balances(
            &u,
            "131",
            time::macros::date!(2026 - 01 - 01),
            time::macros::date!(2026 - 03 - 01),
        )
        .await;
    assert_eq!(e.unwrap_err().code, "forbidden");

    let u2 = env.user("hai_vaitro", &["KTTH", "KTTT"], true).await;
    assert!(
        !u2.has(Function::Sale, Action::CREATE),
        "KTTT không có Mua bán nên không mở bán hàng"
    );
    env.db
        .users()
        .set_role_grants(
            &env.admin,
            "KTTT",
            &[(Function::Trade, Action::USE | Action::CREATE)],
        )
        .await
        .unwrap();
    let u3 = env.user("ba_vaitro", &["KTTH", "KTTT"], true).await;
    assert!(
        u3.has(Function::Sale, Action::CREATE),
        "vai trò thứ hai cho bán hàng theo quyền Mua bán của nó"
    );
    assert!(!u3.has(Function::DebtReports, Action::USE));
}
