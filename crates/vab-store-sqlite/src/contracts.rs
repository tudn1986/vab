use crate::codec::*;
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::contracts::*;
use vab_domain::DimId;
use vab_domain::permission::Actor;

vab_app::contract_ops!(impl_port);

impl Db {
    pub fn contracts(&self) -> vab_app::service::ContractService<'_, Db> {
        vab_app::service::ContractService::new(self)
    }
}

fn input_side(input: &ContractInput, side: &str) -> Result<(), AppError> {
    match input.side.trim() {
        "" => Ok(()),
        s if s == side => Ok(()),
        "sale" | "purchase" => Err(bad(
            "Không đổi được hợp đồng mua thành hợp đồng bán hoặc ngược lại.",
        )),
        _ => Err(bad("Loại hợp đồng phải là sale (bán) hoặc purchase (mua).")),
    }
}

struct Item {
    id: DimId,
    side: String,
    code: String,
    name: String,
    partner_code: String,
    signed: String,
    end: String,
    value: i64,
    status: String,
    note: String,
    stages: Vec<(Date, i64, String)>,
}

type Row = (
    Vec<u8>,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    String,
    String,
);

async fn load(
    c: &mut SqliteConnection,
    side: Option<&str>,
    one: Option<DimId>,
) -> Result<Vec<Item>, AppError> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT ci.dim_id, ci.side, dv.code, dv.name, ci.partner_code, ci.signed_date, COALESCE(ci.end_date, ''), \
         ci.value, ci.status, ci.note FROM contract_info ci JOIN dimension_value dv ON dv.id = ci.dim_id \
         WHERE (?1 IS NULL OR ci.side = ?1) AND (?2 IS NULL OR ci.dim_id = ?2) \
         ORDER BY ci.signed_date, dv.code COLLATE NOCASE",
    )
    .bind(side)
    .bind(one.map(|d| d.blob()))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let stage_rows: Vec<(Vec<u8>, String, i64, String)> = sqlx::query_as(
        "SELECT dim_id, due_date, amount, note FROM contract_stage ORDER BY due_date",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut stages: BTreeMap<Vec<u8>, Vec<(Date, i64, String)>> = BTreeMap::new();
    for (k, d, a, n) in stage_rows {
        stages.entry(k).or_default().push((s2d(&d)?, a, n));
    }
    rows.into_iter()
        .map(
            |(k, side, code, name, partner_code, signed, end, value, status, note)| {
                Ok(Item {
                    id: DimId::from_uuid(uuid_of(&k)?),
                    stages: stages.remove(&k).unwrap_or_default(),
                    side,
                    code,
                    name,
                    partner_code,
                    signed,
                    end,
                    value,
                    status,
                    note,
                })
            },
        )
        .collect()
}

pub(crate) const LEGACY_VAT: &str = "(\
  WITH partner_sum AS MATERIALIZED (\
    SELECT e.voucher_id, l.object_id, MIN(l.dim_contract) AS first_contract, MAX(l.dim_contract) AS last_contract, \
      SUM(l.dim_contract IS NULL AND NOT (x.code LIKE '133%' OR x.code LIKE '3331%')) AS bare, \
      SUM(l.dim_contract IS NOT NULL AND (x.code LIKE '133%' OR x.code LIKE '3331%')) AS tagged \
    FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
    JOIN account x ON x.id = l.contra_account_id \
    WHERE e.voided = 0 AND e.reverses IS NULL AND (a.code LIKE '131%' OR a.code LIKE '331%') \
    GROUP BY e.voucher_id, l.object_id), \
  one AS MATERIALIZED (\
    SELECT t.voucher_id, t.partner_id, p.first_contract AS dim_contract FROM trade_doc t \
    JOIN partner_sum p ON p.voucher_id = t.voucher_id AND p.object_id = t.partner_id \
    WHERE p.first_contract = p.last_contract AND p.bare = 0 AND p.tagged = 0 \
    UNION ALL \
    SELECT r.voucher_id, r.partner_id, MIN(p.first_contract) FROM invoice_receipt r \
    JOIN invoice_receipt_line rl ON rl.voucher_id = r.voucher_id \
    JOIN partner_sum p ON p.voucher_id = rl.source_voucher_id AND p.object_id = r.partner_id \
    GROUP BY r.voucher_id \
    HAVING MIN(p.first_contract) = MAX(p.last_contract) AND SUM(p.bare) = 0 AND SUM(p.tagged) = 0) \
  SELECT l.entry_id, l.line_no, one.dim_contract FROM one \
  CROSS JOIN ledger_entry e ON e.voucher_id = one.voucher_id AND e.voided = 0 \
  CROSS JOIN ledger_line l ON l.entry_id = e.id AND +l.object_id = one.partner_id AND l.dim_contract IS NULL \
  JOIN account a ON a.id = l.account_id JOIN account x ON x.id = l.contra_account_id \
  WHERE (a.code LIKE '131%' OR a.code LIKE '331%') AND (x.code LIKE '133%' OR x.code LIKE '3331%'))";

async fn progress(
    c: &mut SqliteConnection,
    as_of: Date,
) -> Result<BTreeMap<Vec<u8>, (i64, i64, i64, i64, i64, i64)>, AppError> {
    type Row = (Vec<u8>, i64, i64, i64, i64, i64, i64);
    let rows: Vec<Row> = sqlx::query_as(crate::sqlsafe::sql(&[
        "SELECT COALESCE(l.dim_contract, v.dim_contract), \
         COALESCE(SUM(CASE WHEN a.code LIKE '131%' AND l.side = 'D' THEN l.amount ELSE 0 END), 0), \
         COALESCE(SUM(CASE WHEN a.code LIKE '131%' AND l.side = 'C' THEN l.amount ELSE 0 END), 0), \
         COALESCE(SUM(CASE WHEN a.code LIKE '331%' AND l.side = 'D' THEN l.amount ELSE 0 END), 0), \
         COALESCE(SUM(CASE WHEN a.code LIKE '331%' AND l.side = 'C' THEN l.amount ELSE 0 END), 0), \
         COALESCE(SUM(CASE WHEN a.code LIKE '511%' THEN (CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END) ELSE 0 END), 0), \
         COALESCE(SUM(CASE WHEN a.code LIKE '632%' THEN (CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) ELSE 0 END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN ",
        LEGACY_VAT,
        " v ON v.entry_id = l.entry_id AND v.line_no = l.line_no \
         WHERE e.voided = 0 AND e.posting_date <= ?1 AND COALESCE(l.dim_contract, v.dim_contract) IS NOT NULL GROUP BY 1",
    ]))
    .bind(d2s(as_of))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(k, a, b, cc, d, e, f)| (k, (a, b, cc, d, e, f)))
        .collect())
}

async fn partner_names(c: &mut SqliteConnection) -> Result<BTreeMap<String, String>, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT o.code, o.name FROM accounting_object o WHERE o.code IN (SELECT partner_code FROM contract_info)",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().collect())
}

type Prog = BTreeMap<Vec<u8>, (i64, i64, i64, i64, i64, i64)>;

fn view(it: Item, p: &Prog, names: &BTreeMap<String, String>, as_of: Date) -> Contract {
    let (d131, c131, d331, c331, rev, cost) = p.get(&it.id.blob()).copied().unwrap_or_default();
    let sale = it.side == "sale";
    let (invoiced, settled) = if sale { (d131, c131) } else { (c331, d331) };
    let stages = stage_progress(&it.stages, settled, as_of);
    Contract {
        id: it.id,
        partner_name: names.get(&it.partner_code).cloned().unwrap_or_default(),
        to_invoice: (it.value - invoiced).max(0),
        outstanding: (invoiced - settled).max(0),
        overdue_amount: stages
            .iter()
            .filter(|s| s.overdue)
            .map(|s| s.remaining)
            .sum(),
        progress_permille: permille(invoiced, it.value),
        revenue: if sale { rev } else { 0 },
        cost: if sale { cost } else { 0 },
        invoiced,
        settled,
        stages,
        side: it.side,
        code: it.code,
        name: it.name,
        partner_code: it.partner_code,
        signed_date: it.signed,
        end_date: it.end,
        value: it.value,
        status: it.status,
        note: it.note,
        as_of: d2s(as_of),
    }
}

async fn read_one(c: &mut SqliteConnection, id: DimId, as_of: Date) -> Result<Contract, AppError> {
    let it = load(c, None, Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("hợp đồng"))?;
    let p = progress(c, as_of).await?;
    let names = partner_names(c).await?;
    Ok(view(it, &p, &names, as_of))
}

fn text(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max {
        return Err(bad(format!("{label}: tối đa {max} ký tự.")));
    }
    Ok(t)
}

fn date_arg(label: &str, s: &str) -> Result<Date, AppError> {
    s2d(s.trim()).map_err(|_| bad(format!("{label} phải có dạng yyyy-MM-dd.")))
}

struct Checked {
    name: String,
    partner: String,
    signed: Date,
    end: Option<Date>,
    note: String,
    stages: Vec<(Date, i64, String)>,
}

async fn checked(c: &mut SqliteConnection, input: &ContractInput) -> Result<Checked, AppError> {
    let name = text("Tên hợp đồng", &input.name, 200, true)?;
    let note = text("Ghi chú", &input.note, 500, false)?;
    let want = input.partner_code.trim();
    let partner: String =
        sqlx::query_scalar("SELECT code FROM accounting_object WHERE LOWER(code) = LOWER(?1)")
            .bind(want)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| bad(format!("Không có đối tượng {want}.")))?;
    let signed = date_arg("Ngày ký", &input.signed_date)?;
    let end = if input.end_date.trim().is_empty() {
        None
    } else {
        Some(date_arg("Ngày hết hiệu lực", &input.end_date)?)
    };
    if end.is_some_and(|e| e < signed) {
        return Err(bad("Ngày hết hiệu lực trước ngày ký."));
    }
    if input.value <= 0 {
        return Err(bad("Giá trị hợp đồng phải lớn hơn 0."));
    }
    if input.stages.len() > 120 {
        return Err(bad("Tối đa 120 đợt thanh toán."));
    }
    let mut stages: Vec<(Date, i64, String)> = Vec::new();
    for s in &input.stages {
        let d = date_arg("Ngày đến hạn của đợt", &s.due_date)?;
        if s.amount <= 0 {
            return Err(bad("Số tiền mỗi đợt phải lớn hơn 0."));
        }
        if stages.iter().any(|x| x.0 == d) {
            return Err(bad(format!("Hai đợt cùng đến hạn ngày {}.", d2s(d))));
        }
        stages.push((d, s.amount, text("Ghi chú đợt", &s.note, 200, false)?));
    }
    stages.sort_by_key(|s| s.0);
    let sum: i64 = stages.iter().map(|s| s.1).sum();
    if !stages.is_empty() && sum != input.value {
        return Err(bad(format!(
            "Tổng các đợt thanh toán {sum} khác giá trị hợp đồng {}.",
            input.value
        )));
    }
    Ok(Checked {
        name,
        partner,
        signed,
        end,
        note,
        stages,
    })
}

async fn save_stages(
    c: &mut SqliteConnection,
    id: DimId,
    stages: &[(Date, i64, String)],
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM contract_stage WHERE dim_id = ?1")
        .bind(id.blob())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for (d, a, n) in stages {
        sqlx::query(
            "INSERT INTO contract_stage (dim_id, due_date, amount, note) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(id.blob())
        .bind(d2s(*d))
        .bind(*a)
        .bind(n)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn side_of_id(c: &mut SqliteConnection, id: DimId) -> Result<String, AppError> {
    sqlx::query_scalar("SELECT side FROM contract_info WHERE dim_id = ?1")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("hợp đồng"))
}

async fn check_side(c: &mut SqliteConnection, id: DimId, side: &str) -> Result<(), AppError> {
    if side_of_id(c, id).await? == side {
        Ok(())
    } else {
        Err(AppError::not_found("hợp đồng"))
    }
}

impl Db {
    async fn list_side(
        &self,
        side: &'static str,
        as_of: Date,
    ) -> Result<ContractListView, AppError> {
        let mut r = self.read().await?;
        let items = load(&mut r, Some(side), None).await?;
        let p = progress(&mut r, as_of).await?;
        let names = partner_names(&mut r).await?;
        let contracts: Vec<Contract> = items
            .into_iter()
            .map(|it| view(it, &p, &names, as_of))
            .collect();
        Ok(ContractListView {
            side: side.to_owned(),
            as_of: d2s(as_of),
            total_value: contracts.iter().map(|x| x.value).sum(),
            total_invoiced: contracts.iter().map(|x| x.invoiced).sum(),
            total_settled: contracts.iter().map(|x| x.settled).sum(),
            total_overdue: contracts.iter().map(|x| x.overdue_amount).sum(),
            contracts,
        })
    }

    async fn one(&self, side: &str, id: DimId, as_of: Date) -> Result<Contract, AppError> {
        let mut r = self.read().await?;
        check_side(&mut r, id, side).await?;
        read_one(&mut r, id, as_of).await
    }

    async fn create(
        &self,
        actor: &Actor,
        side: &'static str,
        input: &ContractInput,
    ) -> Result<Contract, AppError> {
        input_side(input, side)?;
        let code = crate::dimensions::clean_dim_code(&input.code)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let k = checked(c, input).await?;
            let found: Option<Vec<u8>> = sqlx::query_scalar(
                "SELECT id FROM dimension_value WHERE kind = 'contract' AND lower(code) = lower(?1)",
            )
            .bind(&code)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let id = match found {
                Some(b) => {
                    let id = DimId::from_uuid(uuid_of(&b)?);
                    let linked: i64 =
                        sqlx::query_scalar("SELECT COUNT(*) FROM contract_info WHERE dim_id = ?1")
                            .bind(id.blob())
                            .fetch_one(&mut *c)
                            .await
                            .map_err(db)?;
                    if linked > 0 {
                        return Err(AppError::conflict(
                            "contract_exists",
                            format!("Đã có hợp đồng {code}."),
                        ));
                    }
                    sqlx::query("UPDATE dimension_value SET name = ?2 WHERE id = ?1")
                        .bind(id.blob())
                        .bind(&k.name)
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                    id
                }
                None => {
                    let id = DimId::new();
                    sqlx::query(
                        "INSERT INTO dimension_value (id, kind, code, name, note, active) VALUES (?1, 'contract', ?2, ?3, '', 1)",
                    )
                    .bind(id.blob())
                    .bind(&code)
                    .bind(&k.name)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                    id
                }
            };
            sqlx::query(
                "INSERT INTO contract_info (dim_id, side, partner_code, signed_date, end_date, value, note, created_by, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )
            .bind(id.blob())
            .bind(side)
            .bind(&k.partner)
            .bind(d2s(k.signed))
            .bind(k.end.map(d2s))
            .bind(input.value)
            .bind(&k.note)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            save_stages(c, id, &k.stages).await?;
            audit::append(
                c,
                &actor.username,
                "contract_created",
                &code,
                &input.value.to_string(),
            )
            .await?;
            read_one(c, id, vab_domain::dates::business_today()).await
        })
    }

    async fn update(
        &self,
        actor: &Actor,
        side: &str,
        id: DimId,
        input: &ContractInput,
    ) -> Result<Contract, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            check_side(c, id, side).await?;
            input_side(input, side)?;
            let k = checked(c, input).await?;
            sqlx::query("UPDATE dimension_value SET name = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(&k.name)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE contract_info SET partner_code = ?2, signed_date = ?3, end_date = ?4, value = ?5, note = ?6 \
                 WHERE dim_id = ?1",
            )
            .bind(id.blob())
            .bind(&k.partner)
            .bind(d2s(k.signed))
            .bind(k.end.map(d2s))
            .bind(input.value)
            .bind(&k.note)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            save_stages(c, id, &k.stages).await?;
            audit::append(
                c,
                &actor.username,
                "contract_updated",
                &id.to_string(),
                &input.value.to_string(),
            )
            .await?;
            read_one(c, id, vab_domain::dates::business_today()).await
        })
    }

    async fn set_status(
        &self,
        actor: &Actor,
        side: &str,
        id: DimId,
        input: &ContractStatusInput,
    ) -> Result<Contract, AppError> {
        let status = match input.status.trim() {
            s @ ("open" | "done" | "cancelled") => s.to_owned(),
            _ => return Err(bad("Trạng thái phải là open, done hoặc cancelled.")),
        };
        in_tx!(self, |tx| {
            let c = tx.c();
            check_side(c, id, side).await?;
            sqlx::query("UPDATE contract_info SET status = ?2 WHERE dim_id = ?1")
                .bind(id.blob())
                .bind(&status)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "contract_status",
                &id.to_string(),
                &status,
            )
            .await?;
            read_one(c, id, vab_domain::dates::business_today()).await
        })
    }

    async fn remove(&self, actor: &Actor, side: &str, id: DimId) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            check_side(c, id, side).await?;
            sqlx::query("DELETE FROM contract_stage WHERE dim_id = ?1")
                .bind(id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM contract_info WHERE dim_id = ?1")
                .bind(id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "contract_deleted", &id.to_string(), "").await?;
            Ok(())
        })
    }
}

impl Db {
    pub(crate) async fn sale_contracts(
        &self,
        _actor: &Actor,
        as_of: Date,
    ) -> Result<ContractListView, AppError> {
        self.list_side("sale", as_of).await
    }

    pub(crate) async fn sale_contract(
        &self,
        _actor: &Actor,
        id: DimId,
        as_of: Date,
    ) -> Result<Contract, AppError> {
        self.one("sale", id, as_of).await
    }

    pub(crate) async fn create_sale_contract(
        &self,
        actor: &Actor,
        input: &ContractInput,
    ) -> Result<Contract, AppError> {
        self.create(actor, "sale", input).await
    }

    pub(crate) async fn update_sale_contract(
        &self,
        actor: &Actor,
        id: DimId,
        input: &ContractInput,
    ) -> Result<Contract, AppError> {
        self.update(actor, "sale", id, input).await
    }

    pub(crate) async fn set_sale_contract_status(
        &self,
        actor: &Actor,
        id: DimId,
        input: &ContractStatusInput,
    ) -> Result<Contract, AppError> {
        self.set_status(actor, "sale", id, input).await
    }

    pub(crate) async fn delete_sale_contract(
        &self,
        actor: &Actor,
        id: DimId,
    ) -> Result<(), AppError> {
        self.remove(actor, "sale", id).await
    }

    pub(crate) async fn purchase_contracts(
        &self,
        _actor: &Actor,
        as_of: Date,
    ) -> Result<ContractListView, AppError> {
        self.list_side("purchase", as_of).await
    }

    pub(crate) async fn purchase_contract(
        &self,
        _actor: &Actor,
        id: DimId,
        as_of: Date,
    ) -> Result<Contract, AppError> {
        self.one("purchase", id, as_of).await
    }

    pub(crate) async fn create_purchase_contract(
        &self,
        actor: &Actor,
        input: &ContractInput,
    ) -> Result<Contract, AppError> {
        self.create(actor, "purchase", input).await
    }

    pub(crate) async fn update_purchase_contract(
        &self,
        actor: &Actor,
        id: DimId,
        input: &ContractInput,
    ) -> Result<Contract, AppError> {
        self.update(actor, "purchase", id, input).await
    }

    pub(crate) async fn set_purchase_contract_status(
        &self,
        actor: &Actor,
        id: DimId,
        input: &ContractStatusInput,
    ) -> Result<Contract, AppError> {
        self.set_status(actor, "purchase", id, input).await
    }

    pub(crate) async fn delete_purchase_contract(
        &self,
        actor: &Actor,
        id: DimId,
    ) -> Result<(), AppError> {
        self.remove(actor, "purchase", id).await
    }
}
