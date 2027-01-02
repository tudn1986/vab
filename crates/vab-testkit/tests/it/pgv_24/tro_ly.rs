use super::*;
use axum::{Json, Router, extract::State, routing::post};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<Value>>>;

async fn model(State(log): State<Log>, Json(req): Json<Value>) -> Json<Value> {
    log.lock().unwrap().push(req.clone());
    let asked = req["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["role"] == "tool");
    let call = |id: &str, name: &str, args: Value| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } });
    let year = |mut v: Value| {
        v["tu_ngay"] = json!("2026-01-01");
        v["den_ngay"] = json!("2026-12-31");
        v
    };
    let message = if asked {
        json!({ "role": "assistant", "content": "xong" })
    } else {
        json!({ "role": "assistant", "content": null, "tool_calls": [
            call("a", "tim_chung_tu", json!({ "tu_khoa": "" })),
            call("b", "xem_so_du", year(json!({ "tai_khoan": "6427" }))),
            call("c", "xem_so_cai", year(json!({ "tai_khoan": "6427" }))),
            call("d", "chay_kiem_tra", json!({ "ky": "2026-03" })) ] })
    };
    Json(
        json!({ "model": "fake", "choices": [{ "message": message, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 1, "completion_tokens": 1 } }),
    )
}

#[tokio::test]
async fn sec_008_the_assistant_sees_only_the_branches_of_who_asks() {
    let log: Log = Arc::default();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", l.local_addr().unwrap());
    let app = Router::new()
        .route("/v1/chat/completions", post(model))
        .with_state(log.clone());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let (s, lan) = site("p24_ai").await;
    s.admin("PUT", "/api/v1/ai/settings", json!({ "enabled": true, "provider": "local", "base_url": base,
        "model": "fake", "api_key": "k", "monthly_token_quota": 0, "max_drafts_per_turn": 5, "mask_pii": false,
        "ai_role_grants": { "accounts": 1, "reports": 1, "cash_payment": 1, "general_journal": 1, "period_closing": 1 } }))
        .await;
    let mut said = Vec::new();
    for who in [&s.api.token, &lan] {
        log.lock().unwrap().clear();
        let (st, conv) = s
            .call(who, "POST", "/api/v1/ai/conversations", json!({}))
            .await;
        assert_eq!(st, 200, "{conv}");
        let path = format!("/api/v1/ai/conversations/{}/turns", conv["id"]);
        let (st, t) = s
            .call(who, "POST", &path, json!({ "text": "Tìm chứng từ" }))
            .await;
        assert_eq!(st, 200, "{t}");
        let path = format!("/api/v1/ai/turns/{}", t["turn_id"]);
        for _ in 0..200 {
            if s.get(who, &path).await["turn"]["status"] != "running" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let sent: Vec<Value> = log
            .lock()
            .unwrap()
            .iter()
            .flat_map(|r| r["messages"].as_array().unwrap().clone())
            .filter(|m| m["role"] == "tool")
            .collect();
        said.push(serde_json::to_string(&sent).unwrap());
    }
    let (admin, lan) = (&said[0], &said[1]);
    assert!(
        admin.contains(SECRET) && admin.contains("CUAMOT"),
        "{admin}"
    );
    assert!(admin.contains(&(1_113_000 * 8).to_string()), "{admin}");
    assert!(lan.contains("CUAMOT") && lan.contains("1113000"), "{lan}");
    for hidden in [
        SECRET.to_owned(),
        s.two["chi"].clone(),
        (1_113_000 * 8).to_string(),
    ] {
        assert!(!lan.contains(&hidden), "lộ {hidden}: {lan}");
    }
}
