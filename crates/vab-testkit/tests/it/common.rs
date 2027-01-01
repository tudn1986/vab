use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_testkit::temp_dir;

pub const ADMIN: &str = "admin";
pub const PASSWORD: &str = "matkhau-123";

pub struct Api {
    pub app: Router,
    pub token: String,
}

impl Api {
    pub fn bare(tag: &str) -> Api {
        Api {
            app: router(AppState::new(&temp_dir(tag))),
            token: String::new(),
        }
    }

    pub async fn setup(tag: &str) -> Api {
        Api::setup_on(Api::bare(tag)).await
    }

    pub async fn setup_dirs(tag: &str) -> (Api, std::path::PathBuf, std::path::PathBuf) {
        let dir = temp_dir(tag);
        let secrets = dir.join("secrets");
        let api = Api {
            app: router(AppState::new_with_secrets(&dir, &secrets)),
            token: String::new(),
        };
        (Api::setup_on(api).await, dir, secrets)
    }

    async fn setup_on(mut api: Api) -> Api {
        let (s, v) = api
            .json(
                "POST",
                "/api/v1/setup/data-files",
                Some(json!({
                    "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
                    "books_start_date": "2026-01-01", "admin_username": ADMIN, "admin_password": PASSWORD
                })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        api.login(ADMIN, PASSWORD).await;
        api
    }

    pub async fn login(&mut self, user: &str, pass: &str) {
        let (s, v) = self
            .json(
                "POST",
                "/api/v1/auth/login",
                Some(json!({ "data": "acme", "username": user, "password": pass })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        self.token = v["token"].as_str().unwrap().to_owned();
        if v["must_change_password"] == json!(true) {
            let tmp = format!("{pass}-tam");
            for (old, new) in [(pass, tmp.as_str()), (tmp.as_str(), pass)] {
                let v = self
                    .ok(
                        "POST",
                        "/api/v1/auth/change-password",
                        Some(json!({ "old_password": old, "new_password": new })),
                    )
                    .await;
                self.token = v["token"].as_str().unwrap().to_owned();
            }
        }
    }

    pub async fn bytes(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Vec<u8>, HeaderMap) {
        self.bytes_with(method, path, body, &[]).await
    }

    async fn bytes_with(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        extra: &[(&str, &str)],
    ) -> (StatusCode, Vec<u8>, HeaderMap) {
        let mut b = Request::builder().method(method).uri(path);
        for (k, v) in extra {
            b = b.header(*k, *v);
        }
        if !self.token.is_empty() {
            b = b.header("authorization", format!("Bearer {}", self.token));
        }
        let req = match body {
            Some(v) => b
                .header("content-type", "application/json")
                .body(Body::from(v.to_string()))
                .unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), headers)
    }

    pub async fn json(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (s, bytes, _) = self.bytes(method, path, body).await;
        (s, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    pub async fn preview(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let (s, bytes, _) = self
            .bytes_with(method, path, Some(body), &[("x-vab-preview", "1")])
            .await;
        (s, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    pub async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.json(method, path, body).await
    }

    pub async fn confirmed(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", "application/json")
            .header("x-vab-confirm-pending", "1")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    pub async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (s, v) = self.json(method, path, body).await;
        assert_eq!(s, StatusCode::OK, "{method} {path}: {v}");
        v
    }
}

impl Api {
    pub async fn raw(
        &self,
        method: &str,
        path: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> (StatusCode, Vec<u8>, HeaderMap) {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", content_type);
        if !self.token.is_empty() {
            b = b.header("authorization", format!("Bearer {}", self.token));
        }
        let resp = self
            .app
            .clone()
            .oneshot(b.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), headers)
    }
}
