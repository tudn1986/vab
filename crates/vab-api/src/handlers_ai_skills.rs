use crate::{ApiJson, ApiResult, Ctx, OkOut};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use vab_app::{AppError, ErrorKind};
use vab_assistant::package::{self, Package, PluginManifest, SkillPackage};
use vab_assistant::skill::{self, SkillMeta};
use vab_assistant::turn::SkillEntry;
use vab_assistant::{system, tools};
use vab_domain::permission::{Action, Actor, Function};
use vab_store_sqlite::{AiPluginRow, AiSkillNew, AiSkillRow, Db, ai_memory_key_user};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn owner_key(a: &Actor) -> String {
    ai_memory_key_user(&a.user_id)
        .trim_start_matches("user:")
        .to_owned()
}

fn can_approve(a: &Actor) -> bool {
    a.has(Function::AiSkills, Action::APPROVE)
}

fn mine(a: &Actor, s: &AiSkillRow) -> bool {
    s.scope == "personal" && s.owner_key == owner_key(a)
}

fn visible(a: &Actor, s: &AiSkillRow) -> bool {
    s.scope != "personal" || mine(a, s)
}

fn may_edit(a: &Actor, s: &AiSkillRow) -> bool {
    match s.scope.as_str() {
        "personal" => mine(a, s),
        "company" => s.plugin_id.is_none() && (s.created_by == a.username || can_approve(a)),
        _ => false,
    }
}

pub(crate) async fn ensure_system(db: &Db) -> Result<(), AppError> {
    let have = db.ai_plugins().await?;
    if have.iter().any(|p| {
        p.scope == "system" && p.name == system::PLUGIN_NAME && p.version == system::PLUGIN_VERSION
    }) {
        return Ok(());
    }
    let skills: Vec<AiSkillNew> = system::parsed()
        .into_iter()
        .map(|(_, md, p)| AiSkillNew {
            name: p.meta.name.clone(),
            version: p.meta.version(),
            scope: "system".into(),
            owner_key: String::new(),
            plugin_id: None,
            status: "active".into(),
            description: p.meta.description.clone(),
            allowed_tools: p.meta.allowed_tools.clone(),
            skill_md: md.to_owned(),
            files: BTreeMap::new(),
        })
        .collect();
    let m = system::manifest();
    let mv = serde_json::to_value(&m).map_err(AppError::internal)?;
    db.ai_plugin_install(
        None,
        &m.name,
        &m.version,
        "system",
        "active",
        &m.description,
        system::README,
        &mv,
        &skills,
    )
    .await?;
    Ok(())
}

fn entry(
    row: &AiSkillRow,
    md: &str,
    files: BTreeMap<String, Vec<u8>>,
    preview_only: bool,
) -> Option<SkillEntry> {
    let p = skill::parse_skill_md(md).ok()?;
    Some(SkillEntry {
        id: row.id,
        name: row.name.clone(),
        version: row.version.clone(),
        scope: row.scope.clone(),
        description: row.description.clone(),
        allowed_tools: row.allowed_tools.clone(),
        body: p.body,
        files,
        preview_only,
    })
}

pub(crate) async fn turn_skills(db: &Db, user: &Actor) -> Result<Vec<SkillEntry>, AppError> {
    ensure_system(db).await?;
    let rows = db.ai_skills().await?;
    let testing: Vec<&AiSkillRow> = rows
        .iter()
        .filter(|s| {
            s.status == "testing"
                && (mine(user, s) || (s.scope == "company" && s.created_by == user.username))
        })
        .collect();
    let mut out = Vec::new();
    for s in rows
        .iter()
        .filter(|s| s.status == "active" && visible(user, s))
    {
        if testing
            .iter()
            .any(|t| t.name == s.name && t.scope == s.scope)
        {
            continue;
        }
        let (row, md, files) = db.ai_skill(s.id).await?;
        out.extend(entry(&row, &md, files, false));
    }
    for t in testing {
        let (row, md, files) = db.ai_skill(t.id).await?;
        out.extend(entry(&row, &md, files, true));
    }
    Ok(out)
}

pub(crate) async fn list_skills(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<AiSkillRow>>> {
    ensure_system(&cx.db).await?;
    let a = &cx.session.actor;
    Ok(Json(
        cx.db
            .ai_skills()
            .await?
            .into_iter()
            .filter(|s| visible(a, s))
            .collect(),
    ))
}

#[derive(Serialize)]
pub struct SkillFile {
    pub path: String,
    pub size: usize,
    pub text: Option<String>,
}

#[derive(Serialize)]
pub struct SkillOut {
    pub skill: AiSkillRow,
    pub skill_md: String,
    pub files: Vec<SkillFile>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub can_edit: bool,
    pub can_approve: bool,
}

async fn load(
    cx: &Ctx,
    id: i64,
) -> Result<(AiSkillRow, String, BTreeMap<String, Vec<u8>>), AppError> {
    let (row, md, files) = cx.db.ai_skill(id).await?;
    if !visible(&cx.session.actor, &row) {
        return Err(AppError::not_found("kỹ năng"));
    }
    Ok((row, md, files))
}

pub(crate) async fn get_skill(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<SkillOut>> {
    let (row, md, files) = load(&cx, id).await?;
    let mut all = files.clone();
    all.insert("SKILL.md".into(), md.as_bytes().to_vec());
    let (warnings, errors) = match package::skill_from_dir(Some(&row.name), &all) {
        Ok(p) => (p.check.warnings, p.check.errors),
        Err(e) => (vec![], vec![e.message_vi]),
    };
    let a = &cx.session.actor;
    Ok(Json(SkillOut {
        can_edit: may_edit(a, &row) && matches!(row.status.as_str(), "draft" | "testing"),
        can_approve: can_approve(a),
        files: files
            .into_iter()
            .map(|(path, b)| {
                let text = if path.ends_with(".xlsx") {
                    None
                } else {
                    String::from_utf8(b.clone()).ok()
                };
                SkillFile {
                    path,
                    size: b.len(),
                    text,
                }
            })
            .collect(),
        skill: row,
        skill_md: md,
        warnings,
        errors,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SkillIn {
    pub scope: String,
    pub skill_md: String,
    #[serde(default)]
    pub files: Option<BTreeMap<String, String>>,
}

fn build(
    a: &Actor,
    scope: &str,
    md: &str,
    files: BTreeMap<String, Vec<u8>>,
) -> Result<(AiSkillNew, SkillPackage), AppError> {
    if !matches!(scope, "personal" | "company") {
        return Err(AppError::bad_request(
            "ai_skill_scope",
            "Phạm vi kỹ năng là cá nhân hoặc công ty.",
        ));
    }
    let mut all = files.clone();
    all.insert("SKILL.md".into(), md.as_bytes().to_vec());
    let p = package::skill_from_dir(None, &all)?;
    if !p.check.errors.is_empty() {
        return Err(AppError::bad_request(
            "ai_skill_invalid",
            p.check.errors.join(" "),
        ));
    }
    let n = AiSkillNew {
        name: p.parsed.meta.name.clone(),
        version: p.parsed.meta.version(),
        scope: scope.into(),
        owner_key: if scope == "personal" {
            owner_key(a)
        } else {
            String::new()
        },
        plugin_id: None,
        status: "draft".into(),
        description: p.parsed.meta.description.clone(),
        allowed_tools: p.parsed.meta.allowed_tools.clone(),
        skill_md: md.to_owned(),
        files: p.files.clone(),
    };
    Ok((n, p))
}

fn text_files(f: BTreeMap<String, String>) -> BTreeMap<String, Vec<u8>> {
    f.into_iter().map(|(k, v)| (k, v.into_bytes())).collect()
}

#[derive(Serialize)]
pub struct IdOut {
    pub id: i64,
}

pub(crate) async fn create_skill(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<SkillIn>,
) -> ApiResult<Json<IdOut>> {
    let a = &cx.session.actor;
    if !a.has(Function::AiSkills, Action::CREATE) {
        return Err(AppError::forbidden().into());
    }
    let (n, _) = build(
        a,
        &b.scope,
        &b.skill_md,
        text_files(b.files.unwrap_or_default()),
    )?;
    Ok(Json(IdOut {
        id: cx.db.ai_skill_insert(a, &n).await?,
    }))
}

pub(crate) async fn update_skill(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<SkillIn>,
) -> ApiResult<Json<OkOut>> {
    let a = &cx.session.actor;
    let (row, _, old) = load(&cx, id).await?;
    if !may_edit(a, &row) {
        return Err(AppError::forbidden().into());
    }
    let files = b.files.map(text_files).unwrap_or(old);
    let (mut n, _) = build(a, &row.scope, &b.skill_md, files)?;
    n.status = row.status.clone();
    n.owner_key = row.owner_key.clone();
    cx.db.ai_skill_update(a, id, &n).await?;
    Ok(Json(OkOut { ok: true }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct StatusIn {
    pub to: String,
}

pub(crate) async fn set_skill_status(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StatusIn>,
) -> ApiResult<Json<OkOut>> {
    let a = &cx.session.actor;
    let (row, _, _) = load(&cx, id).await?;
    if row.plugin_id.is_some() && row.scope != "personal" {
        return Err(AppError::bad_request(
            "ai_skill_plugin",
            "Kỹ năng thuộc plugin đổi trạng thái theo plugin.",
        )
        .into());
    }
    let personal = row.scope == "personal";
    let editor = may_edit(a, &row);
    let (from, ok): (&[&str], bool) = match b.to.as_str() {
        "testing" => (&["draft"], editor),
        "draft" if row.status == "pending" => (&["pending"], can_approve(a) || editor),
        "draft" => (&["testing"], editor),
        "pending" => (&["draft", "testing"], !personal && editor),
        "active" if personal => (&["draft", "testing"], editor),
        "active" if row.created_by == a.username => {
            return Err(AppError::new(
                ErrorKind::Forbidden,
                "ai_skill_self_approve",
                "Người soạn không tự duyệt kỹ năng công ty; nhờ người khác có quyền Duyệt.",
            )
            .into());
        }
        "active" => (&["pending"], can_approve(a)),
        "retired" => (&["active"], if personal { editor } else { can_approve(a) }),
        _ => {
            return Err(
                AppError::bad_request("ai_skill_status", "Trạng thái không hợp lệ.").into(),
            );
        }
    };
    if !ok {
        return Err(AppError::forbidden().into());
    }
    cx.db.ai_skill_set_status(a, id, from, &b.to).await?;
    Ok(Json(OkOut { ok: true }))
}

pub(crate) async fn delete_skill(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OkOut>> {
    let a = &cx.session.actor;
    let (row, _, _) = load(&cx, id).await?;
    if !may_edit(a, &row) {
        return Err(AppError::forbidden().into());
    }
    cx.db.ai_skill_delete(a, id).await?;
    Ok(Json(OkOut { ok: true }))
}

#[derive(Serialize)]
pub struct ImportOut {
    pub kind: String,
    pub skill_id: Option<i64>,
    pub plugin_id: Option<i64>,
    pub status: String,
    pub skills: Vec<String>,
    pub warnings: Vec<String>,
}

pub(crate) async fn import_package(
    axum::Extension(cx): Cx,
    Query(q): Q,
    body: Bytes,
) -> ApiResult<Json<ImportOut>> {
    let a = &cx.session.actor;
    if !a.has(Function::AiSkills, Action::CREATE) {
        return Err(AppError::forbidden().into());
    }
    let pkg = package::read_package(&body)?;
    let is_plugin = matches!(pkg, Package::Plugin { .. });
    let scope = q
        .get("scope")
        .map_or(
            if is_plugin { "company" } else { "personal" },
            String::as_str,
        )
        .to_owned();
    if is_plugin && scope != "company" {
        return Err(AppError::bad_request("ai_plugin_scope", "Plugin chỉ cài cho cả công ty (chờ kế toán trưởng duyệt). Muốn dùng riêng, nhập từng kỹ năng ở phạm vi cá nhân.").into());
    }
    match pkg {
        Package::Skill(p) => {
            if !p.check.errors.is_empty() {
                return Err(
                    AppError::bad_request("ai_skill_invalid", p.check.errors.join(" ")).into(),
                );
            }
            let (n, p2) = build(a, &scope, &p.skill_md, p.files.clone())?;
            let id = cx.db.ai_skill_insert(a, &n).await?;
            Ok(Json(ImportOut {
                kind: "skill".into(),
                skill_id: Some(id),
                plugin_id: None,
                status: "draft".into(),
                skills: vec![n.name],
                warnings: p2.check.warnings,
            }))
        }
        Package::Plugin {
            manifest,
            readme,
            skills,
            errors,
        } => {
            let mut errs = errors;
            let mut warnings = Vec::new();
            let mut news = Vec::new();
            for s in &skills {
                errs.extend(
                    s.check
                        .errors
                        .iter()
                        .map(|e| format!("{}: {e}", s.parsed.meta.name)),
                );
                warnings.extend(
                    s.check
                        .warnings
                        .iter()
                        .map(|e| format!("{}: {e}", s.parsed.meta.name)),
                );
                if s.check.errors.is_empty() {
                    let (n, _) = build(a, &scope, &s.skill_md, s.files.clone())?;
                    news.push(n);
                }
            }
            if !skill::valid_name(&manifest.name) {
                errs.push(format!("Tên plugin \"{}\" không hợp lệ.", manifest.name));
            }
            if skills.is_empty() {
                errs.push("Plugin không có kỹ năng nào trong skills/.".into());
            }
            if manifest.name == system::PLUGIN_NAME {
                errs.push("Tên plugin trùng plugin hệ thống.".into());
            }
            if !errs.is_empty() {
                return Err(AppError::bad_request("ai_plugin_invalid", errs.join(" ")).into());
            }
            let status = if scope == "company" {
                "pending"
            } else {
                "testing"
            };
            for n in &mut news {
                n.status = status.into();
            }
            let mv = serde_json::to_value(&manifest).map_err(AppError::internal)?;
            let id = cx
                .db
                .ai_plugin_install(
                    Some(a),
                    &manifest.name,
                    &manifest.version,
                    &scope,
                    status,
                    &manifest.description,
                    &readme,
                    &mv,
                    &news,
                )
                .await?;
            Ok(Json(ImportOut {
                kind: "plugin".into(),
                skill_id: None,
                plugin_id: Some(id),
                status: status.into(),
                skills: news.into_iter().map(|n| n.name).collect(),
                warnings,
            }))
        }
    }
}

fn zip_response(name: &str, bytes: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}.zip\""),
            ),
        ],
        bytes,
    )
        .into_response()
}

pub(crate) async fn export_skill(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let (row, md, files) = load(&cx, id).await?;
    Ok(zip_response(
        &format!("{}-{}", row.name, row.version),
        package::export_skill(&row.name, &md, &files)?,
    ))
}

pub(crate) async fn list_plugins(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<AiPluginRow>>> {
    ensure_system(&cx.db).await?;
    let a = &cx.session.actor;
    let rows = cx.db.ai_plugins().await?;
    Ok(Json(
        rows.into_iter()
            .filter(|p| p.scope != "personal" || p.installed_by == a.username)
            .collect(),
    ))
}

pub(crate) async fn set_plugin_status(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StatusIn>,
) -> ApiResult<Json<OkOut>> {
    let a = &cx.session.actor;
    let p = cx.db.ai_plugin(id).await?;
    let own = p.scope == "personal" && p.installed_by == a.username;
    if !(own || can_approve(a)) {
        return Err(AppError::forbidden().into());
    }
    if !matches!(b.to.as_str(), "active" | "retired") {
        return Err(AppError::bad_request(
            "ai_plugin_status",
            "Plugin chỉ chuyển sang Đang dùng hoặc Ngừng dùng.",
        )
        .into());
    }
    if b.to == "active" && p.status == "pending" && p.installed_by == a.username {
        return Err(AppError::new(
            ErrorKind::Forbidden,
            "ai_plugin_self_approve",
            "Người cài không tự duyệt plugin; nhờ người khác có quyền Duyệt.",
        )
        .into());
    }
    cx.db.ai_plugin_set_status(a, id, &b.to).await?;
    Ok(Json(OkOut { ok: true }))
}

pub(crate) async fn export_plugin(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let p = cx.db.ai_plugin(id).await?;
    if p.scope == "personal" && p.installed_by != cx.session.actor.username {
        return Err(AppError::not_found("plugin").into());
    }
    let manifest: PluginManifest =
        serde_json::from_value(p.manifest.clone()).unwrap_or_else(|_| PluginManifest {
            name: p.name.clone(),
            version: p.version.clone(),
            description: p.description.clone(),
            ..Default::default()
        });
    let mut skills = Vec::new();
    for sid in cx.db.ai_plugin_skill_ids(id).await? {
        let (row, md, files) = cx.db.ai_skill(sid).await?;
        skills.push((row.name, md, files));
    }
    Ok(zip_response(
        &format!("{}-{}", p.name, p.version),
        package::export_plugin(&manifest, &p.readme, &skills)?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct FromConvIn {
    pub conversation_id: i64,
    pub name: String,
    pub description: String,
}

pub(crate) async fn from_conversation(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<FromConvIn>,
) -> ApiResult<Json<IdOut>> {
    let a = &cx.session.actor;
    if !a.has(Function::AiSkills, Action::CREATE) {
        return Err(AppError::forbidden().into());
    }
    if cx.db.ai_conv_owner(b.conversation_id).await? != a.user_id {
        return Err(AppError::not_found("cuộc trò chuyện").into());
    }
    let msgs = cx.db.ai_messages(b.conversation_id).await?;
    let mut steps = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for m in &msgs {
        if m.role == "user" {
            steps.push(format!(
                "{}. Người dùng yêu cầu: {}",
                steps.len() + 1,
                m.text.replace('\n', " ")
            ));
        }
        for t in m.payload["tools"].as_array().into_iter().flatten() {
            if let Some(t) = t.as_str()
                && tools::find(t).is_some()
                && !used.iter().any(|u| u == t)
            {
                used.push(t.to_owned());
            }
        }
    }
    if used.is_empty() {
        used.push("doc_excel".into());
    }
    let mut metadata = BTreeMap::new();
    metadata.insert("vab-version".to_owned(), "0.1.0".to_owned());
    let meta = SkillMeta {
        name: b.name.trim().to_owned(),
        description: b.description.trim().to_owned(),
        allowed_tools: used,
        metadata,
        ..Default::default()
    };
    let body = format!(
        "# {}\n\nSoạn từ một cuộc trò chuyện với trợ lý; hãy sửa lại các bước cho đúng cách làm của bạn.\n\n## Các bước\n\n{}\n\n\
         ## Lưu ý\n\n- Chỉ lập bản xem trước; người dùng bấm Tạo nháp.\n- Mỗi số tiền ghi rõ ô nguồn hoặc phép tính.\n",
        meta.name,
        steps.join("\n")
    );
    let md = skill::render(&meta, &body);
    let (n, _) = build(a, "personal", &md, BTreeMap::new())?;
    Ok(Json(IdOut {
        id: cx.db.ai_skill_insert(a, &n).await?,
    }))
}
