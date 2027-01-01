use crate::common::Api;
use axum::http::StatusCode;
use axum::{Json, Router, extract::State, routing::post};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<Value>>>;

async fn fake_model(State(log): State<Log>, Json(req): Json<Value>) -> Json<Value> {
    log.lock().unwrap().push(req.clone());
    let msgs = req["messages"].as_array().cloned().unwrap_or_default();
    let tools_done = msgs.iter().filter(|m| m["role"] == "tool").count();
    let call = |id: &str, name: &str, args: Value| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } });
    let message = match tools_done {
        0 => json!({ "role": "assistant", "content": null, "tool_calls": [
            call("c1", "doc_csv", json!({ "tep": "T1" })),
            call("c2", "tim_vat_tu", json!({ "tu_khoa": "điện" })),
        ] }),
        2 => json!({ "role": "assistant", "content": null, "tool_calls": [
            call("c3", "lap_nhap_chung_tu", json!({
                "loai": "PKT", "ngay": "05/12/2026", "dien_giai": "Chi phí điện tháng 11",
                "dong": [{ "no": "6427", "co": "335", "nguon": "T1:csv!C2", "dien_giai": "Tiền điện" }]
            })),
        ] }),
        _ => {
            json!({ "role": "assistant", "content": "Đã lập bản xem trước chi phí điện 1.500.000 đ." })
        }
    };
    Json(
        json!({ "model": "fake", "choices": [{ "message": message, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 100, "completion_tokens": 20 } }),
    )
}

async fn start_fake() -> (String, Log) {
    let log: Log = Arc::default();
    let app = Router::new()
        .route("/v1/chat/completions", post(fake_model))
        .with_state(log.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (format!("http://{addr}/v1"), log)
}

const CSV: &str = "Ngay,Dien giai,So tien\n05/12/2026,Tien dien thang 11,1500000\n";

const SKILL: &str = "---\nname: chi-phi-dien\ndescription: Lập phiếu kế toán chi phí điện từ tệp CSV của điện lực.\n\
allowed-tools: doc_csv lap_nhap_chung_tu\nmetadata:\n  vab-version: \"1.0.0\"\n---\n# Chi phí điện\n\n\
Đọc tệp CSV, lấy cột số tiền, lập PKT Nợ 6427 Có 335.\n";

async fn upload(api: &Api, conv: i64, name: &str, data: &[u8]) -> i64 {
    let f = api
        .ok(
            "POST",
            "/api/v1/ai/files",
            Some(json!({ "name": name, "total": data.len(), "conversation_id": conv })),
        )
        .await;
    let id = f["id"].as_i64().unwrap();
    let (a, b) = data.split_at(data.len() / 2);
    for part in [a, b] {
        let (s, body, _) = api
            .raw(
                "POST",
                &format!("/api/v1/ai/files/{id}/chunk"),
                "application/octet-stream",
                part.to_vec(),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    }
    id
}

async fn wait_turn(api: &Api, turn: i64) -> Value {
    for _ in 0..200 {
        let t = api
            .ok("GET", &format!("/api/v1/ai/turns/{turn}"), None)
            .await;
        if t["turn"]["status"] != "running" {
            return t;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("lượt {turn} chạy quá lâu");
}

async fn ask(api: &Api, conv: i64, file: i64) -> (Value, Value) {
    let t = api
        .ok(
            "POST",
            &format!("/api/v1/ai/conversations/{conv}/turns"),
            Some(json!({ "text": "Lập phiếu chi phí điện từ tệp này", "files": [file], "skill": "chi-phi-dien",
                "context": { "man_hinh": "vouchers" } })),
        )
        .await;
    let turn = wait_turn(api, t["turn_id"].as_i64().unwrap()).await;
    let detail = api
        .ok("GET", &format!("/api/v1/ai/conversations/{conv}"), None)
        .await;
    (turn, detail)
}

fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, c) in files {
        w.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(c.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[tokio::test]
async fn assistant_reads_file_previews_and_drafts_without_overstepping() {
    let (api, dir, secrets) = Api::setup_dirs("lo101k-ai").await;
    let (base, log) = start_fake().await;

    let conv = api
        .ok("POST", "/api/v1/ai/conversations", Some(json!({})))
        .await["id"]
        .as_i64()
        .unwrap();
    let (s, v) = api
        .json(
            "POST",
            &format!("/api/v1/ai/conversations/{conv}/turns"),
            Some(json!({ "text": "chào" })),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["code"], "ai_disabled", "{v}");

    let st = api.ok("GET", "/api/v1/ai/settings", None).await;
    let mut grants = st["ai_role_grants"].clone();
    if grants.as_object().is_none_or(|m| m.is_empty()) {
        grants = json!({ "vouchers": 2, "accounts": 1 });
    }
    api.ok(
        "PUT",
        "/api/v1/ai/settings",
        Some(json!({ "enabled": true, "provider": "local", "base_url": base, "model": "fake",
            "api_key": "bi-mat-123", "monthly_token_quota": 0, "max_drafts_per_turn": 20, "mask_pii": true,
            "ai_role_grants": grants })),
    )
    .await;
    let st = api.ok("GET", "/api/v1/ai/settings", None).await;
    assert_eq!(st["has_key"], true);
    assert!(!st.to_string().contains("bi-mat-123"), "{st}");
    assert_eq!(
        std::fs::read_to_string(secrets.join("ai-key-acme")).unwrap(),
        "bi-mat-123"
    );
    for f in ["acme.vab", "acme.vab-wal"] {
        let bytes = std::fs::read(dir.join(f)).unwrap_or_default();
        assert!(
            !bytes.windows(10).any(|w| w == b"bi-mat-123"),
            "khóa API lọt vào {f}"
        );
    }

    let sk = api
        .ok(
            "POST",
            "/api/v1/ai/skills",
            Some(json!({ "scope": "personal", "skill_md": SKILL })),
        )
        .await["id"]
        .as_i64()
        .unwrap();
    api.ok(
        "POST",
        &format!("/api/v1/ai/skills/{sk}/status"),
        Some(json!({ "to": "active" })),
    )
    .await;

    let fid = upload(&api, conv, "dien.csv", CSV.as_bytes()).await;
    let (turn, detail) = ask(&api, conv, fid).await;
    assert_eq!(turn["turn"]["status"], "done", "{turn}");
    assert_eq!(turn["turn"]["skill"], "chi-phi-dien@1.0.0", "{turn}");
    let calls = turn["calls"].as_array().unwrap();
    let tools: Vec<&str> = calls.iter().map(|c| c["tool"].as_str().unwrap()).collect();
    assert_eq!(
        tools,
        ["doc_csv", "tim_vat_tu", "lap_nhap_chung_tu"],
        "{turn}"
    );
    assert_eq!(calls[0]["ok"], true);
    assert_eq!(
        calls[1]["ok"], false,
        "công cụ ngoài allowed-tools bị từ chối: {turn}"
    );
    assert!(
        calls[1]["summary"]
            .as_str()
            .unwrap()
            .contains("allowed-tools"),
        "{turn}"
    );

    {
        let reqs = log.lock().unwrap();
        assert_eq!(reqs.len(), 3);
        let names: Vec<String> = reqs[0]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap().to_owned())
            .collect();
        assert!(
            names.contains(&"doc_csv".to_owned())
                && names.contains(&"lap_nhap_chung_tu".to_owned()),
            "{names:?}"
        );
        assert!(
            !names
                .iter()
                .any(|n| n == "tim_vat_tu" || n.starts_with("lap_nhap_mua")),
            "{names:?}"
        );
        assert!(!reqs.iter().any(|r| r.to_string().contains("bi-mat-123")));
    }

    let previews = detail["previews"].as_array().unwrap();
    assert_eq!(previews.len(), 1, "{detail}");
    let p = &previews[0];
    let line = &p["payload"]["vouchers"][0]["lines"][0];
    assert_eq!(line["amount"], 1_500_000, "{p}");
    assert_eq!(line["debit"], "6427");
    assert!(line["source"].as_str().unwrap().ends_with("csv!C2"), "{p}");
    let checks = p["payload"]["checks"].as_array().unwrap();
    assert!(
        checks
            .iter()
            .all(|c| c["ok"] == true || c["blocking"] != true),
        "kiểm tra chặn chưa đạt: {p}"
    );
    let pid = p["id"].as_i64().unwrap();

    let d = api
        .ok("POST", &format!("/api/v1/ai/previews/{pid}/draft"), None)
        .await;
    let drafts = d["drafts"].as_array().unwrap();
    assert_eq!(drafts.len(), 1, "{d}");
    assert_eq!(drafts[0]["voucher_status"], "draft", "{d}");
    assert_eq!(drafts[0]["amount"], 1_500_000);
    assert_eq!(drafts[0]["skill"], "chi-phi-dien@1.0.0", "{d}");
    let vid = drafts[0]["voucher_id"].as_str().unwrap().to_owned();
    let back = api
        .ok("GET", &format!("/api/v1/ai/drafts/by-voucher/{vid}"), None)
        .await;
    assert_eq!(back["draft"]["conversation_id"], conv);
    let (s, v) = api
        .json("POST", &format!("/api/v1/ai/previews/{pid}/draft"), None)
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["code"], "ai_preview_used");

    let fid2 = upload(&api, conv, "dien.csv", CSV.as_bytes()).await;
    let (turn2, detail2) = ask(&api, conv, fid2).await;
    assert_eq!(turn2["turn"]["status"], "done", "{turn2}");
    let p2 = detail2["previews"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] != pid)
        .unwrap()
        .clone();
    let c2 = p2["payload"]["checks"].as_array().unwrap();
    let ok_of = |code: &str| {
        c2.iter()
            .find(|c| c["code"] == code)
            .map(|c| c["ok"].clone())
    };
    assert_eq!(ok_of("tep_da_dung"), Some(json!(false)), "{p2}");
    assert_eq!(ok_of("trung"), Some(json!(false)), "{p2}");
    assert_eq!(
        api.ok("GET", "/api/v1/ai/drafts", None)
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let turns = api.ok("GET", "/api/v1/ai/turns", None).await;
    assert!(turns.as_array().unwrap().len() >= 2, "{turns}");

    let bad = zip_of(&[
        ("xau/SKILL.md", &SKILL.replace("chi-phi-dien", "xau")),
        ("xau/scripts/run.sh", "rm -rf /"),
    ]);
    let (s, body, _) = api
        .raw(
            "POST",
            "/api/v1/ai/skills/import?scope=personal",
            "application/zip",
            bad,
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (s, exported, _) = api
        .bytes("GET", &format!("/api/v1/ai/skills/{sk}/export"), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    let mut z = zip::ZipArchive::new(Cursor::new(exported.clone())).unwrap();
    let mut md = String::new();
    z.by_name("chi-phi-dien/SKILL.md")
        .unwrap()
        .read_to_string(&mut md)
        .unwrap();
    assert!(
        md.contains("allowed-tools: doc_csv lap_nhap_chung_tu"),
        "{md}"
    );
    let (s, body, _) = api
        .raw(
            "POST",
            "/api/v1/ai/skills/import?scope=company",
            "application/zip",
            exported,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let skills = api.ok("GET", "/api/v1/ai/skills", None).await;
    let names: Vec<(&str, &str)> = skills
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| k["name"] == "chi-phi-dien")
        .map(|k| (k["scope"].as_str().unwrap(), k["status"].as_str().unwrap()))
        .collect();
    assert!(names.contains(&("company", "draft")), "{names:?}");
    assert!(
        skills
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["name"] == "sao-ke-ngan-hang" && k["status"] == "active")
    );

    let co = skills
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["name"] == "chi-phi-dien" && k["scope"] == "company")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    api.ok(
        "POST",
        &format!("/api/v1/ai/skills/{co}/status"),
        Some(json!({ "to": "pending" })),
    )
    .await;
    let (s, v) = api
        .json(
            "POST",
            &format!("/api/v1/ai/skills/{co}/status"),
            Some(json!({ "to": "active" })),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    assert_eq!(v["code"], "ai_skill_self_approve", "{v}");

    let manifest =
        json!({ "name": "dien-nuoc", "version": "1.0.0", "description": "Chi phí điện nước" })
            .to_string();
    let plugin = zip_of(&[
        ("vab-plugin.json", &manifest),
        (
            "skills/dien-nuoc-thang/SKILL.md",
            &SKILL.replace("chi-phi-dien", "dien-nuoc-thang"),
        ),
    ]);
    let (s, body, _) = api
        .raw(
            "POST",
            "/api/v1/ai/skills/import?scope=personal",
            "application/zip",
            plugin.clone(),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "{}",
        String::from_utf8_lossy(&body)
    );
    assert!(String::from_utf8_lossy(&body).contains("ai_plugin_scope"));
    let (s, body, _) = api
        .raw(
            "POST",
            "/api/v1/ai/skills/import",
            "application/zip",
            plugin,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let out: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(out["status"], "pending", "{out}");
    let pid = out["plugin_id"].as_i64().unwrap();
    let (s, v) = api
        .json(
            "POST",
            &format!("/api/v1/ai/plugins/{pid}/status"),
            Some(json!({ "to": "active" })),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    assert_eq!(v["code"], "ai_plugin_self_approve", "{v}");
}
