use super::*;

impl Db {
    pub(crate) async fn post_payroll_run(
        &self,
        actor: &Actor,
        run_id: i64,
    ) -> Result<PayrollRunView, AppError> {
        let input = PayrollPostInput {
            acknowledge_warnings: true,
            ..PayrollPostInput::default()
        };
        self.post_payroll_run_as(actor, run_id, &input).await
    }

    pub(crate) async fn post_payroll_run_as(
        &self,
        actor: &Actor,
        run_id: i64,
        input: &PayrollPostInput,
    ) -> Result<PayrollRunView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            must_be_draft(&run)?;
            refresh_all(c, &run).await?;
            let rows = sqlx::query(crate::sqlsafe::sql(&[
                LINE_SELECT,
                " WHERE l.run_id = ?1 ORDER BY o.code",
            ]))
            .bind(run_id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let mut lines = rows.iter().map(line_of).collect::<Result<Vec<_>, _>>()?;
            if lines.is_empty() {
                return Err(AppError::conflict(
                    "payroll_blocked",
                    "Bảng lương chưa có nhân viên nào.",
                ));
            }
            mark_advances(c, &run, &mut lines).await?;
            let over: Vec<String> = lines
                .iter()
                .filter(|l| l.advance > l.advance_balance)
                .map(|l| {
                    format!(
                        "{} (trừ {}, số dư 141 là {})",
                        l.code, l.advance, l.advance_balance
                    )
                })
                .collect();
            if !over.is_empty() {
                return Err(AppError::conflict(
                    "payroll_blocked",
                    format!(
                        "Tạm ứng trừ vào lương vượt số dư tài khoản 141: {}. Hãy giảm số trừ hoặc ghi nhận khoản tạm ứng trước khi ghi sổ.",
                        over.join("; ")
                    ),
                ));
            }
            let negative: Vec<&str> = lines
                .iter()
                .filter(|l| l.warnings.iter().any(|w| w == "net_negative"))
                .map(|l| l.code.as_str())
                .collect();
            if !negative.is_empty() {
                return Err(AppError::conflict(
                    "payroll_blocked",
                    format!(
                        "Lương thực nhận âm: {}. Hãy sửa khoản thu nhập hoặc khấu trừ trước khi ghi sổ.",
                        negative.join(", ")
                    ),
                ));
            }
            let doubts = review_draft(c, &run, &mut lines).await?;
            if !doubts.is_empty() && !input.acknowledge_warnings {
                return Err(AppError::conflict(
                    "payroll_blocked",
                    format!(
                        "Bảng lương có chỗ cần xem lại: {} Sửa bảng lương, hoặc xác nhận vẫn ghi sổ.",
                        doubts.join(" ")
                    ),
                )
                .with_details(serde_json::json!({ "can_confirm": true, "warnings": doubts })));
            }
            let deductions = deductions_of(c, run_id).await?;
            let mut s = setting(c).await?;
            let mut changed = Vec::new();
            for (given, slot, label) in [
                (&input.acct_direct, &mut s.acct_direct, "direct"),
                (&input.acct_production, &mut s.acct_production, "production"),
                (&input.acct_selling, &mut s.acct_selling, "selling"),
                (&input.acct_admin, &mut s.acct_admin, "admin"),
            ] {
                let a = given.trim();
                if a.is_empty() || a == slot.as_str() {
                    continue;
                }
                crate::cashcount::leaf_account(c, a, &format!("chi phí {}", group_label(label)))
                    .await?;
                if !["15", "24", "62", "64", "63", "81"]
                    .iter()
                    .any(|p| a.starts_with(p))
                {
                    let msg = format!(
                        "TK {a} ít dùng ghi chi phí lương: thường là tài khoản chi phí, 154, 241 hoặc 242."
                    );
                    crate::pairs::soft::class(
                        c,
                        0,
                        "debit",
                        crate::pairs::soft::Side::Debit,
                        a,
                        msg,
                    )
                    .await?;
                }
                changed.push(format!(
                    "Bảng lương ghi chi phí {} vào TK {a}, thiết lập là {slot}.",
                    group_label(label)
                ));
                a.clone_into(slot);
            }
            if let Some(what) = changed.first() {
                crate::pairs::need_override(actor, what)?;
            }
            let bhtn = if crate::package::has_account(c, "3385").await? {
                "3385"
            } else {
                "3386"
            };
            let memo = format!("Lương, bảo hiểm, thuế TNCN tháng {}", vn_month(run.month));
            let mut vl: Vec<VoucherLineInput> = Vec::new();
            let mut groups: BTreeMap<String, [i64; 4]> = BTreeMap::new();
            for l in &lines {
                let o = object_id(
                    &sqlx::query_scalar::<_, Vec<u8>>(
                        "SELECT object_id FROM employee WHERE id = ?1",
                    )
                    .bind(l.employee_id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?,
                )?;
                let exp = expense_of(&s, &l.group);
                if l.gross > 0 {
                    vl.push(pair(exp, "334", l.gross, &memo, None, Some(o)));
                }
                for (acct, amount) in [
                    ("3383", l.emp_bhxh),
                    ("3384", l.emp_bhyt),
                    (bhtn, l.emp_bhtn),
                    ("3335", l.pit),
                    (s.acct_union_due.as_str(), l.union_due),
                ] {
                    if amount > 0 {
                        vl.push(pair("334", acct, amount, &memo, Some(o), None));
                    }
                }
                if l.advance > 0 {
                    let m = format!("Trừ tạm ứng vào lương tháng {}", vn_month(run.month));
                    vl.push(pair("334", "141", l.advance, &m, Some(o), Some(o)));
                }
                for (_, d) in deductions.iter().filter(|(e, _)| *e == l.employee_id) {
                    let Some((acct, label, with_object)) = deduction_kind(&d.kind) else {
                        continue;
                    };
                    let note = if d.note.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", d.note)
                    };
                    let m = format!(
                        "Khấu trừ vào lương tháng {}: {label}{note}",
                        vn_month(run.month)
                    );
                    vl.push(pair(
                        "334",
                        acct,
                        d.amount,
                        &m,
                        Some(o),
                        with_object.then_some(o),
                    ));
                }
                let g = groups.entry(l.group.clone()).or_default();
                g[0] += l.er_bhxh + l.er_tnld;
                g[1] += l.er_bhyt;
                g[2] += l.er_bhtn;
                g[3] += l.er_kpcd;
            }
            for (group, g) in &groups {
                let exp = expense_of(&s, group);
                for (acct, amount) in [("3383", g[0]), ("3384", g[1]), (bhtn, g[2]), ("3382", g[3])]
                {
                    if amount > 0 {
                        let m = format!("{memo} (phần đơn vị, {})", group_label(group));
                        vl.push(pair(exp, acct, amount, &m, None, None));
                    }
                }
            }
            let saved =
                save_in_tx(c, actor, None, &pks(run.month.last_day(), memo, vl), None).await?;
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
            sqlx::query("UPDATE payroll_run SET status = 'posted', voucher_id = ?1 WHERE id = ?2")
                .bind(id_bytes(saved.voucher.id))
                .bind(run_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "payroll_posted",
                &run.month.to_string(),
                &if doubts.is_empty() {
                    saved.voucher.voucher_no.as_str().to_owned()
                } else {
                    format!(
                        "{}; đã xác nhận: {}",
                        saved.voucher.voucher_no.as_str(),
                        doubts.join(" ")
                    )
                },
            )
            .await?;
            run_view(c, run_id).await
        })
    }

    pub(crate) async fn cancel_payroll_run(
        &self,
        actor: &Actor,
        run_id: i64,
        input: &StockCancelInput,
    ) -> Result<PayrollRunView, AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            if run.status != "posted" {
                return Err(AppError::conflict(
                    "payroll_not_posted",
                    "Chỉ hủy được bảng lương đã ghi sổ.",
                ));
            }
            let paid: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM payroll_payment WHERE run_id = ?1 AND active = 1",
            )
            .bind(run_id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if paid > 0 {
                return Err(AppError::conflict(
                    "payroll_paid",
                    "Bảng lương đã chi trả. Hãy hủy các lần chi trả trước.",
                ));
            }
            let v = run
                .voucher
                .as_deref()
                .ok_or_else(|| AppError::internal("posted payroll without voucher"))?;
            act_in_tx(
                c,
                actor,
                VoucherId::from_uuid(uuid_of(v)?),
                WorkflowAction::Cancel,
                &input.reason,
                input.date,
            )
            .await?;
            sqlx::query("UPDATE payroll_run SET status = 'cancelled' WHERE id = ?1")
                .bind(run_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "payroll_cancelled",
                &run.month.to_string(),
                &input.reason,
            )
            .await?;
            run_view(c, run_id).await
        })
    }

    pub(crate) async fn pay_payroll_run(
        &self,
        actor: &Actor,
        run_id: i64,
        input: &PayrollPayInput,
    ) -> Result<PayrollRunView, AppError> {
        let account = input.account.trim().to_owned();
        if !(account.starts_with("111") || account.starts_with("112")) {
            return Err(bad(
                "Tài khoản chi trả phải là tiền mặt (111) hoặc tiền gửi (112).",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            if run.status != "posted" {
                return Err(AppError::conflict(
                    "payroll_not_posted",
                    "Chỉ chi trả được bảng lương đã ghi sổ.",
                ));
            }
            account_ok(c, &account, "chi trả", &["asset"]).await?;
            let rows = sqlx::query(crate::sqlsafe::sql(&[
                LINE_SELECT,
                " WHERE l.run_id = ?1 ORDER BY o.code",
            ]))
            .bind(run_id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let lines = rows.iter().map(line_of).collect::<Result<Vec<_>, _>>()?;
            for e in &input.employees {
                if !lines.iter().any(|l| l.employee_id == *e) {
                    return Err(bad("Có nhân viên không thuộc bảng lương này."));
                }
            }
            let memo = format!("Chi trả lương tháng {}", vn_month(run.month));
            let mut vl = Vec::new();
            let mut paying: Vec<(i64, i64)> = Vec::new();
            let mut less: Vec<String> = Vec::new();
            for l in &lines {
                if !input.employees.is_empty() && !input.employees.contains(&l.employee_id) {
                    continue;
                }
                let due = l.net - l.paid;
                if due < 0 {
                    return Err(AppError::conflict(
                        "payroll_overpaid",
                        format!("{} đã được trả vượt lương thực nhận.", l.code),
                    ));
                }
                if due == 0 {
                    continue;
                }
                let o = object_id(
                    &sqlx::query_scalar::<_, Vec<u8>>(
                        "SELECT object_id FROM employee WHERE id = ?1",
                    )
                    .bind(l.employee_id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?,
                )?;
                let owed = payable_balance(c, o).await?;
                if owed < due {
                    less.push(format!(
                        "{} (còn {due}, sổ cái còn phải trả {owed})",
                        l.code
                    ));
                }
                vl.push(pair("334", &account, due, &memo, Some(o), None));
                paying.push((l.employee_id, due));
            }
            if paying.is_empty() {
                return Err(AppError::conflict(
                    "nothing_to_do",
                    "Không còn khoản nào cần chi trả.",
                ));
            }
            if !less.is_empty() {
                return Err(AppError::conflict(
                    "payroll_overpaid",
                    format!(
                        "Số còn phải trả trên bảng lương lớn hơn số dư tài khoản 334 của: {}. Có thể đã chi bằng phiếu chi lập tay. \
                         Hãy xem sổ chi tiết 334 của người này; nếu phiếu chi đó là chi lương tháng này thì hủy phiếu rồi bấm Trả lương, \
                         hoặc bỏ người này khỏi lần trả.",
                        less.join("; ")
                    ),
                ));
            }
            let total: i64 = paying.iter().map(|p| p.1).sum();
            let v = cash_voucher(&account, false, input.date, memo, vl);
            let saved = save_in_tx(c, actor, None, &v, None).await?;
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
            let pid = sqlx::query(
                "INSERT INTO payroll_payment (run_id, pay_date, account, total, voucher_id, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
            )
            .bind(run_id)
            .bind(d2s(input.date))
            .bind(&account)
            .bind(total)
            .bind(id_bytes(saved.voucher.id))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            for (e, a) in &paying {
                sqlx::query(
                    "INSERT INTO payroll_payment_line (payment_id, employee_id, amount) VALUES (?1,?2,?3)",
                )
                .bind(pid)
                .bind(e)
                .bind(a)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "payroll_paid",
                &run.month.to_string(),
                &total.to_string(),
            )
            .await?;
            run_view(c, run_id).await
        })
    }

    pub(crate) async fn cancel_payroll_payment(
        &self,
        actor: &Actor,
        payment: i64,
        input: &StockCancelInput,
    ) -> Result<PayrollRunView, AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(i64, Vec<u8>, i64)> = sqlx::query_as(
                "SELECT run_id, voucher_id, active FROM payroll_payment WHERE id = ?1",
            )
            .bind(payment)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let (run_id, voucher, active) =
                row.ok_or_else(|| AppError::not_found("lần chi trả"))?;
            if active == 0 {
                return Err(AppError::conflict(
                    "already_cancelled",
                    "Lần chi trả đã được hủy.",
                ));
            }
            act_in_tx(
                c,
                actor,
                VoucherId::from_uuid(uuid_of(&voucher)?),
                WorkflowAction::Cancel,
                &input.reason,
                input.date,
            )
            .await?;
            sqlx::query("UPDATE payroll_payment SET active = 0 WHERE id = ?1")
                .bind(payment)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "payroll_payment_cancelled",
                &payment.to_string(),
                &input.reason,
            )
            .await?;
            run_view(c, run_id).await
        })
    }
}

pub(super) fn cash_voucher(
    account: &str,
    money_in: bool,
    date: Date,
    memo: String,
    lines: Vec<VoucherLineInput>,
) -> VoucherInput {
    let kind = match (account.starts_with("112"), money_in) {
        (false, true) => "PT",
        (false, false) => "PC",
        (true, true) => "BC",
        (true, false) => "BN",
    };
    VoucherInput {
        memo,
        ..VoucherInput::new(kind.to_owned(), date, date, lines)
    }
}

async fn payable_balance(c: &mut SqliteConnection, object: ObjectId) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry en ON en.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE a.code LIKE '334%' AND en.voided = 0 AND l.object_id = ?1",
    )
    .bind(object.blob())
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}
