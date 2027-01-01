use super::*;

type IncRow = (Vec<u8>, String, String, String, i64, String, Option<String>);

pub(super) async fn increase_of(
    r: &mut SqliteConnection,
    id: i64,
) -> Result<Option<AssetIncrease>, AppError> {
    let row: Option<IncRow> = sqlx::query_as(
        "SELECT x.voucher_id, x.date, x.source_account, x.object_code, x.amount, x.created_by, v.voucher_no \
         FROM asset_increase x LEFT JOIN voucher v ON v.id = x.voucher_id WHERE x.asset_id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *r)
    .await
    .map_err(db)?;
    row.map(
        |(vid, date, source_account, object_code, amount, created_by, voucher_no)| {
            Ok(AssetIncrease {
                date,
                source_account,
                object_code,
                amount,
                voucher_id: VoucherId::from_uuid(uuid_of(&vid)?).to_string(),
                voucher_no,
                created_by,
            })
        },
    )
    .transpose()
}

pub(crate) async fn guard_no_increase(
    c: &mut SqliteConnection,
    id: i64,
    edit: Option<&NewAssetInput>,
) -> Result<(), AppError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT amount FROM asset_increase WHERE asset_id = ?1")
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let Some((amount,)) = row else {
        return Ok(());
    };
    match edit {
        None => Err(AppError::conflict(
            "asset_increased",
            "Thẻ đã ghi tăng. Hãy hủy chứng từ ghi tăng trước khi xóa thẻ.",
        )),
        Some(input) => {
            let card = card_by_id(c, id).await?;
            let (cost_account, _) = card_accounts(input, input.kind.trim())?;
            if input.cost != amount || cost_account != card.cost_account {
                Err(AppError::conflict(
                    "asset_increased",
                    "Thẻ đã ghi tăng. Hãy hủy chứng từ ghi tăng trước khi sửa nguyên giá hoặc tài khoản nguyên giá.",
                ))
            } else {
                Ok(())
            }
        }
    }
}

async fn guard_in_use(c: &mut SqliteConnection, id: i64) -> Result<(), AppError> {
    let (runs, ups, vals): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM asset_run WHERE asset_id = ?1), (SELECT COUNT(*) FROM asset_upgrade WHERE asset_id = ?1), \
         (SELECT COUNT(*) FROM asset_revalue WHERE asset_id = ?1)",
    )
    .bind(id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let list: Vec<String> = [
        (runs, "tháng khấu hao, phân bổ"),
        (ups, "lần nâng cấp"),
        (vals, "lần đánh giá lại"),
    ]
    .iter()
    .filter(|x| x.0 > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect();
    if list.is_empty() {
        return Ok(());
    }
    Err(AppError::conflict(
        "asset_in_use",
        format!(
            "Thẻ đã có {}. Hãy hủy các việc đó trước khi hủy ghi tăng.",
            list.join(", ")
        ),
    ))
}

impl Db {
    pub(crate) async fn increase_asset(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssetIncreaseInput,
    ) -> Result<AssetDetail, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_disposed",
                    "Thẻ đã thanh lý, không ghi tăng được.",
                ));
            }
            let done: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM asset_increase WHERE asset_id = ?1")
                    .bind(id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if done > 0 {
                return Err(AppError::conflict(
                    "asset_increased",
                    "Thẻ đã ghi tăng rồi.",
                ));
            }
            if card.segs.len() > 1 {
                return Err(AppError::conflict(
                    "asset_upgraded",
                    "Thẻ đã nâng cấp. Ghi tăng từ thẻ chỉ dùng cho thẻ chưa nâng cấp.",
                ));
            }
            if card.before > 0 {
                return Err(AppError::conflict(
                    "asset_before_books",
                    "Thẻ có hao mòn trước khi mở sổ: nguyên giá đã nằm trong số dư đầu kỳ, không ghi tăng.",
                ));
            }
            if card.cost <= 0 {
                return Err(bad("Nguyên giá phải lớn hơn 0 mới ghi tăng được."));
            }
            let waiting;
            let source = match input.source_account.trim() {
                "" => {
                    let what = "tài khoản ghi Có (nguồn hình thành tài sản)";
                    waiting = crate::pairs::soft::missing(
                        c,
                        0,
                        "credit",
                        crate::pairs::soft::Side::Credit,
                        Some(&card.cost_account),
                        what,
                    )
                    .await?;
                    waiting.as_str()
                }
                s => s,
            };
            if source == card.cost_account {
                return Err(bad(
                    "Tài khoản ghi Có không được trùng tài khoản nguyên giá.",
                ));
            }
            account_ok_soft(
                c,
                0,
                "credit",
                crate::pairs::soft::Side::Credit,
                source,
                "nguồn hình thành tài sản",
                &["asset", "liability", "equity", "revenue"],
            )
            .await?;
            let date = match input.date {
                Some(d) => d,
                None => s2d(&card.in_service)?,
            };
            let credit_object = if input.object_code.trim().is_empty() {
                None
            } else {
                let b: Vec<u8> = sqlx::query_scalar(
                    "SELECT id FROM accounting_object WHERE code = ?1 AND active = 1",
                )
                .bind(input.object_code.trim())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("đối tượng"))?;
                Some(vab_domain::ObjectId::from_uuid(uuid_of(&b)?))
            };
            let what = if card.kind == "fixed" {
                "Ghi tăng TSCĐ"
            } else {
                "Ghi tăng CCDC, chi phí trả trước"
            };
            let memo = if input.memo.trim().is_empty() {
                format!("{what} {} {}", card.code, card.name)
            } else {
                input.memo.trim().to_owned()
            };
            let lines = vec![VoucherLineInput {
                debit_code: Some(card.cost_account.clone()),
                credit_code: Some(source.to_owned()),
                credit_object,
                amount: Some(card.cost),
                memo: memo.clone(),
                ..Default::default()
            }];
            let saved = save_in_tx(c, actor, None, &pks(date, memo, lines), None).await?;
            if saved.voucher.status != VoucherStatus::Posted {
                act_in_tx(
                    c,
                    actor,
                    saved.voucher.id,
                    WorkflowAction::SelfPost,
                    "",
                    None,
                )
                .await?;
            }
            sqlx::query(
                "INSERT INTO asset_increase (asset_id, voucher_id, date, source_account, object_code, amount, \
                 created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )
            .bind(id)
            .bind(id_bytes(saved.voucher.id))
            .bind(d2s(date))
            .bind(source)
            .bind(input.object_code.trim())
            .bind(card.cost)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_increased",
                &card.code,
                &card.cost.to_string(),
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        self.get_asset(actor, id).await
    }

    pub(crate) async fn cancel_asset_increase(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<AssetDetail, AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_disposed",
                    "Thẻ đã thanh lý. Hãy hoàn tác thanh lý trước.",
                ));
            }
            let v: Option<Vec<u8>> =
                sqlx::query_scalar("SELECT voucher_id FROM asset_increase WHERE asset_id = ?1")
                    .bind(id)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let Some(v) = v else {
                return Err(AppError::conflict(
                    "no_increase",
                    "Thẻ chưa ghi tăng từ thẻ.",
                ));
            };
            guard_in_use(c, id).await?;
            act_in_tx(
                c,
                actor,
                VoucherId::from_uuid(uuid_of(&v)?),
                WorkflowAction::Cancel,
                &input.reason,
                input.date,
            )
            .await?;
            sqlx::query("DELETE FROM asset_increase WHERE asset_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_increase_cancelled",
                &card.code,
                &input.reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        self.get_asset(actor, id).await
    }
}
