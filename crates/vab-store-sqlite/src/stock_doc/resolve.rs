use super::*;

const LOSS: &str = "1381";
const GAIN: &str = "3381";

pub(super) async fn resolutions(
    c: &mut SqliteConnection,
    count: i64,
) -> Result<Vec<CountResolutionView>, AppError> {
    let rows = sqlx::query(
        "SELECT x.id, x.doc_date, x.decision, x.loss_amount, x.gain_amount, x.voucher_id, v.voucher_no FROM stock_count_resolution x \
         JOIN voucher v ON v.id = x.voucher_id WHERE x.count_id = ?1 ORDER BY x.id",
    )
    .bind(count)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(CountResolutionView {
                id: col(r, "id")?,
                date: col(r, "doc_date")?,
                decision: col(r, "decision")?,
                loss_amount: col(r, "loss_amount")?,
                gain_amount: col(r, "gain_amount")?,
                voucher_id: get_voucher_id(r, "voucher_id")?.to_string(),
                voucher_no: col(r, "voucher_no")?,
            })
        })
        .collect()
}

impl Db {
    pub(crate) async fn stock_count_resolve(
        &self,
        actor: &Actor,
        id: i64,
        input: &CountResolutionInput,
    ) -> Result<StockCountView, AppError> {
        let decision = text(&input.decision, "Số quyết định", 200)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = count_view(c, id).await?;
            if v.status != "processed" {
                return Err(AppError::conflict(
                    "count_not_processed",
                    format!("Biên bản {} chưa xử lý chênh lệch vào sổ kho.", v.doc_no),
                ));
            }
            if input.date < s2d(&v.date)? {
                return Err(bad("Ngày xử lý không được trước ngày kiểm kê."));
            }
            let (mut loss, mut gain) = (0i64, 0i64);
            let mut lines = Vec::with_capacity(input.lines.len());
            for (i, l) in input.lines.iter().enumerate() {
                let n = i + 1;
                if l.amount <= 0 {
                    return Err(bad(format!("Dòng {n}: số tiền phải lớn hơn 0.")));
                }
                let mut account = l.account.trim().to_owned();
                if account.is_empty() {
                    let (field, side, other) = if l.side == "loss" {
                        ("debit", crate::pairs::soft::Side::Debit, LOSS)
                    } else {
                        ("credit", crate::pairs::soft::Side::Credit, GAIN)
                    };
                    account = crate::pairs::soft::missing(
                        c,
                        n,
                        field,
                        side,
                        Some(other),
                        "tài khoản xử lý",
                    )
                    .await?;
                }
                let object = object_by_code(c, l.object_code.as_deref()).await?;
                let what = if l.memo.trim().is_empty() {
                    format!(
                        "Xử lý tài sản {} theo biên bản kiểm kê {}",
                        if l.side == "loss" {
                            "thiếu"
                        } else {
                            "thừa"
                        },
                        v.doc_no
                    )
                } else {
                    text(&l.memo, "Diễn giải", 300)?
                };
                let line = match l.side.as_str() {
                    "loss" => {
                        loss += l.amount;
                        VoucherLineInput {
                            debit_code: Some(account),
                            credit_code: Some(LOSS.into()),
                            debit_object: object,
                            amount: Some(l.amount),
                            memo: what,
                            ..Default::default()
                        }
                    }
                    "gain" => {
                        gain += l.amount;
                        VoucherLineInput {
                            debit_code: Some(GAIN.into()),
                            credit_code: Some(account),
                            credit_object: object,
                            amount: Some(l.amount),
                            memo: what,
                            ..Default::default()
                        }
                    }
                    _ => {
                        return Err(bad(format!(
                            "Dòng {n}: chọn xử lý phần thiếu hay phần thừa."
                        )));
                    }
                };
                lines.push(line);
            }
            if lines.is_empty() {
                return Err(bad("Quyết định xử lý chưa có dòng nào."));
            }
            if loss > 0 && v.loss_uncosted > 0 {
                return Err(AppError::conflict(
                    "issue_uncosted",
                    format!(
                        "Còn {} dòng thiếu chưa tính giá xuất nên chưa biết giá trị thiếu. Hãy chạy Tính giá xuất kho đến ngày {} trước.",
                        v.loss_uncosted, v.date
                    ),
                ));
            }
            for (sum, value, done, what) in [
                (loss, v.loss_value, v.loss_resolved, "thiếu"),
                (gain, v.gain_value, v.gain_resolved, "thừa"),
            ] {
                if sum > value - done {
                    return Err(AppError::conflict(
                        "over_resolved",
                        format!(
                            "Số tiền xử lý phần {what} ({sum}) vượt số còn chờ xử lý ({}).",
                            (value - done).max(0)
                        ),
                    ));
                }
            }
            let memo = if decision.is_empty() {
                format!("Xử lý chênh lệch kiểm kê {}", v.doc_no)
            } else {
                format!("Xử lý chênh lệch kiểm kê {} theo {decision}", v.doc_no)
            };
            let saved = save_in_tx(c, actor, None, &pks(input.date, memo, lines), None).await?;
            let vid = saved.voucher.id;
            if saved.voucher.status != VoucherStatus::Posted {
                act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
            }
            sqlx::query(
                "INSERT INTO stock_count_resolution (count_id, doc_date, decision, loss_amount, gain_amount, voucher_id, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )
            .bind(id)
            .bind(d2s(input.date))
            .bind(&decision)
            .bind(loss)
            .bind(gain)
            .bind(vid.blob())
            .bind(actor.user_id.blob())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "stock_count_resolved",
                &v.doc_no,
                &format!("thiếu {loss}, thừa {gain}"),
            )
            .await?;
            count_view(c, id).await
        })
    }

    pub(crate) async fn stock_count_unresolve(
        &self,
        actor: &Actor,
        id: i64,
        resolution: i64,
        input: &StockDocAction,
    ) -> Result<StockCountView, AppError> {
        let reason = need_reason(&input.reason, "hủy quyết định xử lý kiểm kê")?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let blob: Vec<u8> = sqlx::query_scalar(
                "SELECT voucher_id FROM stock_count_resolution WHERE id = ?1 AND count_id = ?2",
            )
            .bind(resolution)
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("quyết định xử lý kiểm kê"))?;
            let vid = VoucherId::from_uuid(uuid_of(&blob)?);
            act_in_tx(c, actor, vid, WorkflowAction::Cancel, &reason, None).await?;
            sqlx::query("DELETE FROM stock_count_resolution WHERE id = ?1")
                .bind(resolution)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let v = count_view(c, id).await?;
            audit::append(
                c,
                &actor.username,
                "stock_count_unresolved",
                &v.doc_no,
                &reason,
            )
            .await?;
            Ok::<StockCountView, AppError>(v)
        })
    }
}
