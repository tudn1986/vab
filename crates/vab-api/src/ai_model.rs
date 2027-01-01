use serde_json::{Value, json};
use std::time::Duration;
use vab_app::{AppError, ErrorKind};
use vab_assistant::model::{Block, Model, ModelReply, ModelRequest, Role};
use vab_store_sqlite::AiSetting;

pub struct Gateway {
    provider: String,
    base: String,
    model: String,
    key: String,
    client: reqwest::Client,
    used_in: std::sync::atomic::AtomicI64,
    used_out: std::sync::atomic::AtomicI64,
}

fn fail(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Conflict, "ai_model_error", msg)
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

impl Gateway {
    pub fn used(&self) -> (i64, i64) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.used_in.load(Relaxed), self.used_out.load(Relaxed))
    }

    pub fn new(s: &AiSetting, key: String) -> Result<Gateway, AppError> {
        if s.model.trim().is_empty() {
            return Err(fail("Chưa đặt tên mô hình trong Cấu hình Trợ lý AI."));
        }
        if key.is_empty() && s.provider != "local" {
            return Err(fail(
                "Chưa nhập khóa API của công ty trong Cấu hình Trợ lý AI.",
            ));
        }
        let default = match s.provider.as_str() {
            "anthropic" => "https://api.anthropic.com",
            "openai" => "https://api.openai.com/v1",
            _ => "",
        };
        let base = if s.base_url.trim().is_empty() {
            default
        } else {
            s.base_url.trim()
        };
        if base.is_empty() {
            return Err(fail("Máy chủ mô hình nội bộ cần địa chỉ (base URL)."));
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(AppError::internal)?;
        Ok(Gateway {
            used_in: Default::default(),
            used_out: Default::default(),
            provider: s.provider.clone(),
            base: base.trim_end_matches('/').to_owned(),
            model: s.model.trim().to_owned(),
            key,
            client,
        })
    }

    async fn post(&self, url: String, body: Value) -> Result<Value, AppError> {
        let mut rq = self.client.post(url).json(&body);
        rq = match self.provider.as_str() {
            "anthropic" => rq
                .header("x-api-key", &self.key)
                .header("anthropic-version", "2023-06-01"),
            _ if !self.key.is_empty() => rq.bearer_auth(&self.key),
            _ => rq,
        };
        let r = rq.send().await.map_err(|e| {
            fail(format!(
                "Không gọi được máy chủ mô hình: {}",
                clip(&e.without_url().to_string(), 200)
            ))
        })?;
        let status = r.status();
        let text = r
            .text()
            .await
            .map_err(|e| fail(format!("Máy chủ mô hình trả lời lỗi: {e}")))?;
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            let m = v["error"]["message"]
                .as_str()
                .or_else(|| v["message"].as_str())
                .map(|s| clip(s, 300))
                .unwrap_or_else(|| clip(&text, 200));
            return Err(fail(format!(
                "Máy chủ mô hình trả lỗi {}: {m}",
                status.as_u16()
            )));
        }
        if v.is_null() {
            return Err(fail("Máy chủ mô hình trả lời không phải JSON."));
        }
        Ok(v)
    }

    fn anthropic_body(&self, req: &ModelRequest) -> Value {
        let messages: Vec<Value> = req
            .messages
            .iter()
            .map(|m| {
                let content: Vec<Value> = m
                    .blocks
                    .iter()
                    .map(|b| match b {
                        Block::Text { text } => json!({ "type": "text", "text": text }),
                        Block::ToolUse { id, name, input } => {
                            json!({ "type": "tool_use", "id": id, "name": name, "input": input })
                        }
                        Block::ToolResult { id, content, is_error } => json!({
                            "type": "tool_result", "tool_use_id": id, "content": content, "is_error": is_error
                        }),
                    })
                    .collect();
                json!({ "role": if m.role == Role::User { "user" } else { "assistant" }, "content": content })
            })
            .collect();
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.schema }))
            .collect();
        json!({ "model": self.model, "max_tokens": req.max_tokens, "system": req.system,
            "messages": messages, "tools": tools })
    }

    fn openai_body(&self, req: &ModelRequest) -> Value {
        let mut messages = vec![json!({ "role": "system", "content": req.system })];
        for m in &req.messages {
            match m.role {
                Role::User => {
                    let mut text = Vec::new();
                    for b in &m.blocks {
                        match b {
                            Block::Text { text: t } => text.push(t.clone()),
                            Block::ToolResult { id, content, is_error } => messages.push(json!({
                                "role": "tool", "tool_call_id": id,
                                "content": if *is_error { format!("LỖI: {content}") } else { content.clone() }
                            })),
                            Block::ToolUse { .. } => {}
                        }
                    }
                    if !text.is_empty() {
                        messages.push(json!({ "role": "user", "content": text.join("\n") }));
                    }
                }
                Role::Assistant => {
                    let mut text = Vec::new();
                    let mut calls = Vec::new();
                    for b in &m.blocks {
                        match b {
                            Block::Text { text: t } => text.push(t.clone()),
                            Block::ToolUse { id, name, input } => calls.push(json!({
                                "id": id, "type": "function",
                                "function": { "name": name, "arguments": input.to_string() }
                            })),
                            Block::ToolResult { .. } => {}
                        }
                    }
                    let mut msg = json!({ "role": "assistant",
                        "content": if text.is_empty() { Value::Null } else { json!(text.join("\n")) } });
                    if !calls.is_empty() {
                        msg["tool_calls"] = json!(calls);
                    }
                    messages.push(msg);
                }
            }
        }
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| json!({ "type": "function",
                "function": { "name": t.name, "description": t.description, "parameters": t.schema } }))
            .collect();
        let mut body = json!({ "model": self.model, "messages": messages, "tools": tools });
        if self.provider == "openai" {
            body["max_completion_tokens"] = json!(req.max_tokens);
        } else {
            body["max_tokens"] = json!(req.max_tokens);
        }
        body
    }
}

fn parse_anthropic(v: &Value) -> ModelReply {
    let blocks = v["content"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|b| match b["type"].as_str() {
                    Some("text") => Some(Block::Text {
                        text: b["text"].as_str().unwrap_or("").into(),
                    }),
                    Some("tool_use") => Some(Block::ToolUse {
                        id: b["id"].as_str().unwrap_or("").into(),
                        name: b["name"].as_str().unwrap_or("").into(),
                        input: b["input"].clone(),
                    }),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    ModelReply {
        blocks,
        tokens_in: v["usage"]["input_tokens"].as_u64().unwrap_or(0),
        tokens_out: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        model: v["model"].as_str().unwrap_or("").into(),
    }
}

fn parse_openai(v: &Value) -> ModelReply {
    let m = &v["choices"][0]["message"];
    let mut blocks = Vec::new();
    if let Some(t) = m["content"].as_str().filter(|t| !t.trim().is_empty()) {
        blocks.push(Block::Text { text: t.into() });
    }
    for (i, c) in m["tool_calls"].as_array().into_iter().flatten().enumerate() {
        let raw = c["function"]["arguments"].as_str().unwrap_or("{}");
        let input = serde_json::from_str::<Value>(raw)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({ "_loi": "Tham số không phải JSON hợp lệ." }));
        blocks.push(Block::ToolUse {
            id: c["id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("call_{i}")),
            name: c["function"]["name"].as_str().unwrap_or("").into(),
            input,
        });
    }
    ModelReply {
        blocks,
        tokens_in: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        tokens_out: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        model: v["model"].as_str().unwrap_or("").into(),
    }
}

impl Model for Gateway {
    async fn complete(&self, req: &ModelRequest) -> Result<ModelReply, AppError> {
        let mut reply = if self.provider == "anthropic" {
            parse_anthropic(
                &self
                    .post(
                        format!("{}/v1/messages", self.base),
                        self.anthropic_body(req),
                    )
                    .await?,
            )
        } else {
            parse_openai(
                &self
                    .post(
                        format!("{}/chat/completions", self.base),
                        self.openai_body(req),
                    )
                    .await?,
            )
        };
        if reply.model.is_empty() {
            reply.model = self.model.clone();
        }
        self.used_in
            .fetch_add(reply.tokens_in as i64, std::sync::atomic::Ordering::Relaxed);
        self.used_out.fetch_add(
            reply.tokens_out as i64,
            std::sync::atomic::Ordering::Relaxed,
        );
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_of_both_providers_become_neutral_blocks() {
        let a = parse_anthropic(&json!({ "model": "m", "content": [
            { "type": "text", "text": "Xin chào" },
            { "type": "tool_use", "id": "t1", "name": "doc_csv", "input": { "tep": "T1" } }
        ], "usage": { "input_tokens": 10, "output_tokens": 3 } }));
        assert_eq!(a.blocks.len(), 2);
        assert_eq!(a.tokens_in, 10);
        let o = parse_openai(
            &json!({ "model": "m", "choices": [{ "message": { "content": null, "tool_calls": [
            { "id": "c1", "type": "function", "function": { "name": "doc_csv", "arguments": "{\"tep\":\"T1\"}" } },
            { "id": "c2", "type": "function", "function": { "name": "x", "arguments": "không phải json" } }
        ] } }], "usage": { "prompt_tokens": 7, "completion_tokens": 2 } }),
        );
        assert_eq!(o.blocks.len(), 2);
        assert!(matches!(&o.blocks[0], Block::ToolUse { input, .. } if input["tep"] == "T1"));
        assert!(matches!(&o.blocks[1], Block::ToolUse { input, .. } if input["_loi"].is_string()));
        assert_eq!(o.tokens_out, 2);
    }
}
