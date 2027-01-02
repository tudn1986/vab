use std::collections::BTreeMap;
use time::macros::date;
use vab_app::assets::*;
use vab_app::catalog_ext::ExtInput;
use vab_testkit::*;

#[tokio::test]
async fn an_asset_card_keeps_its_category() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .assets()
        .add_asset(
            a,
            &NewAssetInput {
                code: "XE1".into(),
                name: "Xe tải".into(),
                kind: "fixed".into(),
                cost_account: String::new(),
                credit_account: String::new(),
                expense_account: "6424".into(),
                cost: 600_000_000,
                salvage: 0,
                life_months: 96,
                in_service: date!(2026 - 03 - 15),
                start_rule: String::new(),
                depreciated_before: None,
                method: String::new(),
                total_units: 0,
                note: String::new(),
            },
        )
        .await
        .unwrap();
    let ce = env.db.catalog_ext();
    let mut data = BTreeMap::new();
    data.insert("category".to_owned(), "PTVT".to_owned());
    let row = ce
        .put_asset_ext(a, "XE1", &ExtInput { data: data.clone() })
        .await
        .unwrap();
    assert_eq!((row.kind.as_str(), row.key.as_str()), ("asset", "XE1"));
    let rows = ce.list_ext(a, "asset").await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].data.get("category").map(String::as_str),
        Some("PTVT")
    );
    let e = ce
        .put_asset_ext(a, "KHONGCO", &ExtInput { data })
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_found");
    env.verify_clean().await;
}
