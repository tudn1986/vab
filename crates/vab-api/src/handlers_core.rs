use crate::{ApiJson, ApiResult, AppState, Ctx};
use axum::Json;
use axum::extract::{ConnectInfo, FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use vab_app::AppError;
use vab_app::input::{
    CreateDataInput, NewAccountInput, NewObjectInput, ObjectRolesInput, UpdateObjectInput,
};
use vab_domain::account::{AccountingObject, ObjectKind, ObjectRole};
use vab_domain::dates::parse_date;
use vab_domain::permission::{Action, Function};
use vab_domain::{AccountId, ObjectId, UserId};
use vab_store_sqlite::{
    LoginResult, RegistryEntry, UserAccess, UserExtra, create_data, read_registry, with_extra,
};

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedDataOut {
    pub code: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedIdOut {
    pub id: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct VerifyOut {
    pub ok: bool,
    pub entries: i64,
    pub audit_events: i64,
    pub issues: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BackupOut {
    pub file: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ShutdownOut {
    pub backed_up: usize,
    pub failed: Vec<String>,
}

pub(crate) fn id<T: std::str::FromStr<Err = vab_domain::DomainError>>(
    s: &str,
) -> Result<T, AppError> {
    s.parse::<T>().map_err(AppError::from)
}

pub(crate) fn date_q(q: &HashMap<String, String>, key: &str) -> Result<time::Date, AppError> {
    let s = q
        .get(key)
        .ok_or_else(|| AppError::bad_request("invalid_input", format!("Thiếu tham số {key}.")))?;
    parse_date(s).map_err(AppError::from)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct HealthOut {
    pub status: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_in_seconds: Option<u64>,
}

pub(crate) async fn health(State(st): State<Arc<AppState>>) -> Json<HealthOut> {
    Json(HealthOut {
        status: "ok".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        stop_in_seconds: st.stop_in_seconds(),
    })
}

pub(crate) async fn openapi() -> Json<Value> {
    Json(crate::gate::openapi())
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct DataFileOut {
    code: String,
    name: String,
    file: String,
    created_at: String,
    size_bytes: Option<u64>,
    modified_at: Option<i64>,
    last_backup_at: Option<i64>,
}

fn unix_secs(t: std::time::SystemTime) -> Option<i64> {
    t.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

impl DataFileOut {
    fn of(e: RegistryEntry, data_dir: &std::path::Path, backups: &std::path::Path) -> Self {
        let path = data_dir.join(&e.file);
        let size = |p: String| std::fs::metadata(p).ok().map(|m| m.len());
        let size_bytes = size(path.display().to_string())
            .map(|main| main + size(format!("{}-wal", path.display())).unwrap_or(0));
        let modified_at = vab_store_sqlite::backup::data_modified(&path).and_then(unix_secs);
        let last_backup_at = vab_store_sqlite::backup::latest_backup(backups, &e.code)
            .and_then(|(_, t)| unix_secs(t));
        Self {
            code: e.code,
            name: e.name,
            file: e.file,
            created_at: e.created_at,
            size_bytes,
            modified_at,
            last_backup_at,
        }
    }
}

pub(crate) async fn list_data_files(
    State(st): State<Arc<AppState>>,
) -> ApiResult<Json<Vec<DataFileOut>>> {
    let backups = st.backups_dir();
    let files: Vec<DataFileOut> = read_registry(&st.data_dir)
        .into_iter()
        .map(|e| DataFileOut::of(e, &st.data_dir, &backups))
        .collect();
    Ok(Json(files))
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct RulePackageOut {
    code: String,
    name: String,
    regime: String,
    version: String,
    review_status: String,
}

pub(crate) async fn rule_packages() -> ApiResult<Json<Vec<RulePackageOut>>> {
    let list =
        vab_catalog::Catalog::packages().map_err(|e| vab_app::AppError::internal(e.to_string()))?;
    Ok(Json(
        list.into_iter()
            .map(|p| RulePackageOut {
                code: p.code,
                name: p.name,
                regime: p.regime,
                version: p.version,
                review_status: p.review_status,
            })
            .collect(),
    ))
}

pub(crate) async fn create_data_file(
    State(st): State<Arc<AppState>>,
    ApiJson(input): ApiJson<CreateDataInput>,
) -> ApiResult<Json<CreatedDataOut>> {
    let db = create_data(&st.data_dir, &input).await?;
    st.insert(&input.code, db).await;
    Ok(Json(CreatedDataOut { code: input.code }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct LoginBody {
    data: String,
    username: String,
    password: String,
}

fn prefixed(code: &str, mut r: LoginResult) -> LoginResult {
    r.token = format!("{code}~{}", r.token);
    r
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct LoginOut {
    token: String,
    user_id: String,
    username: String,
    display_name: String,
    must_change_password: bool,
    is_admin: bool,
}

impl From<LoginResult> for LoginOut {
    fn from(r: LoginResult) -> Self {
        Self {
            token: r.token,
            user_id: r.user_id,
            username: r.username,
            display_name: r.display_name,
            must_change_password: r.must_change_password,
            is_admin: r.is_admin,
        }
    }
}

pub(crate) struct ClientIp(Option<IpAddr>);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        Ok(ClientIp(peer.map(|c| c.0.ip())))
    }
}

pub(crate) async fn login(
    State(st): State<Arc<AppState>>,
    ClientIp(ip): ClientIp,
    ApiJson(b): ApiJson<LoginBody>,
) -> ApiResult<Json<LoginOut>> {
    let db = st.db(&b.data).await?;
    let r = db.login_from(&b.username, &b.password, ip).await?;
    Ok(Json(LoginOut::from(prefixed(&b.data, r))))
}

fn raw(cx: &Ctx) -> &str {
    cx.token.split_once('~').map_or("", |x| x.1)
}

pub(crate) async fn logout(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.logout(raw(&cx)).await?;
    Ok(Json(crate::OkOut { ok: true }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct ChangePw {
    old_password: String,
    new_password: String,
}

pub(crate) async fn change_password(
    axum::Extension(cx): axum::Extension<Ctx>,
    ApiJson(b): ApiJson<ChangePw>,
) -> ApiResult<Json<LoginOut>> {
    let r = cx
        .db
        .change_password(cx.session.actor.user_id, &b.old_password, &b.new_password)
        .await?;
    Ok(Json(LoginOut::from(prefixed(&cx.code, r))))
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct GrantOut {
    function: String,
    actions: u16,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct MeOut {
    user_id: String,
    username: String,
    display_name: String,
    is_admin: bool,
    self_posting: bool,
    must_change_password: bool,
    data: String,
    grants: Vec<GrantOut>,
}

pub(crate) async fn me(axum::Extension(cx): axum::Extension<Ctx>) -> ApiResult<Json<MeOut>> {
    let a = &cx.session.actor;
    let grants: Vec<GrantOut> = Function::ALL
        .iter()
        .map(|f| GrantOut {
            function: f.as_str().to_owned(),
            actions: a.grants(*f).bits(),
        })
        .collect();
    Ok(Json(MeOut {
        user_id: a.user_id.to_string(),
        username: a.username.clone(),
        display_name: cx.session.display_name.clone(),
        is_admin: a.is_data_admin,
        self_posting: a.self_posting,
        must_change_password: cx.session.must_change_password,
        data: cx.code.clone(),
        grants,
    }))
}

#[derive(Serialize)]
pub(crate) struct UserOut {
    #[serde(flatten)]
    user: vab_app::admin::UserRow,
    #[serde(flatten)]
    access: UserAccess,
}

pub(crate) async fn list_users(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<Vec<UserOut>>> {
    let users = cx.db.users().list_users(&cx.session.actor).await?;
    let mut access = cx.db.user_access().await?;
    let rows = users.into_iter().map(|user| UserOut {
        access: access.remove(&user.id).unwrap_or_default(),
        user,
    });
    Ok(Json(rows.collect()))
}

#[derive(Deserialize)]
pub(crate) struct NewUserInput {
    #[serde(flatten)]
    user: vab_app::input::NewUserInput,
    #[serde(default)]
    all_branches: bool,
    #[serde(default)]
    branches: Vec<String>,
}

pub(crate) async fn create_user(
    axum::Extension(cx): axum::Extension<Ctx>,
    ApiJson(b): ApiJson<NewUserInput>,
) -> ApiResult<Json<CreatedIdOut>> {
    let extra = UserExtra {
        all_branches: b.all_branches,
        branches: b.branches,
        ..UserExtra::default()
    };
    let id = with_extra(extra, cx.db.users().create_user(&cx.session.actor, &b.user)).await?;
    Ok(Json(CreatedIdOut { id: id.to_string() }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct UpdateUser {
    display_name: Option<String>,
    active: Option<bool>,
    self_posting: Option<bool>,
    role_codes: Option<Vec<String>>,
    unlock: Option<bool>,
}

pub(crate) async fn update_user(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(uid): Path<String>,
    ApiJson(b): ApiJson<UpdateUser>,
) -> ApiResult<Json<crate::OkOut>> {
    let uid: UserId = id(&uid)?;
    let extra = UserExtra {
        unlock: b.unlock.unwrap_or(false),
        ..UserExtra::default()
    };
    with_extra(
        extra,
        cx.db.users().update_user(
            &cx.session.actor,
            uid,
            b.display_name.as_deref(),
            b.active,
            b.self_posting,
            b.role_codes.as_deref(),
        ),
    )
    .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct TempPasswordOut {
    temp_password: String,
}

pub(crate) async fn reset_user_password(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(uid): Path<String>,
) -> ApiResult<Json<TempPasswordOut>> {
    let uid: UserId = id(&uid)?;
    let temp_password = cx.db.users().reset_password(&cx.session.actor, uid).await?;
    Ok(Json(TempPasswordOut { temp_password }))
}

#[derive(Serialize)]
pub(crate) struct RoleOut {
    #[serde(flatten)]
    role: vab_app::admin::RoleRow,
    version: i64,
}

pub(crate) async fn list_roles(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<Vec<RoleOut>>> {
    let versions = cx.db.role_versions().await?;
    let roles = cx.db.users().list_roles(&cx.session.actor).await?;
    let rows = roles.into_iter().map(|role| RoleOut {
        version: versions.get(&role.code).copied().unwrap_or(1),
        role,
    });
    Ok(Json(rows.collect()))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct RoleBody {
    grants: Vec<GrantBody>,
    expected_version: Option<i64>,
}
#[derive(Deserialize, utoipa::ToSchema)]
struct GrantBody {
    function: String,
    actions: u16,
}

pub(crate) async fn set_role(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<RoleBody>,
) -> ApiResult<Json<crate::OkOut>> {
    let grants = b
        .grants
        .iter()
        .map(|g| {
            Ok((
                Function::parse(&g.function)?,
                Action::from_bits_truncate(g.actions),
            ))
        })
        .collect::<Result<Vec<_>, vab_domain::DomainError>>()
        .map_err(AppError::from)?;
    let extra = UserExtra {
        expected_version: b.expected_version,
        ..UserExtra::default()
    };
    with_extra(
        extra,
        cx.db
            .users()
            .set_role_grants(&cx.session.actor, &code, &grants),
    )
    .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn list_accounts(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<Vec<vab_domain::account::Account>>> {
    Ok(Json(
        cx.db.catalog_ops().list_accounts(&cx.session.actor).await?,
    ))
}

pub(crate) async fn add_account(
    axum::Extension(cx): axum::Extension<Ctx>,
    ApiJson(b): ApiJson<NewAccountInput>,
) -> ApiResult<Json<vab_domain::account::Account>> {
    Ok(Json(
        cx.db
            .catalog_ops()
            .add_account(&cx.session.actor, &b)
            .await?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct ActiveBody {
    pub(crate) active: bool,
}

pub(crate) async fn set_account_active(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(aid): Path<String>,
    ApiJson(b): ApiJson<ActiveBody>,
) -> ApiResult<Json<crate::OkOut>> {
    let aid: AccountId = id(&aid)?;
    cx.db
        .catalog_ops()
        .set_account_active(&cx.session.actor, aid, b.active)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn list_objects(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<Vec<vab_domain::account::AccountingObject>>> {
    let list = cx.db.catalog_ops().list_objects(&cx.session.actor).await?;
    Ok(Json(list.into_iter().map(|o| masked(&cx, o)).collect()))
}

fn sees_staff(cx: &Ctx) -> bool {
    let me = &cx.session.actor;
    me.has(Function::Employees, Action::USE) || me.has(Function::Payroll, Action::USE)
}

fn is_staff(o: &AccountingObject) -> bool {
    o.kind == ObjectKind::Employee || o.roles.iter().any(|r| r.role == ObjectRole::Employee)
}

fn masked(cx: &Ctx, mut o: AccountingObject) -> AccountingObject {
    if is_staff(&o) && !sees_staff(cx) {
        o.tax_code.clear();
    }
    o
}

async fn keep_masked_tax_code(
    cx: &Ctx,
    oid: ObjectId,
    b: &mut UpdateObjectInput,
) -> Result<(), AppError> {
    let me = &cx.session.actor;
    if sees_staff(cx) || !me.has(Function::Objects, Action::USE) {
        return Ok(());
    }
    let list = cx.db.catalog_ops().list_objects(me).await?;
    let Some(o) = list.into_iter().find(|o| o.id == oid && is_staff(o)) else {
        return Ok(());
    };
    if let Some(e) = &mut b.expected
        && e.tax_code.trim().is_empty()
    {
        e.tax_code.clone_from(&o.tax_code);
    }
    if b.tax_code.trim().is_empty() {
        b.tax_code = o.tax_code;
    }
    Ok(())
}

pub(crate) async fn add_object(
    axum::Extension(cx): axum::Extension<Ctx>,
    ApiJson(b): ApiJson<NewObjectInput>,
) -> ApiResult<Json<vab_domain::account::AccountingObject>> {
    Ok(Json(
        cx.db
            .catalog_ops()
            .add_object(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_object(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(oid): Path<String>,
    ApiJson(mut b): ApiJson<UpdateObjectInput>,
) -> ApiResult<Json<vab_domain::account::AccountingObject>> {
    let oid: ObjectId = id(&oid)?;
    keep_masked_tax_code(&cx, oid, &mut b).await?;
    let o = cx
        .db
        .catalog_ops()
        .update_object(&cx.session.actor, oid, &b)
        .await?;
    Ok(Json(masked(&cx, o)))
}

pub(crate) async fn set_object_active(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(oid): Path<String>,
    ApiJson(b): ApiJson<ActiveBody>,
) -> ApiResult<Json<crate::OkOut>> {
    let oid: ObjectId = id(&oid)?;
    cx.db
        .catalog_ops()
        .set_object_active(&cx.session.actor, oid, b.active)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn set_object_roles(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(oid): Path<String>,
    ApiJson(b): ApiJson<ObjectRolesInput>,
) -> ApiResult<Json<vab_domain::account::AccountingObject>> {
    let oid: ObjectId = id(&oid)?;
    let o = cx
        .db
        .catalog_ops()
        .set_object_roles(&cx.session.actor, oid, &b)
        .await?;
    Ok(Json(masked(&cx, o)))
}

pub(crate) async fn list_currencies(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<Vec<vab_domain::money::Currency>>> {
    Ok(Json(
        cx.db
            .catalog_ops()
            .list_currencies(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn list_rates(
    axum::Extension(cx): axum::Extension<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Vec<vab_app::admin::ExchangeRateRow>>> {
    Ok(Json(
        cx.db
            .catalog_ops()
            .list_rates(&cx.session.actor, q.get("currency").map(String::as_str))
            .await?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct RateBody {
    currency: String,
    date: String,
    rate: String,
}

pub(crate) async fn set_rate(
    axum::Extension(cx): axum::Extension<Ctx>,
    ApiJson(b): ApiJson<RateBody>,
) -> ApiResult<Json<crate::OkOut>> {
    let d = parse_date(&b.date).map_err(AppError::from)?;
    cx.db
        .catalog_ops()
        .set_exchange_rate(&cx.session.actor, &b.currency, d, &b.rate)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn delete_rate(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path((currency, date)): Path<(String, String)>,
) -> ApiResult<Json<crate::OkOut>> {
    let d = parse_date(&date).map_err(AppError::from)?;
    cx.db
        .catalog_ops()
        .delete_exchange_rate(&cx.session.actor, &currency, d)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct RuleBody {
    pattern: String,
    reset: String,
}

pub(crate) async fn update_number_rule(
    axum::Extension(cx): axum::Extension<Ctx>,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<RuleBody>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .catalog_ops()
        .update_number_rule(&cx.session.actor, &code, &b.pattern, &b.reset)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn list_audit(
    axum::Extension(cx): axum::Extension<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Vec<vab_app::admin::AuditRow>>> {
    let limit = q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(200);
    Ok(Json(
        cx.db
            .catalog_ops()
            .list_audit(&cx.session.actor, limit)
            .await?,
    ))
}

pub(crate) async fn search_audit(
    axum::Extension(cx): axum::Extension<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<vab_app::admin::AuditPage>> {
    let day = |k: &str| -> Result<Option<time::Date>, AppError> {
        q.get(k)
            .filter(|s| !s.is_empty())
            .map(|s| parse_date(s).map_err(AppError::from))
            .transpose()
    };
    let text = |k: &str| q.get(k).filter(|s| !s.is_empty()).cloned();
    let f = vab_app::admin::AuditQuery {
        from: day("from")?,
        to: day("to")?,
        actor: text("actor"),
        text: text("q"),
        kinds: text("kinds")
            .map(|s| s.split(',').map(str::to_owned).collect())
            .unwrap_or_default(),
        before: q.get("before").and_then(|s| s.parse().ok()),
        limit: q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(500),
    };
    Ok(Json(
        cx.db
            .catalog_ops()
            .search_audit(&cx.session.actor, &f)
            .await?,
    ))
}

pub(crate) async fn verify(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<VerifyOut>> {
    let r = cx.db.verify().await?;
    Ok(Json(VerifyOut {
        ok: r.ok(),
        entries: r.entries,
        audit_events: r.audit_events,
        issues: r.issues,
        warnings: r.warnings,
    }))
}

pub(crate) async fn backup(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<BackupOut>> {
    let p = cx.db.backup_into(&cx.state.backups_dir(), &cx.code).await?;
    cx.state.after_backup(&cx.code, &p);
    Ok(Json(BackupOut {
        file: p.file_name().map(|n| n.to_string_lossy().into_owned()),
    }))
}

pub(crate) async fn shutdown(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<ShutdownOut>> {
    let results = cx.state.backup_all().await;
    let failed: Vec<String> = results
        .iter()
        .filter(|(_, r)| r.is_err())
        .map(|(c, _)| c.clone())
        .collect();
    cx.state.shutdown.notify_one();
    Ok(Json(ShutdownOut {
        backed_up: results.len() - failed.len(),
        failed,
    }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ActiveUserOut {
    pub name: String,
    pub data: String,
    pub idle_minutes: u32,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct StopPlanOut {
    pub stop_in_seconds: Option<u64>,
    pub users: Vec<ActiveUserOut>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ScheduleStopInput {
    pub minutes: u8,
}

async fn plan_out(cx: &Ctx) -> Result<StopPlanOut, AppError> {
    let names: HashMap<String, String> = read_registry(&cx.state.data_dir)
        .into_iter()
        .map(|e| (e.code, e.name))
        .collect();
    let mut users = Vec::new();
    for (code, db) in cx.state.open_dbs().await {
        let data = names.get(&code).cloned().unwrap_or_else(|| code.clone());
        for u in db.active_users(15, &cx.token).await? {
            users.push(ActiveUserOut {
                name: u.name,
                data: data.clone(),
                idle_minutes: u.idle_minutes,
            });
        }
    }
    users.sort_by(|a, b| (&a.data, &a.name).cmp(&(&b.data, &b.name)));
    Ok(StopPlanOut {
        stop_in_seconds: cx.state.stop_in_seconds(),
        users,
    })
}

pub(crate) async fn stop_plan(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<StopPlanOut>> {
    Ok(Json(plan_out(&cx).await?))
}

pub(crate) async fn schedule_stop(
    axum::Extension(cx): axum::Extension<Ctx>,
    ApiJson(b): ApiJson<ScheduleStopInput>,
) -> ApiResult<Json<StopPlanOut>> {
    if !(1..=30).contains(&b.minutes) {
        return Err(AppError::bad_request("invalid_input", "Báo trước từ 1 đến 30 phút.").into());
    }
    cx.state
        .schedule_stop(std::time::Duration::from_secs(u64::from(b.minutes) * 60));
    tracing::info!("stop scheduled in {} minutes", b.minutes);
    Ok(Json(plan_out(&cx).await?))
}

pub(crate) async fn cancel_stop(
    axum::Extension(cx): axum::Extension<Ctx>,
) -> ApiResult<Json<StopPlanOut>> {
    cx.state.cancel_stop();
    tracing::info!("scheduled stop cancelled");
    Ok(Json(plan_out(&cx).await?))
}

pub(crate) trait Reviewed {
    fn review_slot(&mut self) -> &mut String;
}

macro_rules! reviewed {
    ($($t:ty => $f:ident),* $(,)?) => {
        $( impl Reviewed for $t { fn review_slot(&mut self) -> &mut String { &mut self.$f } } )*
    };
}
reviewed! {
    vab_reports::tndn03::Tndn03Form => review,
    vab_reports::gtgt01::Gtgt01Form => review,
    vab_reports::kk05::Kk05Form => review,
    vab_reports::qtt05::QttForm => review,
    vab_reports::vat::S61Book => review_status,
    vab_reports::vat::VatSummary => review,
    vab_reports::notes::NotesForm => review,
    vab_reports::notes_text::NoteTextForm => review,
    vab_reports::notes_interim::InterimNotesForm => review,
    vab_reports::statements::StatementResult => review_status,
}

pub(crate) async fn reviewed<T: Reviewed>(
    cx: &Ctx,
    code: &str,
    mut form: T,
) -> Result<T, AppError> {
    let draft = form.review_slot().clone();
    *form.review_slot() = cx
        .db
        .review()
        .review_text(&cx.session.actor, code, &draft)
        .await?;
    Ok(form)
}
