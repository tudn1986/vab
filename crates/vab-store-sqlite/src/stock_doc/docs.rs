use super::links::{self, Src};
use super::*;

fn rule_of(kind: &str) -> &'static str {
    match kind {
        "receipt" => "NK",
        "issue" => "XK",
        _ => "CK",
    }
}

async fn check_input(
    c: &mut SqliteConnection,
    input: &StockDocInput,
) -> Result<StockDocInput, AppError> {
    if !matches!(input.kind.as_str(), "receipt" | "issue" | "transfer") {
        return Err(bad("Loại phiếu phải là nhập, xuất hoặc chuyển kho."));
    }
    if input.lines.is_empty() {
        return Err(bad("Phiếu chưa có dòng hàng nào."));
    }
    if input.lines.len() > 300 {
        return Err(bad("Một phiếu có tối đa 300 dòng hàng."));
    }
    let r = reasons(c)
        .await?
        .into_iter()
        .find(|r| r.code == input.reason.trim())
        .ok_or_else(|| bad("Chọn loại nghiệp vụ của phiếu."))?;
    if r.kind != input.kind {
        return Err(bad(format!(
            "Loại nghiệp vụ \"{}\" không dùng cho phiếu này.",
            r.name
        )));
    }
    warehouse_by_code(c, &input.warehouse).await?;
    if input.kind == "transfer" {
        let to = some(input.to_warehouse.as_deref()).unwrap_or_default();
        if to.is_empty() || to == input.warehouse.trim() {
            return Err(bad("Chọn kho nhận khác kho xuất."));
        }
        warehouse_by_code(c, to).await?;
    }
    transit::check_final(c, input).await?;
    object_by_code(c, input.object_code.as_deref()).await?;
    opt_date(input.ref_date.as_deref(), "Ngày chứng từ gốc")?;
    let mut out = input.clone();
    out.reason = r.code;
    out.doc_no = None;
    out.version = None;
    out.person = text(&input.person, "Người giao, nhận", 150)?;
    out.department = text(&input.department, "Bộ phận, địa chỉ", 300)?;
    out.memo = text(&input.memo, "Diễn giải", 500)?;
    out.ref_no = text(&input.ref_no, "Số chứng từ gốc", 100)?;
    out.attachments = text(&input.attachments, "Chứng từ kèm theo", 100)?;
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        parse_qty(&l.qty).map_err(|mut e| {
            e.message_vi = format!("Dòng {n}: {}", e.message_vi);
            e
        })?;
        if item_by_code(c, &l.item).await.is_err() {
            return Err(bad(match any_item_by_code(c, &l.item).await {
                Ok(it) => format!(
                    "Dòng {n}: mặt hàng {} đã ngừng theo dõi. Nếu còn hàng cần nhập, xuất thì cho theo dõi lại ở danh mục Vật tư, hàng hóa.",
                    it.code
                ),
                Err(_) => format!("Dòng {n}: mặt hàng {} không có trong danh mục.", l.item),
            }));
        }
        text(&l.memo, "Diễn giải dòng", 300)?;
        text(&l.lot_no, "Số lô", 60)?;
        opt_date(l.expiry.as_deref(), "Hạn dùng")?;
    }
    Ok(out)
}

async fn store(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: Option<i64>,
    no: &str,
    input: &StockDocInput,
    request_id: Option<&str>,
) -> Result<i64, AppError> {
    let (wh, _) = warehouse_by_code(c, &input.warehouse).await?;
    let to = match some(input.to_warehouse.as_deref()).filter(|_| input.kind == "transfer") {
        Some(t) => Some(warehouse_by_code(c, t).await?.0),
        None => None,
    };
    let last = match some(input.final_warehouse.as_deref()) {
        Some(t) => Some(warehouse_by_code(c, t).await?.0),
        None => None,
    };
    let object = object_by_code(c, input.object_code.as_deref())
        .await?
        .map(|o| o.blob());
    let json = serde_json::to_string(input).map_err(AppError::internal)?;
    let at = t2s(now());
    if let Some(id) = id {
        sqlx::query(
            "UPDATE stock_doc SET doc_no = ?2, doc_date = ?3, reason = ?4, warehouse_id = ?5, to_warehouse_id = ?6, object_id = ?7, \
             person = ?8, memo = ?9, input = ?10, updated_at = ?11, final_warehouse_id = ?12, version = version + 1 WHERE id = ?1",
        )
        .bind(id)
        .bind(no)
        .bind(d2s(input.date))
        .bind(&input.reason)
        .bind(&wh)
        .bind(to)
        .bind(object)
        .bind(&input.person)
        .bind(&input.memo)
        .bind(json)
        .bind(at)
        .bind(last)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        return Ok(id);
    }
    let r = sqlx::query(
        "INSERT INTO stock_doc (kind, doc_no, doc_date, status, reason, warehouse_id, to_warehouse_id, object_id, person, memo, input, \
         request_id, created_by, created_at, updated_at, final_warehouse_id) VALUES (?1,?2,?3,'draft',?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,?14)",
    )
    .bind(&input.kind)
    .bind(no)
    .bind(d2s(input.date))
    .bind(&input.reason)
    .bind(&wh)
    .bind(to)
    .bind(object)
    .bind(&input.person)
    .bind(&input.memo)
    .bind(json)
    .bind(request_id)
    .bind(actor.user_id.blob())
    .bind(at)
    .bind(last)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(r.last_insert_rowid())
}

async fn log(
    c: &mut SqliteConnection,
    actor: &Actor,
    what: &'static str,
    no: &str,
    detail: &str,
) -> Result<(), AppError> {
    audit::append(c, &actor.username, what, no, detail).await?;
    Ok(())
}

async fn with_issued(c: &mut SqliteConnection, h: &Head, e: AppError) -> AppError {
    if h.kind != "receipt" || e.code != "would_go_negative" {
        return e;
    }
    match links::issued_nos(c, &Src::Slip(h.id)).await {
        Ok(nos) if !nos.is_empty() => AppError::conflict(
            "would_go_negative",
            format!("{} Phiếu xuất liên kết cần xem: {nos}.", e.message_vi),
        ),
        _ => e,
    }
}

pub(super) async fn create_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockDocInput,
    key: Option<&str>,
) -> Result<i64, AppError> {
    let clean = check_input(c, input).await?;
    let linked = links::resolve(c, &clean).await?;
    let rule = rule_of(&clean.kind);
    let no = match some(input.doc_no.as_deref()) {
        Some(n) => typed_no(c, rule, n, None).await?,
        None => next_no(c, rule, clean.date).await?,
    };
    let id = store(c, actor, None, &no, &clean, key).await?;
    links::save(c, id, &linked).await?;
    if input.post {
        let h = head(c, id).await?;
        apply(c, actor, &h, &[]).await?;
    }
    log(
        c,
        actor,
        if input.post {
            "stock_slip_posted"
        } else {
            "stock_slip_drafted"
        },
        &no,
        &clean.reason,
    )
    .await?;
    Ok(id)
}

impl Db {
    pub(crate) async fn stock_doc_create(
        &self,
        actor: &Actor,
        input: &StockDocInput,
        request_id: Option<&str>,
    ) -> Result<StockDocView, AppError> {
        let key = some(request_id);
        if key.is_some_and(|k| k.chars().count() > 100) {
            return Err(bad("Khóa chống gửi trùng dài tối đa 100 ký tự."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(k) = key {
                let again: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM stock_doc WHERE created_by = ?1 AND request_id = ?2",
                )
                .bind(actor.user_id.blob())
                .bind(k)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
                if let Some(id) = again {
                    return doc_view(c, &format!("d{id}")).await;
                }
            }
            transit::ensure_typed_reason(input)?;
            let id = create_in_tx(c, actor, input, key).await?;
            doc_view(c, &format!("d{id}")).await
        })
    }

    pub(crate) async fn stock_doc_update_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &StockDocInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        self.undo_right(id).await
    }

    pub(crate) async fn stock_doc_cancel_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &StockDocAction,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        self.undo_right(id).await
    }

    async fn undo_right(&self, id: i64) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM stock_doc WHERE id = ?1")
                .bind(id)
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?;
        Ok(if status.as_deref() == Some("posted") {
            vec![(Function::Stock, Action::UNPOST)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn stock_doc_update(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockDocInput,
    ) -> Result<StockDocView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = head(c, id).await?;
            if old.status == "cancelled" {
                return Err(AppError::conflict(
                    "slip_cancelled",
                    format!(
                        "Phiếu {} đã hủy, không sửa được. Nhân bản thành phiếu mới nếu cần.",
                        old.doc_no
                    ),
                ));
            }
            if input.version.is_some_and(|v| v != old.version) {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Phiếu đã được người khác sửa. Hãy tải lại.",
                ));
            }
            transit::ensure_free(c, id, "sửa").await?;
            transit::ensure_typed_reason(input)?;
            if input.kind != old.kind {
                return Err(bad("Không đổi được loại phiếu."));
            }
            let clean = check_input(c, input).await?;
            let linked = links::resolve(c, &clean).await?;
            let rule = rule_of(&old.kind);
            let no = match some(input.doc_no.as_deref()) {
                Some(n) => typed_no(c, rule, n, Some(id)).await?,
                None => old.doc_no.clone(),
            };
            let mut pools = Vec::new();
            let mut ords = Vec::new();
            if old.status == "posted" {
                pools = pools_of(c, id).await?;
                ords = unapply(c, actor, &old, "Sửa phiếu kho", true).await?;
            }
            store(c, actor, Some(id), &no, &clean, None).await?;
            links::save(c, id, &linked).await?;
            if input.post {
                let h = head(c, id).await?;
                let keep: &[i64] = if old.date == clean.date { &ords } else { &[] };
                apply(c, actor, &h, keep).await?;
                pools.extend(pools_of(c, id).await?);
            }
            let mut notes = Vec::new();
            if old.kind == "receipt" && old.status == "posted" {
                ensure_after_edit(c, &Src::Slip(id), &pools).await?;
                notes = relink(c, &Src::Slip(id)).await?;
                notes.extend(over_notes(c, &Src::Slip(id)).await?);
            } else {
                ensure_none_negative(c, &pools).await?;
            }
            log(c, actor, "stock_slip_updated", &no, &clean.reason).await?;
            let mut v = doc_view(c, &format!("d{id}")).await?;
            v.link_notes = notes;
            Ok(v)
        })
    }

    pub(crate) async fn stock_doc_post(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<StockDocView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = head(c, id).await?;
            if h.status != "draft" {
                return Err(AppError::conflict(
                    "slip_not_draft",
                    format!("Phiếu {} không ở trạng thái nháp.", h.doc_no),
                ));
            }
            check_input(c, &h.input).await?;
            links::resolve(c, &h.input).await?;
            apply(c, actor, &h, &[]).await?;
            sqlx::query(
                "UPDATE stock_doc SET version = version + 1, updated_at = ?2 WHERE id = ?1",
            )
            .bind(id)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            log(c, actor, "stock_slip_posted", &h.doc_no, &h.input.reason).await?;
            doc_view(c, &format!("d{id}")).await
        })
    }

    pub(crate) async fn stock_doc_unpost(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockDocAction,
    ) -> Result<StockDocView, AppError> {
        let reason = need_reason(&input.reason, "bỏ ghi phiếu kho")?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = head(c, id).await?;
            if h.status != "posted" {
                return Err(AppError::conflict(
                    "slip_not_posted",
                    format!("Phiếu {} chưa ghi sổ kho.", h.doc_no),
                ));
            }
            transit::ensure_free(c, id, "bỏ ghi").await?;
            if let Err(e) = unapply(c, actor, &h, &reason, false).await {
                return Err(with_issued(c, &h, e).await);
            }
            if h.kind == "receipt" {
                links::drop_links_to(c, &Src::Slip(id)).await?;
            }
            sqlx::query(
                "UPDATE stock_doc SET version = version + 1, updated_at = ?2 WHERE id = ?1",
            )
            .bind(id)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            log(c, actor, "stock_slip_unposted", &h.doc_no, &reason).await?;
            doc_view(c, &format!("d{id}")).await
        })
    }

    pub(crate) async fn stock_doc_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockDocAction,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = head(c, id).await?;
            if h.status == "cancelled" {
                return Err(AppError::conflict(
                    "slip_cancelled",
                    format!("Phiếu {} đã hủy.", h.doc_no),
                ));
            }
            transit::ensure_not_received(c, id, "hủy").await?;
            let reason = if h.status == "posted" {
                let r = need_reason(&input.reason, "hủy phiếu kho")?;
                if let Err(e) = unapply(c, actor, &h, &r, false).await {
                    return Err(with_issued(c, &h, e).await);
                }
                if h.kind == "receipt" {
                    links::drop_links_to(c, &Src::Slip(id)).await?;
                }
                r
            } else {
                text(&input.reason, "Lý do", 500)?
            };
            sqlx::query(
                "UPDATE stock_doc SET status = 'cancelled', cancelled_at = ?2, cancel_reason = ?3, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(t2s(now()))
            .bind(&reason)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            log(c, actor, "stock_slip_cancelled", &h.doc_no, &reason).await
        })
    }

    pub(crate) async fn stock_doc_reorder(
        &self,
        actor: &Actor,
        input: &StockOrderInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            open_period(c, input.date).await?;
            let rows = load_lines(c, &LineFilter::day(input.date)).await?;
            let mut groups: BTreeMap<String, Vec<i64>> = BTreeMap::new();
            let mut all: Vec<i64> = Vec::new();
            let mut pools: Vec<(Vec<u8>, Vec<u8>, String)> = Vec::new();
            for l in &rows {
                let mut ids = vec![l.id];
                ids.extend(l.pair);
                for id in &ids {
                    let (item, wh, _) = pair_of(c, *id).await?;
                    let m = move_by_id(c, *id).await?;
                    pools.push((item, wh, m.inventory_account));
                    let o: i64 = sqlx::query_scalar(
                        "SELECT COALESCE(ord, id) FROM stock_move WHERE id = ?1",
                    )
                    .bind(id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
                    all.push(o);
                }
                groups.entry(l.key()).or_default().extend(ids);
            }
            let mut seen = std::collections::BTreeSet::new();
            for k in &input.keys {
                if !groups.contains_key(k) || !seen.insert(k.clone()) {
                    return Err(AppError::conflict(
                        "order_changed",
                        "Danh sách phiếu của ngày này vừa thay đổi. Hãy tải lại rồi sắp lại.",
                    ));
                }
            }
            if seen.len() != groups.len() {
                return Err(AppError::conflict(
                    "order_changed",
                    "Danh sách phiếu của ngày này vừa thay đổi. Hãy tải lại rồi sắp lại.",
                ));
            }
            pools.sort();
            pools.dedup();
            for (item, wh, account) in &pools {
                let costed: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND inventory_account = ?3 \
                     AND kind IN ('issue','transfer_out') AND amount IS NOT NULL AND transit_of IS NULL AND move_date >= ?4",
                )
                .bind(item)
                .bind(wh)
                .bind(account)
                .bind(d2s(input.date))
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
                if costed > 0 {
                    return Err(AppError::conflict(
                        "issue_costed",
                        format!(
                            "Từ ngày {} đã có phiếu xuất tính giá. Hãy bỏ tính giá từ ngày này, sắp thứ tự rồi tính lại.",
                            d2s(input.date)
                        ),
                    ));
                }
            }
            all.sort_unstable();
            let mut next = all.into_iter();
            for k in &input.keys {
                for id in &groups[k] {
                    update_move(c, *id, MoveChange::Order(next.next())).await?;
                }
            }
            for (item, wh, account) in &pools {
                if goes_negative(c, item, wh, account, None).await? {
                    return Err(AppError::conflict(
                        "would_go_negative",
                        "Thứ tự này làm một phiếu xuất lấy hàng trước khi nhập. Hãy xếp phiếu nhập lên trước.",
                    ));
                }
            }
            log(
                c,
                actor,
                "stock_slips_reordered",
                &d2s(input.date),
                &input.keys.len().to_string(),
            )
            .await
        })
    }
}
