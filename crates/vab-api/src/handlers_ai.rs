use crate::ai_host::{self, DbHost};
use crate::ai_model::Gateway;
use crate::ai_secret;
use crate::handlers_ai_skills::turn_skills;
use crate::{ApiJson, ApiResult, Ctx, OkOut};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::trade::EinvUpsert;
use vab_app::{AppError, ErrorKind};
use vab_assistant::files::Attachment;
use vab_assistant::mask::Masker;
use vab_assistant::model::{Msg, Role};
use vab_assistant::preview::Preview;
use vab_assistant::turn::{Host, TurnInput, run_turn};
use vab_domain::dates::parse_date;
use vab_domain::permission::{Action, Actor, Function};
use vab_reports::einvoice;
use vab_store_sqlite::{
    AiConversationRow, AiDraftNew, AiDraftRow, AiFileMeta, AiMessageRow, AiPreviewRow, AiSetting,
    AiSettingInput, AiToolCallRow, AiTurnFinish, AiTurnRow, Db, ai_memory_key_user,
};

mod drafts;
pub(crate) use drafts::*;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn conflict(code: &'static str, msg: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Conflict, code, msg)
}

fn now_vn() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc()
        .to_offset(time::UtcOffset::from_hms(7, 0, 0).expect("valid offset"))
}

pub(crate) fn effective(user: &Actor, s: &AiSetting) -> Actor {
    user.restricted_to(&ai_host::role_limit(&s.ai_role_grants))
}

async fn own_conv(cx: &Ctx, id: i64) -> Result<(), AppError> {
    if cx.db.ai_conv_owner(id).await? != cx.session.actor.user_id {
        return Err(AppError::not_found("cuộc trò chuyện"));
    }
    Ok(())
}

#[derive(Serialize)]
pub struct StatusOut {
    pub enabled: bool,
    pub configured: bool,
    pub provider: String,
    pub model: String,
    pub can_use: bool,
    pub can_skills: bool,
    pub can_create_skill: bool,
    pub can_approve: bool,
    pub is_admin: bool,
    pub monthly_token_quota: i64,
    pub tokens_this_month: i64,
    pub max_drafts_per_turn: i64,
}

pub(crate) async fn status(axum::Extension(cx): Cx) -> ApiResult<Json<StatusOut>> {
    let s = ai_secret::setting(&cx).await?;
    let a = &cx.session.actor;
    let month = now_vn().date().to_string()[..7].to_owned();
    Ok(Json(StatusOut {
        enabled: s.enabled,
        configured: !s.model.is_empty() && (s.has_key || s.provider == "local"),
        provider: s.provider.clone(),
        model: s.model.clone(),
        can_use: a.has(Function::AiAssistant, Action::USE),
        can_skills: a.has(Function::AiSkills, Action::USE),
        can_create_skill: a.has(Function::AiSkills, Action::CREATE),
        can_approve: a.has(Function::AiSkills, Action::APPROVE),
        is_admin: a.is_data_admin,
        monthly_token_quota: s.monthly_token_quota,
        tokens_this_month: cx.db.ai_tokens_in_month(&month).await?,
        max_drafts_per_turn: s.max_drafts_per_turn,
    }))
}

pub(crate) async fn get_settings(axum::Extension(cx): Cx) -> ApiResult<Json<AiSetting>> {
    Ok(Json(ai_secret::setting(&cx).await?))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SettingIn {
    pub enabled: bool,
    pub provider: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub api_key: String,
    pub monthly_token_quota: i64,
    pub max_drafts_per_turn: i64,
    pub mask_pii: bool,
    pub ai_role_grants: BTreeMap<String, u16>,
}

pub(crate) async fn put_settings(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<SettingIn>,
) -> ApiResult<Json<AiSetting>> {
    let key = match b.api_key.trim() {
        "" => None,
        "-" => Some(String::new()),
        k => Some(k.to_owned()),
    };
    let input = AiSettingInput {
        enabled: b.enabled,
        provider: b.provider,
        base_url: b.base_url,
        model: b.model,
        api_key: key,
        monthly_token_quota: b.monthly_token_quota,
        max_drafts_per_turn: b.max_drafts_per_turn,
        mask_pii: b.mask_pii,
        ai_role_grants: b.ai_role_grants,
    };
    let _ = ai_secret::setting_with_key(&cx).await?;
    cx.db.ai_set_setting(&cx.session.actor, &input).await?;
    if let Some(k) = &input.api_key {
        ai_secret::write_key(&cx.state, &cx.code, k)?;
    }
    Ok(Json(ai_secret::setting(&cx).await?))
}

#[derive(Serialize)]
pub struct TestOut {
    pub ok: bool,
    pub model: String,
    pub message: String,
}

pub(crate) async fn test_settings(axum::Extension(cx): Cx) -> ApiResult<Json<TestOut>> {
    use vab_assistant::model::{Model, ModelRequest};
    let (s, key) = ai_secret::setting_with_key(&cx).await?;
    let gw = Gateway::new(&s, key)?;
    let r = gw
        .complete(&ModelRequest {
            system: "Trả lời đúng một từ: OK".into(),
            messages: vec![Msg::text(Role::User, "Kiểm tra kết nối")],
            tools: vec![],
            max_tokens: 16,
        })
        .await;
    Ok(Json(match r {
        Ok(rep) => TestOut {
            ok: true,
            model: rep.model,
            message: "Kết nối được với mô hình.".into(),
        },
        Err(e) => TestOut {
            ok: false,
            model: s.model,
            message: e.message_vi,
        },
    }))
}

#[derive(Serialize)]
pub struct MemoryOut {
    pub company: String,
    pub company_updated_at: String,
    pub user: String,
    pub user_updated_at: String,
    pub can_edit_company: bool,
}

pub(crate) async fn get_memory(axum::Extension(cx): Cx) -> ApiResult<Json<MemoryOut>> {
    let (company, cu) = cx.db.ai_memory("company").await?;
    let (user, uu) = cx
        .db
        .ai_memory(&ai_memory_key_user(&cx.session.actor.user_id))
        .await?;
    Ok(Json(MemoryOut {
        company,
        company_updated_at: cu,
        user,
        user_updated_at: uu,
        can_edit_company: cx.session.actor.has(Function::AiSkills, Action::APPROVE),
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MemoryIn {
    pub text: String,
}

pub(crate) async fn put_memory_user(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<MemoryIn>,
) -> ApiResult<Json<OkOut>> {
    let key = ai_memory_key_user(&cx.session.actor.user_id);
    cx.db
        .ai_set_memory(&cx.session.actor, &key, &b.text)
        .await?;
    Ok(Json(OkOut { ok: true }))
}

pub(crate) async fn put_memory_company(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<MemoryIn>,
) -> ApiResult<Json<OkOut>> {
    cx.db
        .ai_set_memory(&cx.session.actor, "company", &b.text)
        .await?;
    Ok(Json(OkOut { ok: true }))
}

pub(crate) async fn list_conversations(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<AiConversationRow>>> {
    Ok(Json(cx.db.ai_conv_list(&cx.session.actor.user_id).await?))
}

#[derive(Deserialize, Default, utoipa::ToSchema)]
pub struct ConvIn {
    #[serde(default)]
    pub title: String,
}

#[derive(Serialize)]
pub struct IdOut {
    pub id: i64,
}

pub(crate) async fn create_conversation(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<IdOut>> {
    let b: ConvIn = crate::body_or_default(&body)?;
    Ok(Json(IdOut {
        id: cx
            .db
            .ai_conv_create(&cx.session.actor.user_id, b.title.trim())
            .await?,
    }))
}

#[derive(Serialize)]
pub struct ConvOut {
    pub id: i64,
    pub messages: Vec<AiMessageRow>,
    pub files: Vec<AiFileMeta>,
    pub previews: Vec<AiPreviewRow>,
    pub running_turn: Option<i64>,
}

pub(crate) async fn get_conversation(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<ConvOut>> {
    own_conv(&cx, id).await?;
    let messages = cx.db.ai_messages(id).await?;
    let mut previews = Vec::new();
    for m in &messages {
        for p in m.payload["previews"].as_array().into_iter().flatten() {
            if let Some(pid) = p.as_i64()
                && let Ok(row) = cx.db.ai_preview(pid).await
            {
                previews.push(row);
            }
        }
    }
    let running_turn = cx
        .db
        .ai_turns(50)
        .await?
        .into_iter()
        .find(|t| t.conversation_id == id && t.status == "running")
        .map(|t| t.id);
    Ok(Json(ConvOut {
        id,
        files: cx.db.ai_files_of(id).await?,
        messages,
        previews,
        running_turn,
    }))
}

pub(crate) async fn rename_conversation(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<ConvIn>,
) -> ApiResult<Json<OkOut>> {
    own_conv(&cx, id).await?;
    cx.db.ai_conv_set_title(id, &b.title).await?;
    Ok(Json(OkOut { ok: true }))
}

pub(crate) async fn delete_conversation(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OkOut>> {
    own_conv(&cx, id).await?;
    if cx.db.ai_turn_running(id).await? {
        return Err(conflict(
            "ai_turn_running",
            "Đang có lượt chạy trong cuộc trò chuyện này.",
        )
        .into());
    }
    cx.db.ai_conv_delete(id).await?;
    Ok(Json(OkOut { ok: true }))
}

const FILE_TYPES: &[&str] = &[".xlsx", ".xls", ".csv", ".xml", ".zip", ".pdf"];

#[derive(Deserialize, utoipa::ToSchema)]
pub struct FileIn {
    pub name: String,
    pub total: i64,
    #[serde(default)]
    pub conversation_id: Option<i64>,
}

pub(crate) async fn create_file(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<FileIn>,
) -> ApiResult<Json<IdOut>> {
    let lower = b.name.to_lowercase();
    if !FILE_TYPES.iter().any(|e| lower.ends_with(e)) {
        return Err(AppError::bad_request(
            "ai_file_type",
            "Trợ lý nhận tệp xlsx, xls, csv, xml, zip, pdf.",
        )
        .into());
    }
    if let Some(c) = b.conversation_id {
        own_conv(&cx, c).await?;
    }
    let id = cx
        .db
        .ai_file_create(
            &cx.session.actor.user_id,
            b.conversation_id,
            b.name.trim(),
            b.total,
        )
        .await?;
    Ok(Json(IdOut { id }))
}

pub(crate) async fn append_file(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    body: Bytes,
) -> ApiResult<Json<AiFileMeta>> {
    if body.is_empty() || body.len() > 512 * 1024 {
        return Err(
            AppError::bad_request("ai_file_chunk", "Mỗi đoạn tệp từ 1 byte đến 512 KB.").into(),
        );
    }
    Ok(Json(
        cx.db
            .ai_file_append(id, &cx.session.actor.user_id, &body)
            .await?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TurnIn {
    pub text: String,
    #[serde(default)]
    pub files: Vec<i64>,
    #[serde(default)]
    pub skill: Option<String>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub context: Value,
}

#[derive(Serialize)]
pub struct TurnStartOut {
    pub turn_id: i64,
}

pub(crate) async fn start_turn(
    axum::Extension(cx): Cx,
    Path(conv): Path<i64>,
    ApiJson(b): ApiJson<TurnIn>,
) -> ApiResult<Json<TurnStartOut>> {
    own_conv(&cx, conv).await?;
    let text = b.text.trim().to_owned();
    if text.is_empty() || text.chars().count() > 8000 {
        return Err(AppError::bad_request("ai_text", "Câu hỏi từ 1 đến 8000 ký tự.").into());
    }
    let (setting, key) = ai_secret::setting_with_key(&cx).await?;
    if !setting.enabled {
        return Err(conflict(
            "ai_disabled",
            "Trợ lý AI đang tắt trong dữ liệu này (Quản trị bật ở Cấu hình Trợ lý AI).",
        )
        .into());
    }
    let month = now_vn().date().to_string()[..7].to_owned();
    if setting.monthly_token_quota > 0
        && cx.db.ai_tokens_in_month(&month).await? >= setting.monthly_token_quota
    {
        return Err(conflict(
            "ai_quota",
            "Đã dùng hết hạn mức token của tháng; Quản trị có thể nâng hạn mức.",
        )
        .into());
    }
    let gw = Gateway::new(&setting, key)?;
    if cx.db.ai_turn_running(conv).await? {
        return Err(conflict(
            "ai_turn_running",
            "Trợ lý đang trả lời câu trước trong cuộc trò chuyện này.",
        )
        .into());
    }
    if b.files.len() > 10 {
        return Err(AppError::bad_request("ai_files", "Mỗi lượt đính kèm tối đa 10 tệp.").into());
    }
    let mut attached = Vec::new();
    for fid in &b.files {
        let f = cx.db.ai_file(*fid).await?;
        if f.user_id != cx.session.actor.user_id
            || f.meta.conversation_id.is_some_and(|c| c != conv)
        {
            return Err(AppError::not_found("tệp").into());
        }
        if !f.meta.complete {
            return Err(AppError::bad_request(
                "ai_file_incomplete",
                format!("Tệp {} chưa gửi xong.", f.meta.name),
            )
            .into());
        }
        cx.db.ai_file_attach(*fid, conv).await?;
        attached.push(json!({ "id": f.meta.id, "name": f.meta.name, "sha256": f.meta.sha256 }));
    }
    let _ = cx
        .db
        .ai_purge_before(&(now_vn() - time::Duration::days(365)).date().to_string())
        .await;
    let before = cx.db.ai_messages(conv).await?;
    if before.is_empty() {
        cx.db
            .ai_conv_set_title(conv, &text.chars().take(60).collect::<String>())
            .await?;
    }
    let payload = json!({ "files": attached, "skill": b.skill, "context": b.context });
    cx.db
        .ai_message_add(conv, "user", &text, None, &payload)
        .await?;
    let turn = cx
        .db
        .ai_turn_start(conv, &cx.session.actor.user_id, &text)
        .await?;
    let job = Job {
        db: cx.db.clone(),
        user: cx.session.actor.clone(),
        company: cx.code.clone(),
        conv,
        turn,
        text,
        skill: b.skill.filter(|s| !s.trim().is_empty()),
        context: b.context,
        history: before,
        setting,
    };
    let stop = std::sync::Arc::new(tokio::sync::Notify::new());
    running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert((cx.code.clone(), turn), stop.clone());
    tokio::spawn(async move {
        let key = (job.company.clone(), job.turn);
        job.run(gw, stop).await;
        running()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&key);
    });
    Ok(Json(TurnStartOut { turn_id: turn }))
}

type Running =
    std::sync::Mutex<std::collections::HashMap<(String, i64), std::sync::Arc<tokio::sync::Notify>>>;

fn running() -> &'static Running {
    static R: std::sync::OnceLock<Running> = std::sync::OnceLock::new();
    R.get_or_init(Running::default)
}

pub const STOPPED: &str = "Đã dừng theo yêu cầu của người dùng.";

pub(crate) async fn cancel_turn(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OkOut>> {
    let t = cx.db.ai_turn(id).await?;
    own_conv(&cx, t.conversation_id).await?;
    let stop = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&(cx.code.clone(), id))
        .cloned();
    match stop {
        Some(n) => n.notify_one(),
        None => {
            return Err(conflict(
                "ai_turn_done",
                "Lượt này đã trả lời xong, không còn gì để dừng.",
            )
            .into());
        }
    }
    Ok(Json(OkOut { ok: true }))
}

struct Job {
    db: Db,
    user: Actor,
    company: String,
    conv: i64,
    turn: i64,
    text: String,
    skill: Option<String>,
    context: Value,
    history: Vec<AiMessageRow>,
    setting: AiSetting,
}

impl Job {
    async fn input(&self) -> Result<(TurnInput, DbHost), AppError> {
        let db = &self.db;
        let mut attachments = Vec::new();
        for (i, m) in db
            .ai_files_of(self.conv)
            .await?
            .into_iter()
            .filter(|m| m.complete)
            .enumerate()
        {
            let f = db.ai_file(m.id).await?;
            attachments.push(Attachment {
                label: format!("T{}", i + 1),
                name: m.name,
                sha256: m.sha256,
                bytes: f.data,
            });
        }
        let masker = Masker::new(self.setting.mask_pii, ai_host::people(db, &self.user).await);
        let (company_mem, _) = db.ai_memory("company").await?;
        let (user_mem, _) = db
            .ai_memory(&ai_memory_key_user(&self.user.user_id))
            .await?;
        let memory = [
            ("Ghi nhớ công ty", company_mem),
            ("Ghi nhớ của người dùng", user_mem),
        ]
        .into_iter()
        .filter(|(_, t)| !t.trim().is_empty())
        .map(|(h, t)| format!("{h}:\n{t}"))
        .collect::<Vec<_>>()
        .join("\n\n");
        let history: Vec<Msg> = self
            .history
            .iter()
            .rev()
            .take(20)
            .rev()
            .filter(|m| {
                !m.text.trim().is_empty()
                    && (m.role == "user" || m.role == "assistant")
                    && m.payload["error"] != true
            })
            .map(|m| {
                Msg::text(
                    if m.role == "user" {
                        Role::User
                    } else {
                        Role::Assistant
                    },
                    masker.mask_text(&m.text),
                )
            })
            .collect();
        let input = TurnInput {
            username: self.user.username.clone(),
            today: now_vn().date().to_string(),
            company: self.company.clone(),
            memory,
            context: self.context.clone(),
            history,
            user_text: self.text.clone(),
            attachments,
            skills: turn_skills(db, &self.user).await?,
            forced_skill: self.skill.clone(),
            masker: masker.clone(),
            max_steps: 24,
            max_drafts: self.setting.max_drafts_per_turn.max(1) as usize,
            token_budget: if self.setting.monthly_token_quota > 0 {
                let month = now_vn().date().to_string()[..7].to_owned();
                let used = db.ai_tokens_in_month(&month).await?;
                (self.setting.monthly_token_quota - used).max(1) as u64
            } else {
                0
            },
        };
        let host = DbHost::new(db.clone(), effective(&self.user, &self.setting), masker);
        Ok((input, host))
    }

    async fn run(self, gw: Gateway, stop: std::sync::Arc<tokio::sync::Notify>) {
        let work = async {
            let (input, mut host) = self.input().await?;
            run_turn(&gw, &mut host, &input).await
        };
        let r = tokio::select! {
            r = work => r,
            () = stop.notified() => Err(conflict("ai_stopped", STOPPED)),
        };
        let db = &self.db;
        let mut fin = AiTurnFinish {
            provider: self.setting.provider.clone(),
            ..Default::default()
        };
        match r {
            Ok(out) => {
                let mut ids = Vec::new();
                for p in &out.previews {
                    let v = serde_json::to_value(p).unwrap_or(Value::Null);
                    if let Ok(id) = db
                        .ai_preview_add(self.turn, self.conv, &self.user.user_id, &p.kind, &v)
                        .await
                    {
                        ids.push(id);
                    }
                }
                let skill = out
                    .skill
                    .as_ref()
                    .map(|(_, n, v)| format!("{n}@{v}"))
                    .unwrap_or_default();
                let payload = json!({ "turn_id": self.turn, "question": out.question, "previews": ids,
                    "findings": out.findings, "suggestions": out.suggestions, "skill": skill,
                    "tools": out.calls.iter().map(|c| &c.tool).collect::<Vec<_>>() });
                let _ = db
                    .ai_message_add(self.conv, "assistant", &out.text, Some(self.turn), &payload)
                    .await;
                fin.status = "done".into();
                fin.skill = skill;
                fin.model = out.model.clone();
                fin.tokens_in = out.tokens_in as i64;
                fin.tokens_out = out.tokens_out as i64;
                fin.calls = out
                    .calls
                    .iter()
                    .map(|c| (c.tool.clone(), c.input.clone(), c.ok, c.summary.clone()))
                    .collect();
            }
            Err(e) => {
                let msg = if e.code == "ai_stopped" {
                    STOPPED.to_owned()
                } else {
                    format!("Trợ lý chưa trả lời được: {}", e.message_vi)
                };
                (fin.tokens_in, fin.tokens_out) = gw.used();
                let _ = db
                    .ai_message_add(
                        self.conv,
                        "assistant",
                        &msg,
                        Some(self.turn),
                        &json!({ "turn_id": self.turn, "error": true }),
                    )
                    .await;
                fin.status = "error".into();
                fin.error = e.message_vi;
            }
        }
        let _ = db.ai_turn_finish(self.turn, &fin).await;
    }
}

#[derive(Serialize)]
pub struct TurnOut {
    pub turn: AiTurnRow,
    pub calls: Vec<AiToolCallRow>,
}

pub(crate) async fn get_turn(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<TurnOut>> {
    let t = cx.db.ai_turn(id).await?;
    let reviewer =
        cx.session.actor.is_data_admin || cx.session.actor.has(Function::AiSkills, Action::APPROVE);
    if !reviewer {
        own_conv(&cx, t.conversation_id).await?;
    }
    Ok(Json(TurnOut {
        calls: cx.db.ai_tool_calls(id).await?,
        turn: t,
    }))
}

pub(crate) async fn list_turns(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<AiTurnRow>>> {
    let limit = q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(200);
    Ok(Json(cx.db.ai_turns(limit).await?))
}
