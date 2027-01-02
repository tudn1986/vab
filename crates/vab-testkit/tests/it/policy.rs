use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::macros::date;
use vab_app::dimensions::NewDimensionInput;
use vab_app::input::{OpeningLineInput, UpdateAccountInput};
use vab_app::policy::PolicyInput;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimKind, Dims, VoucherStatus};
use vab_testkit::*;

fn op(
    account: vab_domain::AccountId,
    side: &str,
    amount: i64,
    object: Option<vab_domain::ObjectId>,
) -> OpeningLineInput {
    OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id: object,
        currency: None,
        original: None,
        rate: None,
    }
}

async fn set(env: &TestEnv, key: &str, mode: &str, value: Option<&str>) {
    env.db
        .policy()
        .set_policy(
            &env.admin,
            key,
            &PolicyInput {
                mode: mode.into(),
                value: value.map(Into::into),
                reason: None,
            },
        )
        .await
        .unwrap();
}

fn upd(name: &str, nature: &str) -> UpdateAccountInput {
    UpdateAccountInput {
        name: name.into(),
        nature: nature.into(),
        is_contra: false,
        object_kind: None,
        track_fx: false,
        dim_required: vec![],
    }
}

#[tokio::test]
async fn the_defaults_save_an_unbalanced_opening_and_block_a_missing_object() {
    let env = env().await;
    let (a111, a131, a4118) = (
        env.account("111").await,
        env.account("131").await,
        env.account("4118").await,
    );
    let svc = env.db.closing_ops();
    let r = svc
        .set_opening(
            &env.admin,
            &[
                op(a111, "debit", 5_000_000, None),
                op(a4118, "credit", 4_000_000, None),
            ],
        )
        .await
        .unwrap();
    assert_eq!(
        (r.difference, r.difference_account.as_deref()),
        (1_000_000, Some("3388"))
    );
    let c = env.object("KH-A", "customer").await;
    let e = svc
        .set_opening(
            &env.admin,
            &[
                op(a131, "debit", 1_000_000, None),
                op(a4118, "credit", 1_000_000, None),
            ],
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "object_required", "{e:?}");
    let e = svc
        .set_opening(
            &env.admin,
            &[
                op(a111, "credit", 1_000_000, None),
                op(a4118, "debit", 1_000_000, None),
            ],
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "opening_abnormal_side", "{e:?}");
    set(&env, "opening_abnormal_side", "allow", None).await;
    let r = svc
        .set_opening(
            &env.admin,
            &[
                op(a111, "credit", 1_000_000, None),
                op(a4118, "debit", 1_000_000, None),
            ],
        )
        .await
        .unwrap();
    assert_eq!(r.difference, 0);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("ngược bên") && w.contains("111")),
        "{:?}",
        r.warnings
    );
    let _ = c;
}

#[tokio::test]
async fn an_unbalanced_opening_goes_in_when_the_policy_allows_with_the_difference_parked() {
    let env = env().await;
    let (a111, a4118, a3388) = (
        env.account("111").await,
        env.account("4118").await,
        env.account("3388").await,
    );
    set(&env, "opening_unbalanced", "allow", None).await;
    let r = env
        .db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                op(a111, "debit", 5_000_000, None),
                op(a4118, "credit", 4_000_000, None),
            ],
        )
        .await
        .unwrap();
    assert_eq!(r.difference, 1_000_000);
    assert_eq!(r.difference_account.as_deref(), Some("3388"));
    assert!(r.warnings[0].contains("lệch 1.000.000"), "{:?}", r.warnings);
    let (d, c) = env.totals().await;
    assert_eq!(d, c, "sổ vẫn cân");
    assert_eq!(
        env.nets().await["3388"],
        -1_000_000,
        "chênh lệch nằm ở dư Có 3388"
    );
    env.verify_clean().await;
    set(&env, "opening_unbalanced", "allow", Some("1388")).await;
    let r = env
        .db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                op(a111, "debit", 3_000_000, None),
                op(a4118, "credit", 3_500_000, None),
            ],
        )
        .await
        .unwrap();
    assert_eq!(r.difference, -500_000);
    assert_eq!(r.difference_account.as_deref(), Some("1388"));
    let nets = env.nets().await;
    assert_eq!(nets["1388"], 500_000);
    assert_eq!(
        nets.get("3388").copied().unwrap_or(0),
        0,
        "nhập lại thay hẳn số dư đầu cũ"
    );
    assert_eq!(a3388, env.account("3388").await);
    env.verify_clean().await;
    let e = env
        .db
        .policy()
        .set_policy(
            &env.admin,
            "opening_unbalanced",
            &PolicyInput {
                mode: "allow".into(),
                value: Some("411".into()),
                reason: None,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    let e = env
        .db
        .policy()
        .set_policy(
            &env.admin,
            "khong-co",
            &PolicyInput {
                mode: "allow".into(),
                value: None,
                reason: None,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_found");
    let e = env
        .db
        .policy()
        .set_policy(
            &env.admin,
            "opening_unbalanced",
            &PolicyInput {
                mode: "maybe".into(),
                value: None,
                reason: None,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
}

#[tokio::test]
async fn a_missing_object_and_an_abnormal_side_follow_their_policy() {
    let env = env().await;
    let (a131, a4118, a111) = (
        env.account("131").await,
        env.account("4118").await,
        env.account("111").await,
    );
    set(&env, "opening_object_missing", "allow", None).await;
    let r = env
        .db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                op(a131, "debit", 2_000_000, None),
                op(a4118, "credit", 2_000_000, None),
            ],
        )
        .await
        .unwrap();
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("131") && w.contains("chưa gắn đối tượng")),
        "{:?}",
        r.warnings
    );
    assert_eq!(env.nets().await["131"], 2_000_000);
    let ncc = env.object("NCC1", "supplier").await;
    let e = env
        .db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                op(a131, "debit", 1_000, Some(ncc)),
                op(a4118, "credit", 1_000, None),
            ],
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "object_role_missing", "{e:?}");
    set(&env, "opening_abnormal_side", "block", None).await;
    let e = env
        .db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                op(a111, "credit", 1_000_000, None),
                op(a4118, "debit", 1_000_000, None),
            ],
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "opening_abnormal_side", "{e:?}");
    assert!(e.message_vi.contains("111"));
}

#[tokio::test]
async fn only_an_administrator_changes_a_policy_but_a_chief_accountant_reads_them() {
    let env = env().await;
    let ktt = env.user("ktt", &["KTT"], true).await;
    let list = env.db.policy().list_policies(&ktt).await.unwrap();
    assert_eq!(list.len(), 6, "{list:?}");
    assert_eq!(
        list.iter()
            .find(|p| p.key == "opening_unbalanced")
            .unwrap()
            .mode,
        "allow",
        "VAB-GL-019: số dư đầu kỳ lệch luôn lưu được"
    );
    assert_eq!(
        list.iter()
            .find(|p| p.key == "opening_abnormal_side")
            .unwrap()
            .mode,
        "block",
        "Lô 101d (review lần 2, SD-07): số dư sai bên mặc định bị chặn"
    );
    let e = env
        .db
        .policy()
        .set_policy(
            &ktt,
            "opening_unbalanced",
            &PolicyInput {
                mode: "allow".into(),
                value: None,
                reason: None,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
}

#[tokio::test]
async fn account_parameters_are_edited_within_what_the_ledger_already_holds() {
    let env = env().await;
    let a131 = env.account("131").await;
    let svc = env.db.catalog_ops();
    let a = svc
        .update_account(
            &env.admin,
            a131,
            &UpdateAccountInput {
                object_kind: Some("customer".into()),
                ..upd("Phải thu khách hàng (đổi tên)", "both")
            },
        )
        .await
        .unwrap();
    assert_eq!(a.name, "Phải thu khách hàng (đổi tên)");
    assert_eq!(a.nature.as_str(), "both");
    set(&env, "opening_object_missing", "allow", None).await;
    let a111 = env.account("111").await;
    let a4118 = env.account("4118").await;
    env.db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                op(a111, "debit", 1_000, None),
                op(a4118, "credit", 1_000, None),
            ],
        )
        .await
        .unwrap();
    let e = svc
        .update_account(
            &env.admin,
            a111,
            &UpdateAccountInput {
                object_kind: Some("customer".into()),
                ..upd("Tiền mặt", "debit")
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "account_in_use", "{e:?}");
    let a141 = env.account("141").await;
    svc.update_account(
        &env.admin,
        a141,
        &UpdateAccountInput {
            object_kind: Some("employee".into()),
            ..upd("Tạm ứng", "debit")
        },
    )
    .await
    .unwrap();
    let a = svc
        .update_account(&env.admin, a141, &upd("Tạm ứng", "debit"))
        .await
        .unwrap();
    assert!(a.object_kind.is_none());
    let plain = env_with(false).await;
    let p141 = plain.account("6422").await;
    let e = plain
        .db
        .catalog_ops()
        .update_account(
            &plain.admin,
            p141,
            &UpdateAccountInput {
                track_fx: true,
                ..upd("Chi phí quản lý", "debit")
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "fx_disabled");
    let fx = env_with(true).await;
    let a112 = fx.account("112").await;
    let a = fx
        .db
        .catalog_ops()
        .update_account(
            &fx.admin,
            a112,
            &UpdateAccountInput {
                track_fx: true,
                ..upd("Tiền gửi ngân hàng", "debit")
            },
        )
        .await
        .unwrap();
    assert!(a.track_fx);
    let a6422 = fx.account("6422").await;
    fx.db
        .save_and_post(
            &fx.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 01),
                vec![line("6422", "3388", 5_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let a = fx
        .db
        .catalog_ops()
        .update_account(
            &fx.admin,
            a6422,
            &UpdateAccountInput {
                track_fx: true,
                ..upd("Chi phí quản lý", "debit")
            },
        )
        .await
        .unwrap();
    assert!(a.track_fx);
    for bad in [upd("", "debit"), upd("X", "sideways")] {
        assert_eq!(
            svc.update_account(&env.admin, a141, &bad)
                .await
                .unwrap_err()
                .code,
            "invalid_input"
        );
    }
    let e = svc
        .update_account(
            &env.admin,
            a141,
            &UpdateAccountInput {
                dim_required: vec!["color".into()],
                ..upd("X", "debit")
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
}

#[tokio::test]
async fn a_required_dimension_must_be_on_the_line_unless_the_policy_allows() {
    let env = env().await;
    let a6422 = env.account("6422").await;
    let kt = env
        .db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind: DimKind::Department,
                code: "KT".into(),
                name: "Kế toán".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap();
    env.db
        .catalog_ops()
        .update_account(
            &env.admin,
            a6422,
            &UpdateAccountInput {
                dim_required: vec!["department".into(), "department".into()],
                ..upd("Chi phí quản lý doanh nghiệp", "debit")
            },
        )
        .await
        .unwrap();
    let a = env
        .db
        .catalog_ops()
        .list_accounts(&env.admin)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.code.as_str() == "6422")
        .unwrap();
    assert_eq!(a.dim_required, vec![DimKind::Department], "trùng được gộp");
    let d = date!(2026 - 03 - 10);
    let plain = voucher("PKT", d, vec![line("6422", "111", 1_000)]);
    let e = env
        .db
        .save_and_post(&env.admin, &plain, None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "dimension_required", "{e:?}");
    assert!(e.message_vi.contains("Phòng ban"));
    let e = env
        .db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line("111", "6422", 1_000)]),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "dimension_required");
    let mut with = line("6422", "111", 1_000);
    with.dims = Dims {
        department: Some(kt.id),
        ..Dims::default()
    };
    env.db
        .save_and_post(&env.admin, &voucher("PKT", d, vec![with]), None)
        .await
        .unwrap();
    set(&env, "dimension_required", "allow", None).await;
    env.db
        .save_and_post(&env.admin, &plain, None)
        .await
        .unwrap();
    let child = env
        .db
        .catalog_ops()
        .add_account(
            &env.admin,
            &vab_app::input::NewAccountInput {
                move_balance: Some(date!(2026 - 03 - 31)),
                code: "64221".into(),
                name: "Chi phí văn phòng".into(),
                parent: a6422,
                policy_note: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(child.dim_required, vec![DimKind::Department]);
}

#[tokio::test]
async fn the_api_edits_policies_and_account_parameters_and_reports_the_opening_difference() {
    let mut api = Api::setup("policy").await;
    api.login("admin", "matkhau-123").await;
    let (s, v) = api.json("GET", "/api/v1/settings/policies", None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v.as_array().unwrap().len(), 6);
    assert_eq!(v[0]["value_label"], "Tài khoản ghi chênh lệch số dư đầu kỳ");
    let v = api
        .ok(
            "PUT",
            "/api/v1/settings/policies/opening_unbalanced",
            Some(json!({ "mode": "allow", "value": "3388" })),
        )
        .await;
    assert_eq!(v["mode"], "allow");
    assert!(!v["updated_by"].as_str().unwrap().is_empty());
    let accounts = api.ok("GET", "/api/v1/accounts", None).await;
    let find = |code: &str| {
        accounts
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["code"] == code)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (a111, a4118) = (find("111"), find("4118"));
    let r = api
        .ok(
            "POST",
            "/api/v1/opening",
            Some(json!({ "lines": [
                { "account": a111, "side": "debit", "amount": 2_000_000 },
                { "account": a4118, "side": "credit", "amount": 1_500_000 }
            ] })),
        )
        .await;
    assert_eq!(r["difference"], 500_000);
    assert_eq!(r["difference_account"], "3388");
    assert_eq!(r["warnings"].as_array().unwrap().len(), 1);
    let a = api
        .ok(
            "PUT",
            &format!("/api/v1/accounts/{a111}"),
            Some(json!({ "name": "Tiền mặt VND", "nature": "debit", "is_contra": false, "object_kind": null, "track_fx": false, "dim_required": ["project"] })),
        )
        .await;
    assert_eq!(a["name"], "Tiền mặt VND");
    assert_eq!(a["dim_required"][0], "project");
    let (s, v) = api
        .json("PUT", &format!("/api/v1/accounts/{a111}"), Some(json!({ "name": "X", "nature": "debit", "is_contra": false, "track_fx": false, "dim_required": ["nope"] })))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
}

#[tokio::test]
async fn a_voucher_missing_its_object_is_only_ever_saved_as_a_draft_never_posted() {
    let env = env().await;
    let d = date!(2026 - 03 - 05);
    let missing = voucher("PKT", d, vec![line("131", "511", 1_000_000)]);

    let e = env
        .db
        .save_voucher(&env.admin, None, &missing, None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "object_required", "{e:?}");

    set(&env, "voucher_object_missing", "allow", None).await;
    let saved = env
        .db
        .save_voucher(&env.admin, None, &missing, None)
        .await
        .unwrap();
    assert_eq!(saved.voucher.status, VoucherStatus::Draft);
    assert!(
        saved
            .warnings
            .iter()
            .any(|w| w.code == "voucher_object_missing"
                && w.message.contains("131")
                && w.message.contains("chưa chọn đối tượng")),
        "{:?}",
        saved.warnings
    );

    let e = env
        .db
        .voucher_action(
            &env.admin,
            saved.voucher.id,
            WorkflowAction::SelfPost,
            "",
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "object_required", "{e:?}");

    let e = env
        .db
        .save_and_post(&env.admin, &missing, None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "object_required", "{e:?}");
    env.verify_clean().await;
}
