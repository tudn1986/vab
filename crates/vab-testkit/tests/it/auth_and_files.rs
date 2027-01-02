use vab_store_sqlite::{Db, create_data};
use vab_testkit::*;

#[tokio::test]
async fn five_wrong_passwords_lock_the_account_and_the_right_one_is_then_refused() {
    let env = env().await;
    for i in 1..=5 {
        let e = env.db.login("admin", "sai-mat-khau").await.unwrap_err();
        assert_eq!(e.code, "invalid_credentials", "attempt {i}");
        assert_eq!(e.http_status(), 401);
    }
    let e = env.db.login("admin", "matkhau-123").await.unwrap_err();
    assert_eq!(
        e.code, "invalid_credentials",
        "even the right password waits 15 minutes on a machine never seen before; the answer does not tell a stranger so (SEC-003)"
    );
    let events = env
        .db
        .catalog_ops()
        .list_audit(&env.admin, 20)
        .await
        .unwrap();
    assert!(events.iter().any(|x| x.kind == "login_locked"));
    env.verify_clean().await;
    assert_eq!(
        env.db.login("khong-co", "x").await.unwrap_err().code,
        "invalid_credentials"
    );
}

#[tokio::test]
async fn changing_the_password_revokes_every_session() {
    let env = env().await;
    let second = env.db.login("admin", "matkhau-123").await.unwrap();
    assert!(env.db.authenticate(&second.token).await.is_ok());
    let fresh = env
        .db
        .change_password(env.admin.user_id, "matkhau-123", "matkhau-moi-456")
        .await
        .unwrap();
    assert!(
        env.db.authenticate(&second.token).await.is_err(),
        "old session is gone at once"
    );
    assert!(env.db.authenticate(&env.admin_token).await.is_err());
    assert!(
        env.db.authenticate(&fresh.token).await.is_ok(),
        "the new one works"
    );
    assert!(env.db.login("admin", "matkhau-123").await.is_err());
    assert_eq!(
        env.db
            .change_password(env.admin.user_id, "sai", "matkhau-khac-1")
            .await
            .unwrap_err()
            .code,
        "invalid_credentials"
    );
    assert_eq!(
        env.db
            .change_password(env.admin.user_id, "matkhau-moi-456", "ngan")
            .await
            .unwrap_err()
            .code,
        "weak_password"
    );
}

#[tokio::test]
async fn deactivated_users_lose_their_session_immediately_and_are_never_deleted() {
    let env = env().await;
    let ketoan = env.user("ketoan", &["KTTT"], false).await;
    let l = env.db.login("ketoan", "matkhau-456").await.unwrap();
    env.db
        .users()
        .update_user(&env.admin, ketoan.user_id, None, Some(false), None, None)
        .await
        .unwrap();
    assert!(env.db.authenticate(&l.token).await.is_err());
    assert!(env.db.login("ketoan", "matkhau-456").await.is_err());
    let users = env.db.users().list_users(&env.admin).await.unwrap();
    assert!(
        users.iter().any(|u| u.username == "ketoan" && !u.active),
        "kept, because the audit trail refers to it"
    );
    assert!(
        env.db
            .users()
            .update_user(&env.admin, env.admin.user_id, None, Some(false), None, None)
            .await
            .is_err()
    );
    let k2 = env.user("ketoan2", &["KTTT"], false).await;
    env.db
        .users()
        .update_user(&env.admin, k2.user_id, None, None, Some(true), None)
        .await
        .unwrap();
    env.db
        .users()
        .update_user(&env.admin, k2.user_id, None, None, Some(false), None)
        .await
        .unwrap();
    let kinds: Vec<String> = env
        .db
        .catalog_ops()
        .list_audit(&env.admin, 200)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert!(
        kinds.contains(&"self_posting_granted".to_owned())
            && kinds.contains(&"self_posting_revoked".to_owned())
    );
}

#[tokio::test]
async fn a_failed_creation_leaves_no_file_behind() {
    let dir = temp_dir("create-fail");
    let mut bad = create_input("hong", true);
    bad.functional_currency = "ZZZ".into();
    let e = create_data(&dir, &bad).await.map(|_| ()).unwrap_err();
    assert_eq!(e.code, "invalid_input");
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.is_empty(), "nothing is left: {left:?}");
    for (field, mut input) in [
        ("code", create_input("co hai", true)),
        ("pw", create_input("ok2", true)),
        ("fy", create_input("ok3", true)),
    ] {
        match field {
            "pw" => input.admin_password = "ngan".into(),
            "fy" => input.fy_start_month = 13,
            _ => {}
        }
        assert!(create_data(&dir, &input).await.is_err(), "{field}");
    }
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    let mut lenient_tax = create_input("mstle", true);
    lenient_tax.tax_code = "123".into();
    let app = create_data(&dir, &lenient_tax).await.unwrap();
    app.close().await;
    let first = create_data(&dir, &create_input("trung", true))
        .await
        .unwrap();
    assert_eq!(
        create_data(&dir, &create_input("trung", true))
            .await
            .map(|_| ())
            .unwrap_err()
            .code,
        "data_exists"
    );
    assert!(first.login("admin", "matkhau-123").await.is_ok());
    first.close().await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_file_from_a_newer_build_is_refused_in_vietnamese() {
    let env = env().await;
    {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query("UPDATE meta SET value = '99' WHERE key = 'schema_version'")
            .execute(&mut *c)
            .await
            .unwrap();
    }
    env.db.close().await;
    let e = Db::open_file(&env.dir.join("test.vab"))
        .await
        .map(|_| ())
        .unwrap_err();
    assert_eq!(e.code, "schema_too_new");
    assert!(
        e.message_vi.contains("phiên bản VAB mới hơn"),
        "{}",
        e.message_vi
    );
    assert_eq!(
        Db::open_file(&env.dir.join("khong-co.vab"))
            .await
            .map(|_| ())
            .unwrap_err()
            .code,
        "not_found"
    );
}

#[tokio::test]
async fn adding_a_child_account_makes_the_parent_a_header() {
    let env = env().await;
    let p = env.account("111").await;
    let child = env
        .db
        .catalog_ops()
        .add_account(
            &env.admin,
            &vab_app::input::NewAccountInput {
                move_balance: None,
                code: "1111".into(),
                name: "Tiền mặt tại quỹ chính".into(),
                parent: p,
                policy_note: "Theo quy chế hạch toán".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(child.level, 2);
    assert!(child.track_fx, "inherits the foreign-currency flag");
    let e = env
        .db
        .save_and_post(
            &env.admin,
            &voucher(
                "PT",
                time::macros::date!(2026 - 03 - 02),
                vec![line("111", "511", 1_000)],
            ),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "account_not_postable");
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PT",
                time::macros::date!(2026 - 03 - 02),
                vec![line("1111", "511", 1_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let bad = vab_app::input::NewAccountInput {
        move_balance: None,
        code: "2222".into(),
        name: "x".into(),
        parent: p,
        policy_note: String::new(),
    };
    assert_eq!(
        env.db
            .catalog_ops()
            .add_account(&env.admin, &bad)
            .await
            .unwrap_err()
            .code,
        "invalid_account_code"
    );
    assert!(
        env.db
            .catalog_ops()
            .set_account_active(&env.admin, p, false)
            .await
            .is_err()
    );
    let e = env
        .db
        .catalog_ops()
        .set_account_active(&env.admin, child.id, false)
        .await
        .unwrap_err();
    assert_eq!(e.code, "account_in_use");
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                time::macros::date!(2026 - 03 - 03),
                vec![line("511", "1111", 1_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .catalog_ops()
        .set_account_active(&env.admin, child.id, false)
        .await
        .unwrap();
    env.verify_clean().await;
}
