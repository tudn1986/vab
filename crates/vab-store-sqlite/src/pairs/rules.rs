use super::*;
use sqlx::Row;

pub(super) async fn load_rules(c: &mut SqliteConnection) -> Result<Vec<PairRule>, AppError> {
    sqlx::query("SELECT * FROM account_pair_rule ORDER BY builtin DESC, id")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?
        .iter()
        .map(|r| {
            let kind: String = col(r, "kind")?;
            let mode = soft::mode_now(&kind, col(r, "mode")?);
            Ok(PairRule {
                id: col(r, "id")?,
                kind,
                doc_type: col(r, "doc_type")?,
                debit: col(r, "debit")?,
                credit: col(r, "credit")?,
                mode,
                message: col(r, "message")?,
                builtin: r.try_get::<i64, _>("builtin").map_err(db)? != 0,
                updated_by: col(r, "updated_by")?,
                updated_at: col(r, "updated_at")?,
            })
        })
        .collect()
}

fn first<'a>(it: impl Iterator<Item = &'a PairRule>) -> Option<&'a PairRule> {
    it.min_by_key(|r| {
        (
            r.doc_type.is_empty(),
            std::cmp::Reverse(r.debit.len() + r.credit.len()),
            r.id,
        )
    })
    .filter(|r| r.mode != "allow")
}

pub(super) fn pair_rule_for<'a>(
    rules: &'a [PairRule],
    group: &str,
    debit: &str,
    credit: &str,
) -> Option<&'a PairRule> {
    first(rules.iter().filter(|r| {
        r.kind == "pair"
            && (r.doc_type.is_empty() || r.doc_type == group)
            && matches(&r.debit, debit)
            && matches(&r.credit, credit)
    }))
}

pub(super) fn rule_for<'a>(rules: &'a [PairRule], kind: &str, group: &str) -> Option<&'a PairRule> {
    first(
        rules
            .iter()
            .filter(|r| r.kind == kind && (r.doc_type.is_empty() || r.doc_type == group)),
    )
}

pub(super) fn active(rules: &[PairRule], kind: &str) -> bool {
    rules.iter().any(|r| r.kind == kind && r.mode != "allow")
}

fn prefixes(s: &str, side: &str) -> Result<String, AppError> {
    let v: Vec<&str> = s
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    for p in &v {
        if p.len() > 10 || !p.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(bad(format!("Đầu số tài khoản {side} không hợp lệ: {p}.")));
        }
    }
    Ok(v.join(","))
}

pub(super) async fn save(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: Option<i64>,
    input: &PairRuleInput,
) -> Result<PairRule, AppError> {
    let old = match id {
        None => None,
        Some(id) => Some(
            load_rules(c)
                .await?
                .into_iter()
                .find(|r| r.id == id)
                .ok_or_else(|| AppError::not_found("quy tắc cặp tài khoản"))?,
        ),
    };
    let mode = input.mode.trim();
    if !MODES.contains(&mode) {
        return Err(bad(
            "Mức kiểm soát phải là cho phép, cảnh báo, hỏi lại hoặc chặn.",
        ));
    }
    let kind = old
        .as_ref()
        .map_or(input.kind.trim(), |r| r.kind.as_str())
        .to_owned();
    if !RULE_KINDS.iter().any(|(k, _)| *k == kind) {
        return Err(bad("Chọn cách kiểm của quy tắc."));
    }
    if kind == soft::MISSING && !matches!(mode, "block" | "ask") {
        return Err(bad(
            "Quy tắc Bỏ trống tài khoản chỉ có hai mức: chặn, hoặc chặn và cho xác nhận ngoại lệ.",
        ));
    }
    if old.is_none() && SINGLE_KINDS.contains(&kind.as_str()) {
        return Err(bad(
            "Cách kiểm này đã có quy tắc sẵn cho mọi loại chứng từ. Hãy đổi mức của quy tắc đó.",
        ));
    }
    let builtin = old.as_ref().is_some_and(|r| r.builtin);
    let doc_type = if builtin { "" } else { input.doc_type.trim() };
    if !doc_type.is_empty() && !DOC_GROUPS.iter().any(|(k, _)| *k == doc_type) {
        return Err(bad("Loại chứng từ của quy tắc không hợp lệ."));
    }
    let (debit, credit) = if kind == "pair" {
        (
            prefixes(&input.debit, "Nợ")?,
            prefixes(&input.credit, "Có")?,
        )
    } else {
        (String::new(), String::new())
    };
    if kind == "pair" && debit.is_empty() && credit.is_empty() {
        return Err(bad("Nhập đầu số tài khoản Nợ hoặc Có của quy tắc."));
    }
    let mut message = input.message.trim().to_owned();
    if message.is_empty() {
        message = old.as_ref().map(|r| r.message.clone()).unwrap_or_default();
    }
    if message.is_empty() {
        message = match kind.as_str() {
            "pair" => "Cặp tài khoản này ít dùng. Kiểm tra lại trước khi ghi sổ.".to_owned(),
            k => RULE_KINDS
                .iter()
                .find(|(x, _)| *x == k)
                .map(|(_, n)| format!("{n}."))
                .unwrap_or_default(),
        };
    }
    if message.chars().count() > 300 {
        return Err(bad("Lời nhắc tối đa 300 ký tự."));
    }
    let clash: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM account_pair_rule WHERE kind = ?1 AND doc_type = ?2 AND debit = ?3 AND credit = ?4 AND id <> ?5",
    )
    .bind(&kind)
    .bind(doc_type)
    .bind(&debit)
    .bind(&credit)
    .bind(id.unwrap_or(0))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if clash.is_some() {
        return Err(AppError::conflict(
            "rule_exists",
            "Đã có quy tắc cho cặp tài khoản và loại chứng từ này. Hãy sửa quy tắc đó.",
        ));
    }
    let at = t2s(now());
    let id = if let Some(id) = id {
        sqlx::query(
            "UPDATE account_pair_rule SET doc_type = ?2, debit = ?3, credit = ?4, mode = ?5, message = ?6, updated_by = ?7, updated_at = ?8 WHERE id = ?1",
        )
        .bind(id)
        .bind(doc_type)
        .bind(&debit)
        .bind(&credit)
        .bind(mode)
        .bind(&message)
        .bind(&actor.username)
        .bind(&at)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        id
    } else {
        sqlx::query(
            "INSERT INTO account_pair_rule (kind, doc_type, debit, credit, mode, message, updated_by, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        )
        .bind(&kind)
        .bind(doc_type)
        .bind(&debit)
        .bind(&credit)
        .bind(mode)
        .bind(&message)
        .bind(&actor.username)
        .bind(&at)
        .execute(&mut *c)
        .await
        .map_err(db)?
        .last_insert_rowid()
    };
    let r = PairRule {
        id,
        kind,
        doc_type: doc_type.to_owned(),
        debit,
        credit,
        mode: mode.to_owned(),
        message,
        builtin,
        updated_by: actor.username.clone(),
        updated_at: at,
    };
    audit_rule(c, actor, "pair_rule_saved", &r).await?;
    Ok(r)
}

pub(super) async fn delete(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: i64,
) -> Result<(), AppError> {
    let r = load_rules(c)
        .await?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| AppError::not_found("quy tắc cặp tài khoản"))?;
    if r.builtin {
        return Err(bad(
            "Quy tắc có sẵn không xóa được. Đặt mức Cho phép để tắt.",
        ));
    }
    sqlx::query("DELETE FROM account_pair_rule WHERE id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    audit_rule(c, actor, "pair_rule_deleted", &r).await
}
