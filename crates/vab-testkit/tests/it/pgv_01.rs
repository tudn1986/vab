use crate::common::Api;
use axum::http::StatusCode;
use serde_json::json;

fn raw_value_bomb(levels: usize) -> String {
    let mut x = String::from("1");
    for _ in 0..levels {
        let t = format!("{}{x}{}", "[".repeat(120), "]".repeat(120));
        let t = t.replace('\\', "\\u005c").replace('"', "\\u0022");
        x = format!("{{\"$serde_json::private::RawValue\":\"{t}\"}}");
    }
    x
}

async fn post(api: &Api, path: &str, body: String) -> StatusCode {
    api.raw("POST", path, "application/json", body.into_bytes())
        .await
        .0
}

#[tokio::test]
async fn sec_009_deeply_nested_json_is_refused_and_the_server_stays_up() {
    let api = Api::setup("pgv01-sec009").await;
    let conv = api
        .ok("POST", "/api/v1/ai/conversations", Some(json!({})))
        .await["id"]
        .as_i64()
        .unwrap();
    let turns = format!("/api/v1/ai/conversations/{conv}/turns");
    for levels in [120, 200] {
        let body = format!(r#"{{"text":"x","context":{}}}"#, raw_value_bomb(levels));
        assert_eq!(post(&api, &turns, body).await, StatusCode::BAD_REQUEST);
    }
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let body = format!(r#"{{"text":"x","context":{deep}}}"#);
    assert_eq!(post(&api, &turns, body).await, StatusCode::BAD_REQUEST);
    assert_eq!(
        post(&api, "/api/v1/vouchers", deep).await,
        StatusCode::BAD_REQUEST
    );
    api.ok("GET", "/api/v1/health", None).await;
}

#[test]
fn review_text_returns_the_same_words_as_the_catalog() {
    use vab_reports::review::{PACK, TAX_PL031A, catalog, text};
    for d in catalog(&vab_catalog::Catalog::tt99().expect("gói TT 99")) {
        if d.code != PACK {
            assert_eq!(d.text, text(&d.code), "{}", d.code);
        }
    }
    assert!(vab_catalog::trang_thai::cung_noi_dung(
        text(TAX_PL031A),
        vab_reports::tax_xml::PL031A_REVIEW
    ));
    assert!(!text("mã lạ").is_empty());
}

fn repo_file(path: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn sec_022_workflows_are_pinned_read_only_and_release_waits_for_tests() {
    for f in ["ci.yml", "release.yml"] {
        let text = repo_file(&format!(".github/workflows/{f}"));
        assert!(
            text.contains("permissions:\n  contents: read\n"),
            "{f}: thiếu quyền chỉ đọc"
        );
        for line in text.lines() {
            let Some((_, action)) = line.split_once("uses: ") else {
                continue;
            };
            if action.starts_with("./") {
                continue;
            }
            let sha = action
                .split_once('@')
                .map_or("", |(_, r)| r.split(' ').next().unwrap());
            assert!(
                sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
                "{f}: {action} chưa ghim theo SHA"
            );
        }
    }
    let ci = repo_file(".github/workflows/ci.yml");
    assert!(ci.contains("cargo audit") && ci.contains("cargo deny check"));
    let release = repo_file(".github/workflows/release.yml");
    for job in ["windows", "macos"] {
        assert!(
            release.contains(&format!("\n  {job}:\n    needs: [kiem-thu, kiem-chung]\n")),
            "{job} dựng gói khi chưa kiểm thử"
        );
    }
    let docker = repo_file("Dockerfile");
    for from in docker.lines().filter(|l| l.starts_with("FROM ")) {
        assert!(from.contains("@sha256:"), "{from}");
    }
    assert!(docker.contains("cargo build --release --locked"));
}

#[test]
fn sec_017_the_docker_check_declares_its_random_port() {
    let script = repo_file("scripts/build-verify.sh");
    let run = script
        .lines()
        .find(|l| l.contains("docker run -d"))
        .expect("lệnh docker run");
    assert!(
        run.contains(r#""$IMG" --allow-host "127.0.0.1:$PORT""#),
        "{run}"
    );
}
