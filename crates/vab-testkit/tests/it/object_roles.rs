use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::macros::date;
use vab_app::input::{NewObjectInput, ObjectRolesInput, UpdateObjectInput};
use vab_domain::*;
use vab_testkit::*;

#[tokio::test]
async fn setting_roles_replaces_the_set_keeps_history_and_syncs_the_derived_kind() {
    let env = env().await;
    let id = env.object("DT01", "customer").await;
    let svc = env.db.catalog_ops();

    let o = svc
        .list_objects(&env.admin)
        .await
        .unwrap()
        .into_iter()
        .find(|o| o.id == id)
        .unwrap();
    assert!(o.has_role(ObjectRole::Customer));
    assert!(!o.has_role(ObjectRole::Supplier));
    assert_eq!(o.kind.as_str(), "customer");

    let o = svc
        .set_object_roles(
            &env.admin,
            id,
            &ObjectRolesInput {
                roles: vec!["customer".into(), "supplier".into()],
            },
        )
        .await
        .unwrap();
    assert!(o.has_role(ObjectRole::Customer));
    assert!(o.has_role(ObjectRole::Supplier));
    assert!(!o.has_role(ObjectRole::Employee));
    assert_eq!(
        o.kind.as_str(),
        "customer",
        "thứ tự ưu tiên của primary_kind(): customer trước supplier"
    );

    let mut sale = line("131", "511", 1_000_000);
    sale.debit_object = Some(id);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 01), vec![sale]),
            None,
        )
        .await
        .expect("ghi sổ theo vai trò customer");
    let mut purchase = line("111", "331", 1_000_000);
    purchase.credit_object = Some(id);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 02), vec![purchase]),
            None,
        )
        .await
        .expect("ghi sổ theo vai trò supplier");

    let o = svc
        .set_object_roles(
            &env.admin,
            id,
            &ObjectRolesInput {
                roles: vec!["supplier".into()],
            },
        )
        .await
        .unwrap();
    assert!(!o.has_role(ObjectRole::Customer));
    assert!(o.has_role(ObjectRole::Supplier));
    assert_eq!(o.kind.as_str(), "supplier");
    env.verify_clean().await;
    let nets = env.nets().await;
    assert_eq!(nets["131"], 1_000_000, "chứng từ cũ không bị ảnh hưởng");

    let mut sale2 = line("131", "511", 500_000);
    sale2.debit_object = Some(id);
    let e = env
        .db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 03), vec![sale2]),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "object_role_missing", "{e:?}");
}

#[tokio::test]
async fn rejects_an_unknown_role_or_a_nonexistent_object() {
    let env = env().await;
    let id = env.object("DT02", "customer").await;
    let svc = env.db.catalog_ops();

    let e = svc
        .set_object_roles(
            &env.admin,
            id,
            &ObjectRolesInput {
                roles: vec!["ban-giam-doc".into()],
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input", "{e:?}");

    let e = svc
        .set_object_roles(
            &env.admin,
            ObjectId::new(),
            &ObjectRolesInput {
                roles: vec!["customer".into()],
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_found", "{e:?}");
}

#[tokio::test]
async fn creating_an_object_with_multiple_roles_sets_them_atomically() {
    let env = env().await;
    let svc = env.db.catalog_ops();

    let o = svc
        .add_object(
            &env.admin,
            &NewObjectInput {
                code: "DT10".into(),
                name: "Đối tượng DT10".into(),
                kind: "other".into(),
                tax_code: String::new(),
                address: String::new(),
                roles: Some(vec!["customer".into(), "supplier".into()]),
            },
        )
        .await
        .unwrap();
    assert!(o.has_role(ObjectRole::Customer));
    assert!(o.has_role(ObjectRole::Supplier));
    assert!(!o.has_role(ObjectRole::Employee));
    assert_eq!(
        o.kind.as_str(),
        "customer",
        "primary_kind() ưu tiên customer trước supplier"
    );

    let o2 = svc
        .add_object(
            &env.admin,
            &NewObjectInput {
                code: "DT11".into(),
                name: "Đối tượng DT11".into(),
                kind: "customer".into(),
                tax_code: String::new(),
                address: String::new(),
                roles: Some(vec![]),
            },
        )
        .await
        .unwrap();
    assert!(o2.roles.iter().all(|r| !r.active));
    assert_eq!(o2.kind.as_str(), "other");
}

#[tokio::test]
async fn updating_an_object_sets_fields_and_roles_in_one_atomic_call() {
    let env = env().await;
    let id = env.object("DT12", "customer").await;
    let svc = env.db.catalog_ops();

    let o = svc
        .update_object(
            &env.admin,
            id,
            &UpdateObjectInput {
                name: "Đối tượng DT12 (đổi tên)".into(),
                kind: "other".into(),
                tax_code: "0312345678".into(),
                address: "123 Lê Lợi".into(),
                roles: Some(vec!["customer".into(), "employee".into()]),
                expected: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(o.name, "Đối tượng DT12 (đổi tên)");
    assert_eq!(o.tax_code, "0312345678");
    assert_eq!(o.address, "123 Lê Lợi");
    assert!(o.has_role(ObjectRole::Customer));
    assert!(o.has_role(ObjectRole::Employee));
    assert!(!o.has_role(ObjectRole::Supplier));
    assert_eq!(o.kind.as_str(), "customer");

    let o = svc
        .update_object(
            &env.admin,
            id,
            &UpdateObjectInput {
                name: o.name.clone(),
                kind: "supplier".into(),
                tax_code: o.tax_code.clone(),
                address: o.address.clone(),
                roles: None,
                expected: None,
            },
        )
        .await
        .unwrap();
    assert!(!o.has_role(ObjectRole::Customer));
    assert!(!o.has_role(ObjectRole::Employee));
    assert!(o.has_role(ObjectRole::Supplier));
    assert_eq!(o.kind.as_str(), "supplier");
}

#[tokio::test]
async fn the_api_creates_and_edits_multi_role_objects_through_the_merged_endpoints() {
    let mut api = Api::setup("object_roles_merged").await;
    api.login("admin", "matkhau-123").await;
    let created = api
        .ok(
            "POST",
            "/api/v1/objects",
            Some(json!({
                "code": "DT13",
                "name": "Đối tượng DT13",
                "kind": "customer",
                "tax_code": "",
                "address": "",
                "roles": ["customer", "supplier"]
            })),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["kind"], "customer");
    let active = |v: &serde_json::Value| -> Vec<String> {
        v["roles"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["active"].as_bool().unwrap())
            .map(|r| r["role"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut a = active(&created);
    a.sort();
    assert_eq!(a, vec!["customer".to_owned(), "supplier".to_owned()]);

    let updated = api
        .ok(
            "PUT",
            &format!("/api/v1/objects/{id}"),
            Some(json!({
                "name": "Đối tượng DT13 (sửa)",
                "kind": "employee",
                "tax_code": "",
                "address": "",
                "roles": ["employee"]
            })),
        )
        .await;
    assert_eq!(updated["name"], "Đối tượng DT13 (sửa)");
    assert_eq!(updated["kind"], "employee");
    assert_eq!(active(&updated), vec!["employee".to_owned()]);

    let legacy = api
        .ok(
            "PUT",
            &format!("/api/v1/objects/{id}"),
            Some(json!({
                "name": "Đối tượng DT13 (sửa)",
                "kind": "supplier",
                "tax_code": "",
                "address": ""
            })),
        )
        .await;
    assert_eq!(legacy["kind"], "supplier");
    assert_eq!(active(&legacy), vec!["supplier".to_owned()]);
}

#[tokio::test]
async fn the_api_sets_roles_through_put_roles() {
    let mut api = Api::setup("object_roles").await;
    api.login("admin", "matkhau-123").await;
    let created = api
        .ok(
            "POST",
            "/api/v1/objects",
            Some(json!({
                "code": "DT03",
                "name": "Đối tượng DT03",
                "kind": "customer",
                "tax_code": "",
                "address": ""
            })),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_owned();
    let o = api
        .ok(
            "PUT",
            &format!("/api/v1/objects/{id}/roles"),
            Some(json!({ "roles": ["customer", "supplier"] })),
        )
        .await;
    assert_eq!(o["kind"], "customer");
    let active_roles: Vec<String> = o["roles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["active"].as_bool().unwrap())
        .map(|r| r["role"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        active_roles.contains(&"customer".to_owned()),
        "{active_roles:?}"
    );
    assert!(
        active_roles.contains(&"supplier".to_owned()),
        "{active_roles:?}"
    );

    let (s, v) = api
        .json(
            "PUT",
            &format!("/api/v1/objects/{id}/roles"),
            Some(json!({ "roles": ["nope"] })),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let (s, v) = api
        .json(
            "PUT",
            "/api/v1/objects/00000000-0000-0000-0000-000000000000/roles",
            Some(json!({ "roles": ["customer"] })),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
}

#[tokio::test]
async fn updating_an_object_with_stale_content_is_refused() {
    let env = env().await;
    let id = env.object("DT13", "customer").await;
    let svc = env.db.catalog_ops();
    let put = |name: &str, expected: Option<vab_app::input::ObjectExpected>| UpdateObjectInput {
        name: name.into(),
        kind: "customer".into(),
        tax_code: String::new(),
        address: String::new(),
        roles: Some(vec!["customer".into()]),
        expected,
    };
    svc.update_object(&env.admin, id, &put("Tên A", None))
        .await
        .unwrap();
    let seen = vab_app::input::ObjectExpected {
        name: "Tên A".into(),
        roles: Some(vec!["customer".into()]),
        ..Default::default()
    };
    let o = svc
        .update_object(&env.admin, id, &put("Tên B", Some(seen.clone())))
        .await
        .unwrap();
    assert_eq!(o.name, "Tên B");
    let e = svc
        .update_object(&env.admin, id, &put("Tên C", Some(seen)))
        .await
        .expect_err("stale");
    assert!(format!("{e:?}").contains("version_conflict"), "{e:?}");
    let roles_only = vab_app::input::ObjectExpected {
        name: "Tên B".into(),
        roles: Some(vec!["supplier".into()]),
        ..Default::default()
    };
    let e = svc
        .update_object(&env.admin, id, &put("Tên D", Some(roles_only)))
        .await
        .expect_err("roles");
    assert!(format!("{e:?}").contains("version_conflict"), "{e:?}");
}

#[tokio::test]
async fn data_rev_grows_after_a_change() {
    let env = env().await;
    let svc = env.db.catalog_ext();
    let a = svc.data_rev(&env.admin).await.unwrap().rev;
    env.object("DT14", "customer").await;
    let b = svc.data_rev(&env.admin).await.unwrap().rev;
    assert!(b > a, "{a} -> {b}");
}
