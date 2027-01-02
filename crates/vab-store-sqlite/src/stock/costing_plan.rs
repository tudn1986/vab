use super::*;

pub(crate) struct Planned {
    pub(crate) move_id: i64,
    pub(crate) date: Date,
    pub(crate) item: String,
    pub(crate) warehouse: String,
    pub(crate) inventory_account: String,
    pub(crate) cogs_account: String,
    pub(crate) cost: i64,
    pub(crate) is_transfer: bool,
    pub(crate) pair_move_id: Option<i64>,
    pub(crate) qty: Decimal,
    pub(crate) object: Option<ObjectId>,
    pub(crate) doc_no: Option<String>,
    pub(crate) dims: String,
}

pub(crate) fn last_day_of_month(d: Date) -> Date {
    let n = time::util::days_in_month(d.month(), d.year());
    Date::from_calendar_date(d.year(), d.month(), n).expect("valid last day")
}

pub(crate) async fn tracks_object(
    c: &mut SqliteConnection,
    account: &str,
) -> Result<bool, AppError> {
    let kind: Option<Option<String>> =
        sqlx::query_scalar("SELECT object_kind FROM account WHERE code = ?1")
            .bind(account)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    Ok(kind.flatten().is_some_and(|k| !k.is_empty()))
}

pub(crate) struct CostingPlan {
    pub(crate) lines: Vec<Planned>,
    pub(crate) pulled_in: Vec<String>,
    pub(crate) errors: BTreeMap<String, AppError>,
}

impl CostingPlan {
    pub(crate) fn whole(self) -> Result<Self, AppError> {
        match self.refusal() {
            Some(e) => Err(e),
            None => Ok(self),
        }
    }

    fn refusal(&self) -> Option<AppError> {
        let mut e = self.errors.values().next()?.clone();
        if self.errors.len() > 1 {
            let shown: Vec<&str> = self
                .errors
                .values()
                .take(10)
                .map(|e| e.message_vi.as_str())
                .collect();
            let more = self.errors.len().saturating_sub(shown.len());
            e.message_vi = format!(
                "{} mặt hàng chưa tính giá được. {}{} Các mặt hàng khác vẫn tính được: chọn riêng chúng ở màn Tính giá xuất kho.",
                self.errors.len(),
                shown.join(" "),
                if more > 0 {
                    format!(" (và {more} mặt hàng nữa)")
                } else {
                    String::new()
                }
            );
        }
        Some(e)
    }

    pub(crate) fn visible(self) -> Result<Self, AppError> {
        if self.lines.is_empty() {
            self.whole()
        } else {
            Ok(self)
        }
    }
}

async fn uncosted_pools(c: &mut SqliteConnection, to: Date) -> Result<Vec<Pool>, AppError> {
    sqlx::query_as(
        "SELECT DISTINCT m.item_id, m.warehouse_id, COALESCE(m.inventory_account, i.inventory_account) \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         WHERE m.kind IN ('issue', 'transfer_out') AND m.amount IS NULL AND m.move_date <= ?1",
    )
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

async fn costed_pools(c: &mut SqliteConnection, to: Date) -> Result<Vec<Pool>, AppError> {
    type Row = (Vec<u8>, Vec<u8>, String, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT m.item_id, m.warehouse_id, COALESCE(m.inventory_account, i.inventory_account) AS acc, MAX(m.move_date) \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         WHERE m.kind IN ('issue', 'transfer_out') AND m.amount IS NOT NULL AND m.transit_of IS NULL AND m.move_date <= ?1 \
         GROUP BY m.item_id, m.warehouse_id, acc",
    )
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut days = OpenDays::default();
    let mut out = Vec::new();
    for (item, wh, account, last) in rows {
        if days.open(c, s2d(&last)?).await? {
            out.push((item, wh, account));
        }
    }
    Ok(out)
}

#[derive(Default)]
struct OpenDays(BTreeMap<Date, bool>);

impl OpenDays {
    async fn open(&mut self, c: &mut SqliteConnection, d: Date) -> Result<bool, AppError> {
        if let Some(v) = self.0.get(&d) {
            return Ok(*v);
        }
        let v = match crate::load::ensure_period_open(c, d).await {
            Ok(()) => true,
            Err(e) if e.code == "period_closed" => false,
            Err(e) => return Err(e),
        };
        self.0.insert(d, v);
        Ok(v)
    }
}

pub(crate) async fn plan_costing(
    c: &mut SqliteConnection,
    to: Date,
    items: &[String],
) -> Result<CostingPlan, AppError> {
    let mut want = uncosted_pools(c, to).await?;
    let mut check = costed_pools(c, to).await?;
    let mut chosen = std::collections::BTreeSet::new();
    if !items.is_empty() {
        for code in items {
            chosen.insert(any_item_by_code(c, code).await?.id);
        }
        want.retain(|p| chosen.contains(&p.0));
        check.retain(|p| chosen.contains(&p.0));
    }
    check.retain(|p| !want.contains(p));
    let mut settled = settle(c, want.iter().chain(&check).cloned(), to).await?;
    let mut days = OpenDays::default();
    let mut tracks: BTreeMap<String, bool> = BTreeMap::new();
    let mut plan = CostingPlan {
        lines: Vec::new(),
        pulled_in: Vec::new(),
        errors: BTreeMap::new(),
    };
    let mut pulled = std::collections::BTreeSet::new();
    let books = std::mem::take(&mut settled.books);
    for (pool, book) in &books {
        let only_check = check.contains(pool);
        if !chosen.is_empty() && !chosen.contains(&pool.0) {
            pulled.insert(book.code.clone());
        }
        if book.method == CostMethod::PeriodAverage && to != last_day_of_month(to) {
            if !only_check {
                return Err(AppError::bad_request(
                    "costing_not_month_end",
                    format!(
                        "Mặt hàng {} tính giá bình quân cuối kỳ: chỉ tính giá vốn đến ngày cuối tháng.",
                        book.code
                    ),
                ));
            }
            continue;
        }
        let costs = match &settled.costs[pool] {
            Ok(v) => v,
            Err(e) => {
                plan.errors
                    .entry(book.code.clone())
                    .or_insert_with(|| e.clone());
                continue;
            }
        };
        for m in book
            .moves
            .iter()
            .filter(|m| is_outflow(&m.kind) && !m.fixed_cost())
        {
            let cost = costs.get(&(m.id as u64)).copied().unwrap_or(0);
            match m.amount {
                Some(done) if done != cost => {
                    let open = days.open(c, m.date).await?;
                    if !open && only_check {
                        continue;
                    }
                    plan.errors.entry(book.code.clone()).or_insert_with(|| {
                        AppError::conflict(
                            "costing_changed",
                            format!(
                                "Giá vốn đã ghi sổ của {} ({}, kho {}) sẽ đổi từ {done} thành {cost} vì có phiếu nhập hoặc xuất chèn vào trước đó. Dùng Tính lại giá từ ngày {} để cập nhật{}.",
                                m.label(),
                                book.code,
                                m.warehouse,
                                d2s(m.date),
                                if open { "" } else { "; ngày đó đã khóa sổ nên phải mở khóa trước" }
                            ),
                        )
                    });
                    break;
                }
                Some(_) => {}
                None => {
                    let line = planned(c, &mut tracks, pool, m, cost).await?;
                    plan.lines.push(line);
                }
            }
        }
    }
    spread_errors(&mut plan, &books);
    plan.pulled_in = pulled.into_iter().collect();
    plan.lines.sort_by_key(|p| p.move_id);
    Ok(plan)
}

fn spread_errors(plan: &mut CostingPlan, books: &BTreeMap<Pool, Book>) {
    loop {
        let next = books.values().find_map(|b| {
            if plan.errors.contains_key(&b.code) {
                return None;
            }
            let from = b
                .sources(books)
                .find(|s| **s != b.code && plan.errors.contains_key(*s))?;
            Some((b.code.clone(), waiting(&b.code, from)))
        });
        match next {
            Some((code, e)) => plan.errors.insert(code, e),
            None => break,
        };
    }
    let CostingPlan { lines, errors, .. } = plan;
    lines.retain(|l| !errors.contains_key(&l.item));
}

async fn planned(
    c: &mut SqliteConnection,
    tracks: &mut BTreeMap<String, bool>,
    pool: &Pool,
    m: &MoveRow,
    cost: i64,
) -> Result<Planned, AppError> {
    let is_transfer = m.kind == "transfer_out";
    let mut pair_move_id = None;
    let debit = if is_transfer {
        let id = m
            .pair_move_id
            .ok_or_else(|| AppError::internal("phiếu chuyển kho thiếu dòng cặp"))?;
        pair_move_id = Some(id);
        move_by_id(c, id).await?.inventory_account
    } else if let Some(a) = &m.debit_account {
        a.clone()
    } else {
        sqlx::query_scalar("SELECT cogs_account FROM stock_item WHERE id = ?1")
            .bind(&pool.0)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?
    };
    let with_object = match tracks.get(&debit) {
        Some(v) => *v,
        None => {
            let v = tracks_object(c, &debit).await?;
            tracks.insert(debit.clone(), v);
            v
        }
    };
    Ok(Planned {
        move_id: m.id,
        date: m.date,
        item: m.item.clone(),
        warehouse: m.warehouse.clone(),
        inventory_account: pool.2.clone(),
        cogs_account: debit,
        qty: m.qty,
        object: m.doc_object.filter(|_| with_object),
        doc_no: m.doc_no.clone(),
        cost,
        is_transfer,
        pair_move_id,
        dims: if is_transfer {
            String::new()
        } else {
            m.dims.clone()
        },
    })
}

pub(crate) fn run_of(done: &CostingPlan, to: Date, voucher: Option<VoucherId>) -> CostingRun {
    let plan = &done.lines;
    let mut per: BTreeMap<(String, String), (usize, i64, usize, i64)> = BTreeMap::new();
    for p in plan {
        let e = per
            .entry((p.item.clone(), p.warehouse.clone()))
            .or_default();
        e.0 += 1;
        e.1 += p.cost;
        if p.is_transfer {
            e.2 += 1;
            e.3 += p.cost;
        }
    }
    CostingRun {
        to_date: d2s(to),
        voucher_id: voucher.map(|v| v.to_string()),
        issues_costed: plan.len(),
        total_cost: plan.iter().map(|p| p.cost).sum(),
        transfers_costed: plan.iter().filter(|p| p.is_transfer).count(),
        transfer_value: plan.iter().filter(|p| p.is_transfer).map(|p| p.cost).sum(),
        items: per
            .into_iter()
            .map(
                |((item, warehouse), (issues, cost, transfers, transfer_cost))| CostedItem {
                    item,
                    warehouse,
                    issues,
                    cost,
                    transfers,
                    transfer_cost,
                },
            )
            .collect(),
        pulled_in: done.pulled_in.clone(),
        errors: done
            .errors
            .iter()
            .map(|(item, e)| CostingError {
                item: item.clone(),
                code: e.code.to_owned(),
                message: e.message_vi.clone(),
            })
            .collect(),
    }
}
