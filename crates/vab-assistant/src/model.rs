use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use vab_app::AppError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Msg {
    pub role: Role,
    pub blocks: Vec<Block>,
}

impl Msg {
    pub fn text(role: Role, t: impl Into<String>) -> Msg {
        Msg {
            role,
            blocks: vec![Block::Text { text: t.into() }],
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

#[derive(Clone, Debug)]
pub struct ModelRequest {
    pub system: String,
    pub messages: Vec<Msg>,
    pub tools: Vec<ToolSpec>,
    pub max_tokens: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ModelReply {
    pub blocks: Vec<Block>,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub model: String,
}

pub trait Model: Send + Sync {
    fn complete(
        &self,
        req: &ModelRequest,
    ) -> impl Future<Output = Result<ModelReply, AppError>> + Send;
}
