use super::{Cx, Q};
use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use serde::Serialize;
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::notetext::{InterimNoteTextCopy, InterimNoteTextSave, NoteTextCopy, NoteTextSave};
use vab_domain::dates::parse_date;

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct NoteTextCopied {
    #[serde(flatten)]
    form: vab_reports::notes_text::NoteTextForm,
    copied: usize,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct InterimNotesCopied {
    #[serde(flatten)]
    form: vab_reports::notes_interim::InterimNotesForm,
    copied: usize,
}

pub(crate) async fn notes_b09(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::notes::NotesForm>> {
    let f = vab_reports::notes::build(
        &super::ledger_of(&cx).await?,
        date_q(&q, "from")?,
        date_q(&q, "to")?,
    )
    .await?;
    Ok(Json(
        crate::handlers_core::reviewed(&cx, vab_reports::review::NOTES_B09, f).await?,
    ))
}

pub(crate) async fn interim_form(
    cx: &Ctx,
    from: time::Date,
    to: time::Date,
) -> Result<vab_reports::notes_interim::InterimNotesForm, AppError> {
    let actor = &cx.session.actor;
    let snap = cx.db.note_snapshot(actor, to).await?;
    vab_reports::notes_interim::build(&snap, actor, from, to).await
}

fn year_q(q: &HashMap<String, String>) -> Result<i32, AppError> {
    q.get("year")
        .and_then(|y| y.trim().parse::<i32>().ok())
        .ok_or_else(|| {
            AppError::bad_request("invalid_input", "Thiếu hoặc sai năm của thuyết minh.")
        })
}

pub(crate) async fn note_text_form(
    cx: &Ctx,
    year: i32,
) -> Result<vab_reports::notes_text::NoteTextForm, AppError> {
    let actor = &cx.session.actor;
    let facts = cx.db.notetext().note_facts(actor).await?;
    let saved = cx.db.notetext().list_note_texts(actor, year).await?;
    crate::handlers_core::reviewed(
        cx,
        vab_reports::review::NOTES_TEXT_B09,
        vab_reports::notes_text::build(year, &facts, &saved),
    )
    .await
}

pub(crate) async fn notes_text(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::notes_text::NoteTextForm>> {
    Ok(Json(note_text_form(&cx, year_q(&q)?).await?))
}

pub(crate) async fn notes_text_save(
    axum::Extension(cx): Cx,
    Path(section): Path<String>,
    ApiJson(b): ApiJson<NoteTextSave>,
) -> ApiResult<Json<vab_reports::notes_text::NoteTextForm>> {
    if !vab_reports::notes_text::is_item(&section) {
        return Err(AppError::bad_request(
            "invalid_input",
            format!("Mục {section} không có trong bộ khung thuyết minh."),
        )
        .into());
    }
    cx.db
        .notetext()
        .save_note_text(&cx.session.actor, b.year, &section, &b.body)
        .await?;
    Ok(Json(note_text_form(&cx, b.year).await?))
}

pub(crate) async fn notes_text_copy(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<NoteTextCopy>,
) -> ApiResult<Json<NoteTextCopied>> {
    let n = cx
        .db
        .notetext()
        .copy_note_texts(&cx.session.actor, b.from_year, b.year, b.overwrite)
        .await?;
    Ok(Json(NoteTextCopied {
        form: note_text_form(&cx, b.year).await?,
        copied: n,
    }))
}

pub(crate) async fn notes_b09a(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::notes_interim::InterimNotesForm>> {
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    let f = crate::handlers_core::reviewed(
        &cx,
        vab_reports::review::NOTES_B09A,
        interim_form(&cx, from, to).await?,
    )
    .await?;
    Ok(Json(f))
}

pub(crate) async fn notes_b09a_save(
    axum::Extension(cx): Cx,
    Path(section): Path<String>,
    ApiJson(b): ApiJson<InterimNoteTextSave>,
) -> ApiResult<Json<vab_reports::notes_interim::InterimNotesForm>> {
    if !vab_reports::notes_interim::is_item(&section) {
        return Err(AppError::bad_request(
            "invalid_input",
            format!("Mục {section} không có trong bộ khung thuyết minh chọn lọc B 09a-DN."),
        )
        .into());
    }
    let to = parse_date(&b.to).map_err(AppError::from)?;
    let year_start =
        vab_reports::statements::fiscal_year_start(&super::ledger_of(&cx).await?, to).await?;
    let from = match b.from.trim() {
        "" => year_start,
        f => parse_date(f).map_err(AppError::from)?,
    };
    vab_reports::notes_interim::check_period(&super::ledger_of(&cx).await?, from, to).await?;
    cx.db
        .notetext()
        .save_interim_note_text(
            &cx.session.actor,
            &vab_domain::dates::format_date(to),
            &section,
            &b.body,
        )
        .await?;
    let f = crate::handlers_core::reviewed(
        &cx,
        vab_reports::review::NOTES_B09A,
        interim_form(&cx, from, to).await?,
    )
    .await?;
    Ok(Json(f))
}

pub(crate) async fn notes_b09a_copy(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<InterimNoteTextCopy>,
) -> ApiResult<Json<InterimNotesCopied>> {
    let to = parse_date(&b.to).map_err(AppError::from)?;
    let from_to = parse_date(&b.from_to).map_err(AppError::from)?;
    let year_start =
        vab_reports::statements::fiscal_year_start(&super::ledger_of(&cx).await?, to).await?;
    let from = match b.from.trim() {
        "" => year_start,
        f => parse_date(f).map_err(AppError::from)?,
    };
    vab_reports::notes_interim::check_period(&super::ledger_of(&cx).await?, from, to).await?;
    let n = cx
        .db
        .notetext()
        .copy_interim_note_texts(
            &cx.session.actor,
            &vab_domain::dates::format_date(from_to),
            &vab_domain::dates::format_date(to),
            b.overwrite,
        )
        .await?;
    let f = crate::handlers_core::reviewed(
        &cx,
        vab_reports::review::NOTES_B09A,
        interim_form(&cx, from, to).await?,
    )
    .await?;
    Ok(Json(InterimNotesCopied { form: f, copied: n }))
}
