use super::*;

pub(super) async fn load_rule(
    c: &mut SqliteConnection,
    voucher_type: &str,
) -> Result<NumberRule, AppError> {
    let r = sqlx::query(
        "SELECT n.* FROM voucher_type_numbering t JOIN number_rule n ON n.id = t.rule_id WHERE t.voucher_type = ?1",
    )
    .bind(voucher_type)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::bad_request("invalid_input", format!("Không có loại chứng từ {voucher_type}.")))?;
    read_rule(&r)
}

pub(crate) async fn rule_by_code(
    c: &mut SqliteConnection,
    code: &str,
) -> Result<NumberRule, AppError> {
    let r = sqlx::query("SELECT * FROM number_rule WHERE code = ?1")
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::internal(format!("thiếu quy tắc đánh số {code}")))?;
    read_rule(&r)
}

fn read_rule(r: &sqlx::sqlite::SqliteRow) -> Result<NumberRule, AppError> {
    let rule = NumberRule {
        id: get_rule_id(r, "id")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        pattern: NumberPattern::parse(&col::<String>(r, "pattern")?)?,
        reset: ResetCycle::parse(&col::<String>(r, "reset")?)?,
        start_value: u64::try_from(col::<i64>(r, "start_value")?).map_err(AppError::internal)?,
        active: col::<i64>(r, "active")? != 0,
    };
    Ok(rule)
}

pub(super) async fn number_taken(
    c: &mut SqliteConnection,
    vt: &str,
    no: &str,
    except: Option<VoucherId>,
) -> Result<bool, AppError> {
    let r: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT id FROM voucher WHERE voucher_type = ?1 AND voucher_no = ?2")
            .bind(vt)
            .bind(no)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    Ok(match (r, except) {
        (None, _) => false,
        (Some((id,)), Some(e)) => id != e.blob(),
        (Some(_), None) => true,
    })
}

pub(crate) async fn counter_next(
    c: &mut SqliteConnection,
    rule: &NumberRule,
    date: Date,
) -> Result<i64, AppError> {
    let r: Option<(i64,)> =
        sqlx::query_as("SELECT next_value FROM number_counter WHERE rule_id = ?1 AND bucket = ?2")
            .bind(rule.id.blob())
            .bind(rule.period_key(date))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    Ok(match r {
        Some((n,)) => n,
        None => i64::try_from(rule.start_value).map_err(AppError::internal)?,
    })
}

pub(super) async fn suggest_no(
    c: &mut SqliteConnection,
    voucher_type: &str,
    date: Date,
) -> Result<String, AppError> {
    let rule = load_rule(c, voucher_type).await?;
    let mut seq = counter_next(c, &rule, date).await?;
    loop {
        let no = rule.format(date, u64::try_from(seq).map_err(AppError::internal)?)?;
        if !number_taken(c, voucher_type, no.as_str(), None).await? {
            return Ok(no.to_string());
        }
        seq += 1;
    }
}

pub(super) async fn allocate_no(
    c: &mut SqliteConnection,
    rule: &NumberRule,
    voucher_type: &str,
    date: Date,
) -> Result<VoucherNo, AppError> {
    let mut seq = counter_next(c, rule, date).await?;
    loop {
        let no = rule.format(date, u64::try_from(seq).map_err(AppError::internal)?)?;
        seq += 1;
        if !number_taken(c, voucher_type, no.as_str(), None).await? {
            set_counter(c, rule, date, seq).await?;
            return Ok(no);
        }
    }
}

pub(crate) async fn set_counter(
    c: &mut SqliteConnection,
    rule: &NumberRule,
    date: Date,
    next: i64,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO number_counter (rule_id, bucket, next_value) VALUES (?1,?2,?3) \
         ON CONFLICT (rule_id, bucket) DO UPDATE SET next_value = excluded.next_value",
    )
    .bind(rule.id.blob())
    .bind(rule.period_key(date))
    .bind(next)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}
