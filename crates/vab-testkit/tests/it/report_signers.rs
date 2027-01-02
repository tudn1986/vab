use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use vab_app::signers::ReportSigners;
use vab_testkit::*;

fn signers() -> ReportSigners {
    ReportSigners {
        place: "Thái Nguyên".into(),
        preparer_name: "Nguyễn Thị Lan".into(),
        chief_accountant_name: "Trần Văn Minh".into(),
        director_title: "Tổng giám đốc".into(),
        director_name: "Lê Quốc Hưng".into(),
    }
}

#[tokio::test]
async fn a_new_file_has_empty_signers_with_the_default_director_title() {
    let env = env().await;
    let got = env.db.signers().report_signers(&env.admin).await.unwrap();
    assert_eq!(
        got,
        ReportSigners {
            director_title: "Giám đốc".into(),
            ..ReportSigners::default()
        }
    );
    assert_eq!(got.director_title_or_default(), "Giám đốc");
    let blank = ReportSigners {
        director_title: "  ".into(),
        ..ReportSigners::default()
    };
    assert_eq!(blank.director_title_or_default(), "Giám đốc");
}

#[tokio::test]
async fn signers_are_saved_trimmed_audited_and_checked() {
    let env = env().await;
    let (db, a) = (&env.db, &env.admin);
    let saved = db
        .signers()
        .set_report_signers(
            a,
            &ReportSigners {
                place: "  Thái   Nguyên ".into(),
                ..signers()
            },
        )
        .await
        .unwrap();
    assert_eq!(saved, signers());
    assert_eq!(db.signers().report_signers(a).await.unwrap(), signers());

    let long = ReportSigners {
        director_name: "a".repeat(121),
        ..signers()
    };
    assert_eq!(
        db.signers()
            .set_report_signers(a, &long)
            .await
            .unwrap_err()
            .code,
        "invalid_input"
    );
    let ctl = ReportSigners {
        preparer_name: "Lan\u{7}".into(),
        ..signers()
    };
    assert!(db.signers().set_report_signers(a, &ctl).await.is_err());
    let nl = db
        .signers()
        .set_report_signers(
            a,
            &ReportSigners {
                preparer_name: "Lan\nNguyễn".into(),
                ..signers()
            },
        )
        .await
        .unwrap();
    assert_eq!(nl.preparer_name, "Lan Nguyễn");
    assert_eq!(
        db.signers().report_signers(a).await.unwrap().preparer_name,
        "Lan Nguyễn"
    );

    let empty = db
        .signers()
        .set_report_signers(a, &ReportSigners::default())
        .await
        .unwrap();
    assert_eq!(empty, ReportSigners::default());
    assert_eq!(empty.director_title_or_default(), "Giám đốc");

    let log = db.catalog_ops().list_audit(a, 200).await.unwrap();
    let n = log
        .iter()
        .filter(|e| e.kind == "report_signers_saved")
        .count();
    assert_eq!(
        n, 3,
        "ba lần lưu thành công được ghi nhật ký, hai lần bị từ chối thì không"
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn the_ktt_may_read_the_signers_but_only_the_admin_changes_them() {
    let env = env().await;
    let ktt = env.user("ketoan", &["KTT"], false).await;
    assert_eq!(
        env.db
            .signers()
            .report_signers(&ktt)
            .await
            .unwrap()
            .director_title,
        "Giám đốc"
    );
    let err = env
        .db
        .signers()
        .set_report_signers(&ktt, &signers())
        .await
        .unwrap_err();
    assert_eq!(err.code, "forbidden");
    env.db
        .signers()
        .set_report_signers(&env.admin, &signers())
        .await
        .unwrap();
    assert_eq!(
        env.db.signers().report_signers(&ktt).await.unwrap(),
        signers()
    );
}

#[tokio::test]
async fn the_api_saves_the_signers_and_both_note_forms_carry_them() {
    let api = Api::setup("report-signers").await;

    let (s, v) = api
        .json("GET", "/api/v1/reports/notes-b09/text?year=2026", None)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["company"]["signers"]["director_title"], "Giám đốc");
    assert_eq!(v["company"]["signers"]["preparer_name"], "");

    let (s, v) = api
        .json(
            "PUT",
            "/api/v1/settings/report-signers",
            Some(serde_json::to_value(signers()).unwrap()),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["chief_accountant_name"], "Trần Văn Minh");
    let (s, v) = api
        .json("GET", "/api/v1/settings/report-signers", None)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["director_title"], "Tổng giám đốc");

    for path in [
        "/api/v1/reports/notes-b09/text?year=2026",
        "/api/v1/reports/notes-b09a?from=2026-04-01&to=2026-06-30",
    ] {
        let (s, v) = api.json("GET", path, None).await;
        assert_eq!(s, StatusCode::OK, "{path}: {v}");
        let sg = &v["company"]["signers"];
        assert_eq!(sg["place"], "Thái Nguyên", "{path}");
        assert_eq!(sg["preparer_name"], "Nguyễn Thị Lan", "{path}");
        assert_eq!(sg["chief_accountant_name"], "Trần Văn Minh", "{path}");
        assert_eq!(sg["director_title"], "Tổng giám đốc", "{path}");
        assert_eq!(sg["director_name"], "Lê Quốc Hưng", "{path}");
    }

    let (s, v) = api.json("GET", "/api/v1/reports/print-header", None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["name"], "Công ty ACME");
    assert_eq!(v["tax_code"], "0101234567");
    assert_eq!(v["address"], "Hà Nội");
    assert_eq!(v["signers"]["chief_accountant_name"], "Trần Văn Minh");
    assert_eq!(v["signers"]["director_title"], "Tổng giám đốc");

    let (s, _) = api
        .json(
            "PUT",
            "/api/v1/settings/report-signers",
            Some(json!({ "place": "x" })),
        )
        .await;
    assert!(s.is_client_error());
}
