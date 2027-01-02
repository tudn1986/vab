use super::*;
use std::collections::BTreeSet;

pub(super) struct Book {
    pub(super) code: String,
    pub(super) method: CostMethod,
    pub(super) moves: Vec<MoveRow>,
    waits: BTreeMap<i64, Pool>,
}

impl Book {
    pub(super) fn sources<'a>(
        &'a self,
        books: &'a BTreeMap<Pool, Book>,
    ) -> impl Iterator<Item = &'a String> {
        self.waits
            .values()
            .filter_map(|p| books.get(p).map(|b| &b.code))
    }
}

pub(super) type Costs = BTreeMap<u64, i64>;

pub(super) struct Settled {
    pub(super) books: BTreeMap<Pool, Book>,
    pub(super) costs: BTreeMap<Pool, Result<Costs, AppError>>,
    pub(super) resolved: BTreeMap<i64, i64>,
}

impl Settled {
    pub(super) fn inflow(&self, m: &MoveRow) -> i64 {
        m.amount
            .or_else(|| self.resolved.get(&m.id).copied())
            .unwrap_or(0)
    }
}

fn first_negative(moves: &[MoveRow]) -> Option<&MoveRow> {
    let mut run = Decimal::ZERO;
    for m in moves {
        if is_outflow(&m.kind) {
            run -= m.qty;
        } else {
            run += m.qty;
        }
        if run < Decimal::ZERO {
            return Some(m);
        }
    }
    None
}

fn explain(book: &Book, e: vab_domain::DomainError) -> AppError {
    let mut e = AppError::from(e);
    let wh = book.moves.first().map_or("", |m| m.warehouse.as_str());
    if e.message_vi.contains(vab_domain::costing::NEGATIVE_VALUE) {
        return AppError::conflict(
            "stock_value_negative",
            format!(
                "Mặt hàng {} ở kho {wh}: giá trị tồn âm trước một phiếu xuất, nên không tính được giá xuất. Xem Thẻ kho, tìm phiếu trả lại, giảm giá hoặc điều chỉnh ghi quá giá trị đang có rồi sửa hoặc hủy phiếu đó.",
                book.code
            ),
        );
    }
    let hint = first_negative(&book.moves).map_or_else(String::new, |m| {
        format!(
            " Kho {} thiếu hàng ở {}: hàng nhập sau hoặc cùng ngày nhưng xếp sau phiếu này. Kiểm tra ngày phiếu, hoặc sắp lại thứ tự phiếu trong ngày.",
            m.warehouse,
            m.label()
        )
    });
    e.message_vi = format!(
        "Mặt hàng {}: {}.{hint}",
        book.code,
        e.message_vi.trim_end_matches('.')
    );
    e
}

fn cost_book(book: &Book, known: &BTreeMap<i64, i64>) -> Result<Costs, vab_domain::DomainError> {
    let dated: Vec<DatedMovement> = book
        .moves
        .iter()
        .map(|m| DatedMovement {
            date: m.date,
            movement: Movement {
                seq: m.id as u64,
                flow: m.flow(known.get(&m.id).copied()),
            },
        })
        .collect();
    let booked: Costs = book
        .moves
        .iter()
        .filter(|m| is_outflow(&m.kind) && !m.fixed_cost())
        .filter_map(|m| m.amount.map(|a| (m.id as u64, a)))
        .collect();
    Ok(cost_history_booked(book.method, &dated, &booked)?
        .issues
        .into_iter()
        .map(|i| (i.seq, i.amount))
        .collect())
}

async fn open_book(c: &mut SqliteConnection, pool: &Pool, to: Date) -> Result<Book, AppError> {
    let (code, method): (String, String) =
        sqlx::query_as("SELECT code, method FROM stock_item WHERE id = ?1")
            .bind(&pool.0)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    let moves = history(c, &pool.0, &pool.1, &pool.2, to).await?;
    let mut waits = BTreeMap::new();
    for m in moves
        .iter()
        .filter(|m| m.kind == "transfer_in" && m.amount.is_none())
    {
        let from: Pool = sqlx::query_as(
            "SELECT o.item_id, o.warehouse_id, COALESCE(o.inventory_account, i.inventory_account) FROM stock_move m \
             JOIN stock_move o ON o.id = m.pair_move_id JOIN stock_item i ON i.id = o.item_id WHERE m.id = ?1",
        )
        .bind(m.id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::internal("phiếu chuyển kho thiếu dòng cặp"))?;
        waits.insert(m.id, from);
    }
    Ok(Book {
        code,
        method: CostMethod::parse(&method)?,
        moves,
        waits,
    })
}

pub(super) async fn settle(
    c: &mut SqliteConnection,
    pools: impl IntoIterator<Item = Pool>,
    to: Date,
) -> Result<Settled, AppError> {
    let mut books: BTreeMap<Pool, Book> = BTreeMap::new();
    let mut todo: Vec<Pool> = pools.into_iter().collect();
    while let Some(p) = todo.pop() {
        if let std::collections::btree_map::Entry::Vacant(slot) = books.entry(p) {
            let b = open_book(c, slot.key(), to).await?;
            todo.extend(b.waits.values().cloned());
            slot.insert(b);
        }
    }
    let mut out = Settled {
        books,
        costs: BTreeMap::new(),
        resolved: BTreeMap::new(),
    };
    let mut left: BTreeSet<Pool> = out.books.keys().cloned().collect();
    while !left.is_empty() {
        let ready: Vec<Pool> = left
            .iter()
            .filter(|p| out.books[*p].waits.values().all(|s| !left.contains(s)))
            .cloned()
            .collect();
        if ready.is_empty() {
            solve_ring(&mut out, &mut left);
            continue;
        }
        for p in ready {
            left.remove(&p);
            let r = cost_ready(c, &out, &p).await;
            if let Ok(costs) = &r {
                hand_over(&mut out.resolved, &out.books[&p], costs);
            }
            out.costs.insert(p, r);
        }
    }
    Ok(out)
}

fn hand_over(resolved: &mut BTreeMap<i64, i64>, book: &Book, costs: &Costs) {
    for m in &book.moves {
        if m.kind == "transfer_out"
            && m.amount.is_none()
            && let (Some(into), Some(v)) = (m.pair_move_id, costs.get(&(m.id as u64)))
        {
            resolved.insert(into, *v);
        }
    }
}

async fn cost_ready(c: &mut SqliteConnection, s: &Settled, pool: &Pool) -> Result<Costs, AppError> {
    let book = &s.books[pool];
    for (id, from) in &book.waits {
        if !s.resolved.contains_key(id) {
            return Err(waiting(&book.code, &s.books[from].code));
        }
    }
    if book.method == CostMethod::Specific {
        return specific_costs(c, &book.moves).await;
    }
    cost_book(book, &s.resolved).map_err(|e| explain(book, e))
}

fn solve_ring(s: &mut Settled, left: &mut BTreeSet<Pool>) {
    let mut ring = left.clone();
    loop {
        let needed: BTreeSet<&Pool> = ring
            .iter()
            .flat_map(|p| s.books[p].waits.values())
            .collect();
        let next: BTreeSet<Pool> = ring
            .iter()
            .filter(|p| needed.contains(p))
            .cloned()
            .collect();
        if next.len() == ring.len() {
            break;
        }
        ring = next;
    }
    let mut joined: BTreeSet<Pool> = ring.iter().take(1).cloned().collect();
    loop {
        let more: Vec<Pool> = ring
            .iter()
            .filter(|p| !joined.contains(p))
            .filter(|p| {
                s.books[*p].waits.values().any(|x| joined.contains(x))
                    || joined
                        .iter()
                        .any(|j| s.books[j].waits.values().any(|x| x == *p))
            })
            .cloned()
            .collect();
        if more.is_empty() {
            break;
        }
        joined.extend(more);
    }
    let ring = joined;
    for p in &ring {
        left.remove(p);
    }
    let mut guess: BTreeMap<i64, i64> = ring
        .iter()
        .flat_map(|p| s.books[p].waits.keys())
        .filter(|id| !s.resolved.contains_key(id))
        .map(|id| (*id, 0))
        .collect();
    let mut answer: Option<BTreeMap<Pool, Costs>> = None;
    for _ in 0..2_000 {
        let mut known = s.resolved.clone();
        known.extend(guess.iter().map(|(k, v)| (*k, *v)));
        let mut next = BTreeMap::new();
        let mut costs = BTreeMap::new();
        for p in &ring {
            let book = &s.books[p];
            match cost_book(book, &known) {
                Ok(v) => {
                    hand_over(&mut next, book, &v);
                    costs.insert(p.clone(), v);
                }
                Err(e) => {
                    let bad = explain(book, e);
                    for q in &ring {
                        let err = if q == p {
                            bad.clone()
                        } else {
                            waiting(&s.books[q].code, &book.code)
                        };
                        s.costs.insert(q.clone(), Err(err));
                    }
                    return;
                }
            }
        }
        next.retain(|id, _| guess.contains_key(id));
        if next == guess {
            answer = Some(costs);
            break;
        }
        guess = next;
    }
    match answer {
        Some(costs) => {
            for (p, v) in costs {
                hand_over(&mut s.resolved, &s.books[&p], &v);
                s.costs.insert(p, Ok(v));
            }
        }
        None => {
            for p in &ring {
                let code = &s.books[p].code;
                let e = AppError::conflict(
                    "transfer_cycle",
                    format!(
                        "Không tính được giá vốn của {code}: các kho chuyển vòng cho nhau trong kỳ và giá không hội tụ. Hãy tính giá vốn riêng cho từng đợt chuyển, theo đúng thứ tự thời gian."
                    ),
                );
                s.costs.insert(p.clone(), Err(e));
            }
        }
    }
}

pub(super) fn waiting(code: &str, source: &str) -> AppError {
    let msg = if code == source {
        format!(
            "{code}: một kho nhận hàng chuyển từ kho khác chưa tính được giá vốn. Hãy xử lý kho xuất trước."
        )
    } else {
        format!("{code} nhận hàng từ {source} chưa tính giá vốn. Hãy tính cả {source}.")
    };
    AppError::conflict("transfer_source_uncosted", msg)
}

pub(crate) async fn pools_closing(
    c: &mut SqliteConnection,
    pools: &[Pool],
    to: Date,
) -> Result<Vec<(Decimal, Result<i64, AppError>)>, AppError> {
    let s = settle(c, pools.iter().cloned(), to).await?;
    let mut out = Vec::with_capacity(pools.len());
    for p in pools {
        let (mut q, mut v) = (Decimal::ZERO, 0i64);
        let costs = &s.costs[p];
        for m in &s.books[p].moves {
            if is_outflow(&m.kind) {
                q -= m.qty;
                let cost = costs.as_ref().ok().and_then(|c| c.get(&(m.id as u64)));
                v -= m.amount.or(cost.copied()).unwrap_or(0);
            } else {
                q += m.qty;
                v += s.inflow(m);
            }
        }
        out.push((q, costs.as_ref().map(|_| v).map_err(Clone::clone)));
    }
    Ok(out)
}
