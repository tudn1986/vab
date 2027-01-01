use super::*;

pub(super) async fn own_preview(cx: &Ctx, id: i64) -> Result<AiPreviewRow, AppError> {
    let p = cx.db.ai_preview(id).await?;
    if p.user_id != cx.session.actor.user_id {
        return Err(AppError::not_found("bản xem trước"));
    }
    Ok(p)
}

#[derive(Serialize)]
pub struct DraftsOut {
    pub drafts: Vec<AiDraftRow>,
    pub errors: Vec<String>,
}

pub(super) fn label_of(t: &str, date: &str, memo: &str) -> String {
    format!("{t} {date}: {}", memo.chars().take(80).collect::<String>())
}

pub(super) async fn voucher_drafts(
    cx: &Ctx,
    row: &AiPreviewRow,
    p: &Preview,
    eff: &Actor,
    masker: Masker,
) -> Result<DraftsOut, AppError> {
    let mut host = DbHost::new(cx.db.clone(), eff.clone(), masker);
    for v in &p.vouchers {
        let bad: Vec<String> = host
            .check_voucher(v, &p.file_sha)
            .await
            .into_iter()
            .filter(|c| c.blocking && !c.ok)
            .map(|c| c.note)
            .collect();
        if !bad.is_empty() {
            return Err(conflict(
                "ai_preview_blocked",
                format!("Chưa tạo nháp được: {}", bad.join("; ")),
            ));
        }
    }
    if !cx.db.ai_preview_claim(row.id, "drafted").await? {
        return Err(conflict(
            "ai_preview_used",
            "Bản xem trước này đã tạo nháp hoặc đã bỏ.",
        ));
    }
    let mut out = DraftsOut {
        drafts: vec![],
        errors: vec![],
    };
    for v in &p.vouchers {
        let day = parse_date(&v.date).map_err(AppError::from)?;
        let mut lines = Vec::new();
        for l in &v.lines {
            lines.push(VoucherLineInput {
                debit_code: Some(l.debit.clone()),
                credit_code: Some(l.credit.clone()),
                amount: Some(l.amount),
                debit_object: host
                    .object_by(&l.debit_object)
                    .await
                    .map_err(|e| AppError::bad_request("ai_object", e))?,
                credit_object: host
                    .object_by(&l.credit_object)
                    .await
                    .map_err(|e| AppError::bad_request("ai_object", e))?,
                memo: l.memo.clone(),
                ..Default::default()
            });
        }
        let input = VoucherInput {
            memo: v.memo.clone(),
            object_id: host
                .object_by(&v.object)
                .await
                .map_err(|e| AppError::bad_request("ai_object", e))?,
            ..VoucherInput::new(v.voucher_type.clone(), day, day, lines)
        };
        match cx.db.save_voucher(eff, None, &input, None).await {
            Ok(view) => {
                let d = AiDraftNew {
                    kind: "voucher".into(),
                    voucher_id: Some(view.voucher.id),
                    einvoice_id: None,
                    label: label_of(&v.voucher_type, &v.date, &v.memo),
                    amount: v.total,
                    file_sha: p.file_sha.first().cloned().unwrap_or_default(),
                    skill: p.skill.clone(),
                };
                cx.db
                    .ai_draft_add(row, &cx.session.actor.user_id, &d)
                    .await?;
            }
            Err(e) => out.errors.push(format!(
                "{}: {}",
                label_of(&v.voucher_type, &v.date, &v.memo),
                e.message_vi
            )),
        }
    }
    if out.errors.len() == p.vouchers.len() {
        cx.db.ai_preview_reopen(row.id).await?;
    }
    Ok(out)
}

pub(super) async fn invoice_drafts(
    cx: &Ctx,
    row: &AiPreviewRow,
    p: &Preview,
    eff: &Actor,
) -> Result<DraftsOut, AppError> {
    if !eff.has(Function::Trade, Action::CREATE) {
        return Err(AppError::forbidden());
    }
    if !cx.db.ai_preview_claim(row.id, "drafted").await? {
        return Err(conflict(
            "ai_preview_used",
            "Bản xem trước này đã tạo nháp hoặc đã bỏ.",
        ));
    }
    let files = cx.db.ai_files_of(row.conversation_id).await?;
    let mut out = DraftsOut {
        drafts: vec![],
        errors: vec![],
    };
    for inv in &p.invoices {
        let label = format!(
            "HĐ {} {}-{}",
            if inv.direction == "purchase" {
                "mua"
            } else {
                "bán"
            },
            inv.series,
            inv.number
        );
        let r: Result<(), AppError> = async {
            let meta = files
                .iter()
                .find(|f| f.sha256 == inv.file_sha256)
                .ok_or_else(|| AppError::not_found("tệp hóa đơn"))?;
            let data = cx.db.ai_file(meta.id).await?.data;
            let parts = crate::gdt::xmls_of_package(&data)?;
            let (_, xml) = parts
                .into_iter()
                .find(|(n, _)| *n == inv.part)
                .ok_or_else(|| AppError::not_found("hóa đơn trong gói"))?;
            let e = einvoice::parse(&xml)?;
            let purchase = inv.direction == "purchase";
            let up = EinvUpsert {
                direction: inv.direction.clone(),
                source: "xml".into(),
                portal: "standard".into(),
                seller_tax_code: e.seller_tax_code.clone(),
                form_no: e.form_no.clone(),
                series: e.series.clone(),
                number: e.number.clone(),
                issue_date: e.date.clone().unwrap_or_default(),
                party_name: if purchase {
                    e.seller_name.clone()
                } else {
                    e.buyer_name.clone()
                },
                party_tax_code: if purchase {
                    e.seller_tax_code.clone()
                } else {
                    e.buyer_tax_code.clone()
                },
                net: e.total_net,
                vat: e.total_vat,
                gross: e.total_gross,
                gdt_status: String::new(),
                xml: Some(xml),
                detail_json: None,
                ..Default::default()
            };
            let ids = cx.db.einv_upsert_many(std::slice::from_ref(&up)).await?;
            let d = AiDraftNew {
                kind: "invoice".into(),
                voucher_id: None,
                einvoice_id: ids.first().map(|x| x.0),
                label: label.clone(),
                amount: inv.gross.unwrap_or(0),
                file_sha: inv.file_sha256.clone(),
                skill: p.skill.clone(),
            };
            cx.db
                .ai_draft_add(row, &cx.session.actor.user_id, &d)
                .await?;
            Ok(())
        }
        .await;
        if let Err(e) = r {
            out.errors.push(format!("{label}: {}", e.message_vi));
        }
    }
    if out.errors.len() == p.invoices.len() {
        cx.db.ai_preview_reopen(row.id).await?;
    }
    Ok(out)
}

pub(crate) async fn draft_preview(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<DraftsOut>> {
    let row = own_preview(&cx, id).await?;
    if row.status != "open" {
        return Err(conflict(
            "ai_preview_used",
            "Bản xem trước này đã tạo nháp hoặc đã bỏ.",
        )
        .into());
    }
    let p: Preview = serde_json::from_value(row.payload.clone()).map_err(AppError::internal)?;
    if p.preview_only {
        return Err(conflict(
            "ai_skill_testing",
            "Kỹ năng đang Chạy thử: chỉ xem trước, chưa tạo nháp được.",
        )
        .into());
    }
    if p.blocked() {
        return Err(conflict(
            "ai_preview_blocked",
            "Bản xem trước còn kiểm tra chặn chưa đạt.",
        )
        .into());
    }
    let setting = ai_secret::setting(&cx).await?;
    if !setting.enabled {
        return Err(conflict("ai_disabled", "Trợ lý AI đang tắt trong dữ liệu này.").into());
    }
    let eff = effective(&cx.session.actor, &setting);
    let masker = Masker::new(setting.mask_pii, vec![]);
    let mut out = if p.kind == "invoice" {
        invoice_drafts(&cx, &row, &p, &eff).await?
    } else {
        voucher_drafts(&cx, &row, &p, &eff, masker).await?
    };
    out.drafts = cx
        .db
        .ai_drafts(500)
        .await?
        .into_iter()
        .filter(|d| d.preview_id == row.id)
        .collect();
    Ok(Json(out))
}

pub(crate) async fn discard_preview(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OkOut>> {
    let row = own_preview(&cx, id).await?;
    if !cx.db.ai_preview_claim(row.id, "discarded").await? {
        return Err(conflict(
            "ai_preview_used",
            "Bản xem trước này đã tạo nháp hoặc đã bỏ.",
        )
        .into());
    }
    Ok(Json(OkOut { ok: true }))
}

pub(super) fn draft_visible(a: &Actor, d: &AiDraftRow) -> bool {
    if d.username == a.username {
        return true;
    }
    let f = if d.voucher_type.is_empty() {
        Function::Purchase
    } else {
        match vab_domain::VoucherType::new(&d.voucher_type) {
            Ok(t) => Function::for_voucher_type(&t),
            Err(_) => return false,
        }
    };
    a.has(f, Action::USE)
}

pub(crate) async fn list_drafts(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<AiDraftRow>>> {
    let limit = q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(500);
    let a = &cx.session.actor;
    Ok(Json(
        cx.db
            .ai_drafts(limit)
            .await?
            .into_iter()
            .filter(|d| draft_visible(a, d))
            .collect(),
    ))
}

#[derive(Serialize)]
pub struct BacklinkOut {
    pub draft: Option<AiDraftRow>,
}

pub(crate) async fn voucher_backlink(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<BacklinkOut>> {
    let vid: vab_domain::VoucherId = crate::handlers_core::id(&id)?;
    let draft = cx
        .db
        .ai_draft_of_voucher(&vid)
        .await?
        .filter(|d| draft_visible(&cx.session.actor, d));
    Ok(Json(BacklinkOut { draft }))
}
