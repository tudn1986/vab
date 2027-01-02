use super::*;

pub(super) type RunListRaw = (i64, String, String, i64, i64, i64, Option<String>);
pub(super) type PitYearRaw = (String, String, String, String, i64, i64, i64, i64, i64, i64);

pub(super) const GROUPS: [&str; 4] = ["direct", "production", "selling", "admin"];

pub(super) const EMP_SELECT: &str = "SELECT e.id, e.object_id, o.code, o.name, o.tax_code, e.id_number, e.bhxh_no, e.group_code, e.pit_mode, e.insured, \
    e.unemployment, e.union_member, e.base_salary, e.insurance_salary, e.start_date, e.end_date, e.note, e.deduct_elsewhere_from, \
    o.active AS catalog_active, CASE WHEN json_valid(x.data) THEN COALESCE(json_extract(x.data, '$.position'), '') ELSE '' END AS position, \
    CASE WHEN json_valid(x.data) THEN COALESCE(json_extract(x.data, '$.dept'), '') ELSE '' END AS dept, \
    COALESCE((SELECT d.name FROM dimension_value d WHERE d.kind = 'department' AND json_valid(x.data) AND d.code = json_extract(x.data, '$.dept')), '') AS dept_name \
    FROM employee e JOIN accounting_object o ON o.id = e.object_id LEFT JOIN catalog_ext x ON x.kind = 'object' AND x.key = o.code";

pub(super) fn id_bytes(v: VoucherId) -> Vec<u8> {
    v.as_uuid().as_bytes().to_vec()
}

pub(super) fn month_arg(s: &str) -> Result<Month, AppError> {
    Month::parse(s).ok_or_else(|| bad("Tháng phải có dạng yyyy-MM."))
}

pub(super) fn vn_month(m: Month) -> String {
    format!("{:02}/{}", m.month(), m.year())
}

pub(super) fn group_label(g: &str) -> &'static str {
    match g {
        "direct" => "nhân công trực tiếp",
        "production" => "nhân viên phân xưởng",
        "selling" => "nhân viên bán hàng",
        _ => "nhân viên quản lý",
    }
}

pub(super) async fn setting(c: &mut SqliteConnection) -> Result<PayrollSetting, AppError> {
    let r = sqlx::query(
        "SELECT region, acct_direct, acct_production, acct_selling, acct_admin, acct_union_due \
         FROM payroll_setting WHERE id = 1",
    )
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let region: i64 = col(&r, "region")?;
    Ok(PayrollSetting {
        region: u8::try_from(region).unwrap_or(2),
        acct_direct: col(&r, "acct_direct")?,
        acct_production: col(&r, "acct_production")?,
        acct_selling: col(&r, "acct_selling")?,
        acct_admin: col(&r, "acct_admin")?,
        acct_union_due: col(&r, "acct_union_due")?,
    })
}

pub(super) fn expense_of<'a>(s: &'a PayrollSetting, group: &str) -> &'a str {
    match group {
        "direct" => &s.acct_direct,
        "production" => &s.acct_production,
        "selling" => &s.acct_selling,
        _ => &s.acct_admin,
    }
}

pub(super) async fn all_sets(
    c: &mut SqliteConnection,
) -> Result<(Vec<ParamSet>, BTreeMap<Date, &'static str>), AppError> {
    let mut map: BTreeMap<Date, (ParamSet, &'static str)> = pr::built_in()
        .into_iter()
        .map(|s| (s.effective_from, (s, "built_in")))
        .collect();
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT effective_from, body FROM payroll_param ORDER BY effective_from")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    for (d, body) in rows {
        let params: Params = serde_json::from_str(&body).map_err(AppError::internal)?;
        let eff = s2d(&d)?;
        map.insert(
            eff,
            (
                ParamSet {
                    effective_from: eff,
                    params,
                },
                "entered",
            ),
        );
    }
    let origins = map.iter().map(|(d, (_, o))| (*d, *o)).collect();
    Ok((map.into_values().map(|(s, _)| s).collect(), origins))
}

pub(super) async fn rules_for(
    c: &mut SqliteConnection,
    month: Month,
) -> Result<(ParamSet, u8, PayrollSetting), AppError> {
    let (sets, _) = all_sets(c).await?;
    let set = pr::params_for(&sets, month).cloned().ok_or_else(|| {
        AppError::conflict(
            "payroll_param_missing",
            format!(
                "Chưa có bộ tham số lương, bảo hiểm, thuế có hiệu lực cho tháng {}. Hãy nhập ở mục Tham số.",
                vn_month(month)
            ),
        )
    })?;
    let s = setting(c).await?;
    let region = s.region;
    Ok((set, region, s))
}
