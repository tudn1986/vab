use super::*;
use std::collections::BTreeSet;
use vab_app::trade::{TradeDims, TradeInput};

type LinkRow = (i64, Option<Vec<u8>>, Option<i64>, i64);
type SourceRow = (
    i64,
    Option<Vec<u8>>,
    Option<i64>,
    i64,
    String,
    String,
    String,
    String,
);
type IssuedRow = (
    i64,
    String,
    String,
    String,
    i64,
    i64,
    String,
    String,
    String,
    String,
);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Src {
    Voucher(Uuid),
    Slip(i64),
}

impl Src {
    pub(crate) fn parse(key: &str) -> Result<Src, AppError> {
        let key = key.trim();
        let wrong = || bad(format!("Khóa phiếu nhập không hợp lệ: {key}"));
        let (k, rest) = key.split_at_checked(1).ok_or_else(wrong)?;
        match k {
            "v" => Ok(Src::Voucher(Uuid::parse_str(rest).map_err(|_| wrong())?)),
            "d" => Ok(Src::Slip(rest.parse().map_err(|_| wrong())?)),
            _ => Err(wrong()),
        }
    }

    pub(crate) fn key(&self) -> String {
        match self {
            Src::Voucher(v) => format!("v{v}"),
            Src::Slip(d) => format!("d{d}"),
        }
    }

    fn voucher(&self) -> Option<Vec<u8>> {
        match self {
            Src::Voucher(v) => Some(v.as_bytes().to_vec()),
            Src::Slip(_) => None,
        }
    }

    fn slip(&self) -> Option<i64> {
        match self {
            Src::Slip(d) => Some(*d),
            Src::Voucher(_) => None,
        }
    }

    fn from_row(voucher: Option<Vec<u8>>, doc: Option<i64>) -> Result<Src, AppError> {
        match (voucher, doc) {
            (Some(v), _) => Ok(Src::Voucher(uuid_of(&v)?)),
            (None, Some(d)) => Ok(Src::Slip(d)),
            _ => Err(AppError::internal("liên kết phiếu xuất thiếu phiếu nguồn")),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RecvLine {
    pub(crate) line: i64,
    pub(crate) move_id: i64,
    pub(crate) item_id: Vec<u8>,
    pub(crate) item: String,
    pub(crate) item_name: String,
    pub(crate) unit: String,
    pub(crate) method: String,
    pub(crate) warehouse_id: Vec<u8>,
    pub(crate) warehouse: String,
    pub(crate) warehouse_name: String,
    pub(crate) account: String,
    pub(crate) date: Date,
    pub(crate) qty: Decimal,
    pub(crate) amount: Option<i64>,
    pub(crate) lot_no: String,
    pub(crate) expiry: Option<String>,
}

pub(crate) struct SrcInfo {
    pub(crate) kind: &'static str,
    pub(crate) doc_no: String,
    pub(crate) active: bool,
    pub(crate) partner: String,
    pub(crate) partner_name: String,
    pub(crate) lines: Vec<RecvLine>,
    pub(crate) trade: Option<TradeInput>,
}

const MOVE_COLS: &str = "SELECT m.id, m.item_id, m.warehouse_id, COALESCE(m.inventory_account, i.inventory_account) AS acct, \
     m.move_date, m.qty, m.amount, m.lot_no, m.expiry, i.code AS item, i.name AS item_name, i.unit, i.method, \
     w.code AS wcode, w.name AS wname FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
     JOIN warehouse w ON w.id = m.warehouse_id";

fn read_recv(r: &sqlx::sqlite::SqliteRow, line: i64) -> Result<RecvLine, AppError> {
    Ok(RecvLine {
        line,
        move_id: col(r, "id")?,
        item_id: col(r, "item_id")?,
        item: col(r, "item")?,
        item_name: col(r, "item_name")?,
        unit: col(r, "unit")?,
        method: col(r, "method")?,
        warehouse_id: col(r, "warehouse_id")?,
        warehouse: col(r, "wcode")?,
        warehouse_name: col(r, "wname")?,
        account: col(r, "acct")?,
        date: s2d(&col::<String>(r, "move_date")?)?,
        qty: dec(&col::<String>(r, "qty")?)?,
        amount: col(r, "amount")?,
        lot_no: col(r, "lot_no")?,
        expiry: col(r, "expiry")?,
    })
}

pub(crate) async fn load_src(c: &mut SqliteConnection, src: &Src) -> Result<SrcInfo, AppError> {
    match src {
        Src::Voucher(v) => {
            let vb = v.as_bytes().to_vec();
            let r = sqlx::query(
                "SELECT t.kind, t.doc_date, v.voucher_no, v.status, v.reversed_by, o.code AS pcode, o.name AS pname \
                 FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id JOIN accounting_object o ON o.id = t.partner_id \
                 WHERE t.voucher_id = ?1",
            )
            .bind(&vb)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("chứng từ mua hàng"))?;
            if col::<String>(&r, "kind")? != "purchase" {
                return Err(bad(
                    "Chỉ chứng từ mua hàng mới là phiếu nhập để lấy hàng lập phiếu xuất.",
                ));
            }
            let status: String = col(&r, "status")?;
            let reversed: Option<Vec<u8>> = col(&r, "reversed_by")?;
            let moves = sqlx::query(crate::sqlsafe::sql(&[
                MOVE_COLS,
                " WHERE m.voucher_id = ?1 AND m.kind = 'receipt' AND m.adjust_of IS NULL ORDER BY m.id",
            ]))
            .bind(&vb)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let trade: Option<TradeInput> = sqlx::query_scalar::<_, String>(
                "SELECT input FROM trade_input WHERE voucher_id = ?1",
            )
            .bind(&vb)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .and_then(|j| serde_json::from_str(&j).ok());
            let numbers = trade
                .as_ref()
                .map(crate::trade::stock_line_numbers)
                .filter(|n| n.len() == moves.len());
            let mut lines = Vec::with_capacity(moves.len());
            for (k, m) in moves.iter().enumerate() {
                let n = numbers.as_ref().map_or(k + 1, |n| n[k]);
                lines.push(read_recv(m, i64::try_from(n).unwrap_or(0))?);
            }
            Ok(SrcInfo {
                kind: "purchase",
                doc_no: col(&r, "voucher_no")?,
                active: status == "posted" && reversed.is_none(),
                partner: col(&r, "pcode")?,
                partner_name: col(&r, "pname")?,
                lines,
                trade: numbers.is_some().then_some(trade).flatten(),
            })
        }
        Src::Slip(d) => {
            let r = sqlx::query(
                "SELECT d.kind, d.doc_no, d.doc_date, d.status, o.code AS pcode, o.name AS pname FROM stock_doc d \
                 LEFT JOIN accounting_object o ON o.id = d.object_id WHERE d.id = ?1",
            )
            .bind(d)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("phiếu nhập kho"))?;
            if col::<String>(&r, "kind")? != "receipt" {
                return Err(bad("Chỉ phiếu nhập kho mới là phiếu nhập để lấy hàng."));
            }
            let moves = sqlx::query(crate::sqlsafe::sql(&[
                MOVE_COLS,
                " WHERE m.doc_id = ?1 AND m.kind = 'receipt' ORDER BY m.id",
            ]))
            .bind(d)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let mut lines = Vec::with_capacity(moves.len());
            for (k, m) in moves.iter().enumerate() {
                lines.push(read_recv(m, i64::try_from(k + 1).unwrap_or(0))?);
            }
            let text = |k: &str| -> Result<String, AppError> {
                Ok(col::<Option<String>>(&r, k)?.unwrap_or_default())
            };
            Ok(SrcInfo {
                kind: "slip",
                doc_no: col(&r, "doc_no")?,
                active: col::<String>(&r, "status")? == "posted",
                partner: text("pcode")?,
                partner_name: text("pname")?,
                lines,
                trade: None,
            })
        }
    }
}

pub(crate) struct Link {
    pub(crate) line_no: usize,
    pub(crate) src: Src,
    pub(crate) source_line: i64,
    pub(crate) item_id: Vec<u8>,
    pub(crate) qty: Decimal,
}

fn vn(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

fn at(n: usize, msg: impl Into<String>) -> AppError {
    bad(format!("Dòng {n}: {}", msg.into()))
}

pub(crate) async fn resolve(
    c: &mut SqliteConnection,
    input: &StockDocInput,
) -> Result<Vec<Link>, AppError> {
    let mut out = Vec::new();
    if input.lines.iter().all(|l| l.source.is_none()) {
        return Ok(out);
    }
    if input.kind != "issue" {
        return Err(bad(
            "Chỉ phiếu xuất kho mới lấy hàng từ phiếu nhập. Phiếu chuyển kho từ phiếu nhập chưa có.",
        ));
    }
    let (wh, _) = warehouse_by_code(c, &input.warehouse).await?;
    let mut cache: BTreeMap<Src, SrcInfo> = BTreeMap::new();
    for (i, l) in input.lines.iter().enumerate() {
        let Some(s) = &l.source else { continue };
        let n = i + 1;
        let src = Src::parse(&s.key).map_err(|e| at(n, e.message_vi))?;
        if !cache.contains_key(&src) {
            let info = load_src(c, &src).await.map_err(|e| at(n, e.message_vi))?;
            cache.insert(src.clone(), info);
        }
        let info = &cache[&src];
        if !info.active {
            return Err(at(
                n,
                format!(
                    "phiếu nhập {} chưa ghi sổ hoặc đã hủy, không lấy hàng từ đó được.",
                    info.doc_no
                ),
            ));
        }
        let r = info
            .lines
            .iter()
            .find(|r| r.line == s.line)
            .ok_or_else(|| {
                at(
                    n,
                    format!(
                        "phiếu nhập {} không có dòng hàng nhập kho ở dòng {}.",
                        info.doc_no, s.line
                    ),
                )
            })?;
        if r.item != l.item.trim() {
            return Err(at(
                n,
                format!(
                    "dòng {} của phiếu {} là mặt hàng {}, không phải {}.",
                    s.line,
                    info.doc_no,
                    r.item,
                    l.item.trim()
                ),
            ));
        }
        if r.warehouse_id != wh {
            return Err(at(
                n,
                format!(
                    "hàng nhập vào kho {} (phiếu {}), khác kho {} của phiếu xuất. Một phiếu xuất chỉ một kho: lập phiếu riêng cho từng kho.",
                    r.warehouse,
                    info.doc_no,
                    input.warehouse.trim()
                ),
            ));
        }
        if r.account.starts_with("151") {
            return Err(at(
                n,
                format!(
                    "hàng của phiếu {} còn đi đường (TK {}). Nhập kho hàng về trước rồi mới xuất.",
                    info.doc_no, r.account
                ),
            ));
        }
        if input.date < r.date {
            return Err(at(
                n,
                format!(
                    "ngày xuất {} trước ngày nhập {} của phiếu {}. Đổi ngày phiếu xuất hoặc bỏ dòng này.",
                    vn(input.date),
                    vn(r.date),
                    info.doc_no
                ),
            ));
        }
        let qty = parse_qty(&l.qty).map_err(|e| at(n, e.message_vi))?;
        out.push(Link {
            line_no: n,
            src,
            source_line: s.line,
            item_id: r.item_id.clone(),
            qty,
        });
    }
    Ok(out)
}

pub(crate) async fn save(
    c: &mut SqliteConnection,
    doc: i64,
    links: &[Link],
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM stock_doc_line_source WHERE doc_id = ?1")
        .bind(doc)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for l in links {
        sqlx::query(
            "INSERT INTO stock_doc_line_source (doc_id, line_no, source_voucher, source_doc, source_line, item_id, qty) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(doc)
        .bind(i64::try_from(l.line_no).unwrap_or(0))
        .bind(l.src.voucher())
        .bind(l.src.slip())
        .bind(l.source_line)
        .bind(&l.item_id)
        .bind(l.qty.normalize().to_string())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn attach(
    c: &mut SqliteConnection,
    doc: i64,
    input: &mut StockDocInput,
) -> Result<(), AppError> {
    for l in &mut input.lines {
        l.source = None;
    }
    let rows: Vec<LinkRow> = sqlx::query_as(
        "SELECT line_no, source_voucher, source_doc, source_line FROM stock_doc_line_source WHERE doc_id = ?1",
    )
    .bind(doc)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (n, v, d, line) in rows {
        let Some(l) = usize::try_from(n - 1)
            .ok()
            .and_then(|i| input.lines.get_mut(i))
        else {
            continue;
        };
        l.source = Some(StockLineSource {
            key: Src::from_row(v, d)?.key(),
            line,
        });
    }
    Ok(())
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Used {
    pub(crate) issued: Decimal,
    pub(crate) drafted: Decimal,
}

pub(crate) async fn used_of(
    c: &mut SqliteConnection,
    src: &Src,
    except: Option<i64>,
) -> Result<BTreeMap<i64, Used>, AppError> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT l.source_line, l.qty, d.status FROM stock_doc_line_source l JOIN stock_doc d ON d.id = l.doc_id \
         WHERE ((?1 IS NOT NULL AND l.source_voucher = ?1) OR (?2 IS NOT NULL AND l.source_doc = ?2)) \
         AND d.status IN ('draft','posted') AND (?3 IS NULL OR l.doc_id <> ?3)",
    )
    .bind(src.voucher())
    .bind(src.slip())
    .bind(except)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: BTreeMap<i64, Used> = BTreeMap::new();
    for (line, qty, status) in rows {
        let q = dec(&qty)?;
        let e = out.entry(line).or_default();
        if status == "posted" {
            e.issued += q;
        } else {
            e.drafted += q;
        }
    }
    Ok(out)
}

pub(crate) async fn sources_of(
    c: &mut SqliteConnection,
    doc: i64,
) -> Result<Vec<StockLinkView>, AppError> {
    let rows: Vec<SourceRow> =
        sqlx::query_as(
            "SELECT l.line_no, l.source_voucher, l.source_doc, l.source_line, l.qty, i.code, i.name, i.unit \
             FROM stock_doc_line_source l JOIN stock_item i ON i.id = l.item_id WHERE l.doc_id = ?1 ORDER BY l.line_no",
        )
        .bind(doc)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut order: Vec<Src> = Vec::new();
    let mut by: BTreeMap<Src, Vec<StockLinkLine>> = BTreeMap::new();
    for (line, v, d, source_line, qty, item, item_name, unit) in rows {
        let src = Src::from_row(v, d)?;
        let e = by.entry(src.clone()).or_default();
        if e.is_empty() {
            order.push(src);
        }
        e.push(StockLinkLine {
            line,
            source_line,
            item,
            item_name,
            unit,
            qty: dec(&qty)?.normalize().to_string(),
        });
    }
    let mut out = Vec::with_capacity(order.len());
    for src in order {
        let lines = by.remove(&src).unwrap_or_default();
        let (doc_no, date, status, source) = head_of(c, &src).await?;
        out.push(StockLinkView {
            key: src.key(),
            doc_no,
            date,
            status,
            source: source.to_owned(),
            lines,
        });
    }
    Ok(out)
}

async fn head_of(
    c: &mut SqliteConnection,
    src: &Src,
) -> Result<(String, String, String, &'static str), AppError> {
    match src {
        Src::Voucher(v) => {
            let r: Option<(String, String, String, Option<Vec<u8>>)> = sqlx::query_as(
                "SELECT v.voucher_no, t.doc_date, v.status, v.reversed_by FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id \
                 WHERE t.voucher_id = ?1",
            )
            .bind(v.as_bytes().to_vec())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let (no, date, status, rev) =
                r.ok_or_else(|| AppError::not_found("chứng từ mua hàng"))?;
            let st = if status == "posted" && rev.is_none() {
                "posted"
            } else {
                "draft"
            };
            Ok((no, date, st.to_owned(), "purchase"))
        }
        Src::Slip(d) => {
            let (no, date, status): (String, String, String) =
                sqlx::query_as("SELECT doc_no, doc_date, status FROM stock_doc WHERE id = ?1")
                    .bind(d)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            Ok((no, date, status, "slip"))
        }
    }
}

pub(crate) async fn issued_of(
    c: &mut SqliteConnection,
    src: &Src,
) -> Result<Vec<StockLinkView>, AppError> {
    let rows: Vec<IssuedRow> =
        sqlx::query_as(
            "SELECT d.id, d.doc_no, d.doc_date, d.status, l.line_no, l.source_line, l.qty, i.code, i.name, i.unit \
             FROM stock_doc_line_source l JOIN stock_doc d ON d.id = l.doc_id JOIN stock_item i ON i.id = l.item_id \
             WHERE ((?1 IS NOT NULL AND l.source_voucher = ?1) OR (?2 IS NOT NULL AND l.source_doc = ?2)) \
             AND d.status IN ('draft','posted') ORDER BY d.doc_date, d.id, l.line_no",
        )
        .bind(src.voucher())
        .bind(src.slip())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut out: Vec<(i64, StockLinkView)> = Vec::new();
    for (id, doc_no, date, status, line, source_line, qty, item, item_name, unit) in rows {
        if out.last().is_none_or(|(i, _)| *i != id) {
            out.push((
                id,
                StockLinkView {
                    key: format!("d{id}"),
                    doc_no,
                    date,
                    status,
                    source: "slip".into(),
                    lines: Vec::new(),
                },
            ));
        }
        if let Some((_, v)) = out.last_mut() {
            v.lines.push(StockLinkLine {
                line,
                source_line,
                item,
                item_name,
                unit,
                qty: dec(&qty)?.normalize().to_string(),
            });
        }
    }
    Ok(out.into_iter().map(|(_, v)| v).collect())
}

pub(crate) async fn of_key(
    c: &mut SqliteConnection,
    key: &str,
) -> Result<(Vec<StockLinkView>, Vec<StockLinkView>), AppError> {
    let Ok(src) = Src::parse(key) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let sources = match &src {
        Src::Slip(d) => sources_of(c, *d).await?,
        Src::Voucher(_) => Vec::new(),
    };
    Ok((sources, issued_of(c, &src).await?))
}

pub(crate) async fn drop_links_to(
    c: &mut SqliteConnection,
    src: &Src,
) -> Result<Vec<String>, AppError> {
    let nos: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT d.doc_no FROM stock_doc_line_source l JOIN stock_doc d ON d.id = l.doc_id \
         WHERE ((?1 IS NOT NULL AND l.source_voucher = ?1) OR (?2 IS NOT NULL AND l.source_doc = ?2)) \
         AND d.status IN ('draft','posted') ORDER BY d.doc_no",
    )
    .bind(src.voucher())
    .bind(src.slip())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    sqlx::query(
        "DELETE FROM stock_doc_line_source WHERE (?1 IS NOT NULL AND source_voucher = ?1) OR (?2 IS NOT NULL AND source_doc = ?2)",
    )
    .bind(src.voucher())
    .bind(src.slip())
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(nos)
}

pub(crate) async fn issued_nos(c: &mut SqliteConnection, src: &Src) -> Result<String, AppError> {
    let nos: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT d.doc_no FROM stock_doc_line_source l JOIN stock_doc d ON d.id = l.doc_id \
         WHERE ((?1 IS NOT NULL AND l.source_voucher = ?1) OR (?2 IS NOT NULL AND l.source_doc = ?2)) \
         AND d.status IN ('draft','posted') ORDER BY d.doc_no",
    )
    .bind(src.voucher())
    .bind(src.slip())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(nos.join(", "))
}

pub(crate) async fn relink(c: &mut SqliteConnection, src: &Src) -> Result<Vec<String>, AppError> {
    let rows: Vec<(i64, i64, i64, Vec<u8>, String)> = sqlx::query_as(
        "SELECT l.doc_id, l.line_no, l.source_line, l.item_id, d.doc_no FROM stock_doc_line_source l JOIN stock_doc d ON d.id = l.doc_id \
         WHERE ((?1 IS NOT NULL AND l.source_voucher = ?1) OR (?2 IS NOT NULL AND l.source_doc = ?2)) \
         AND d.status IN ('draft','posted') ORDER BY l.doc_id, l.line_no",
    )
    .bind(src.voucher())
    .bind(src.slip())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let info = load_src(c, src).await?;
    let mut notes = Vec::new();
    for (doc, line_no, source_line, item_id, doc_no) in rows {
        let here = info
            .lines
            .iter()
            .find(|r| r.line == source_line)
            .is_some_and(|r| r.item_id == item_id);
        if here {
            continue;
        }
        let same: Vec<&RecvLine> = info.lines.iter().filter(|r| r.item_id == item_id).collect();
        let name: String = sqlx::query_scalar("SELECT code FROM stock_item WHERE id = ?1")
            .bind(&item_id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        if let [only] = same.as_slice() {
            sqlx::query("UPDATE stock_doc_line_source SET source_line = ?3 WHERE doc_id = ?1 AND line_no = ?2")
                .bind(doc)
                .bind(line_no)
                .bind(only.line)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            notes.push(format!(
                "Dòng {line_no} ({name}) của phiếu xuất {doc_no} nay lấy từ dòng {} của {} (trước là dòng {source_line}).",
                only.line, info.doc_no
            ));
        } else {
            sqlx::query("DELETE FROM stock_doc_line_source WHERE doc_id = ?1 AND line_no = ?2")
                .bind(doc)
                .bind(line_no)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            notes.push(format!(
                "Dòng {line_no} ({name}) của phiếu xuất {doc_no} mất liên kết với {}: {}. Phiếu xuất giữ nguyên.",
                info.doc_no,
                if same.is_empty() {
                    "không còn dòng nhập nào của mặt hàng này"
                } else {
                    "mặt hàng nằm ở nhiều dòng nhập, không biết lấy dòng nào"
                }
            ));
        }
    }
    Ok(notes)
}

pub(crate) async fn over_notes(
    c: &mut SqliteConnection,
    src: &Src,
) -> Result<Vec<String>, AppError> {
    let used = used_of(c, src, None).await?;
    if used.values().all(|u| u.issued.is_zero()) {
        return Ok(Vec::new());
    }
    let info = load_src(c, src).await?;
    let mut out = Vec::new();
    for r in &info.lines {
        let Some(u) = used.get(&r.line) else { continue };
        if u.issued > r.qty {
            out.push(format!(
                "{} dòng {}: số nhập nay là {}, thấp hơn {} đã xuất qua các phiếu xuất. Kho vẫn đủ hàng nên VAB cho sửa; xem lại các phiếu xuất ({}).",
                info.doc_no,
                r.line,
                r.qty.normalize(),
                u.issued.normalize(),
                issued_nos(c, src).await?
            ));
        }
    }
    Ok(out)
}

pub(crate) async fn ensure_after_edit(
    c: &mut SqliteConnection,
    src: &Src,
    pools: &[(Vec<u8>, Vec<u8>, String)],
) -> Result<(), AppError> {
    let mut seen: BTreeSet<(Vec<u8>, Vec<u8>, String)> = BTreeSet::new();
    for p in pools {
        if !seen.insert(p.clone()) {
            continue;
        }
        let (item, wh, account) = p;
        if crate::stock::goes_negative(c, item, wh, account, None).await? {
            let (code, kho): (String, String) = sqlx::query_as(
                "SELECT i.code, w.code FROM stock_item i, warehouse w WHERE i.id = ?1 AND w.id = ?2",
            )
            .bind(item)
            .bind(wh)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let nos = issued_nos(c, src).await?;
            let see = if nos.is_empty() {
                "Hãy sửa hoặc hủy phiếu xuất lấy hàng này trước.".to_owned()
            } else {
                format!("Phiếu xuất liên kết cần xem: {nos}. Hãy sửa hoặc hủy các phiếu đó trước.")
            };
            return Err(AppError::conflict(
                "would_go_negative",
                format!(
                    "Sửa như vậy làm {code} ở kho {kho} (TK {account}) âm ở một phiếu xuất sau đó. {see}"
                ),
            ));
        }
    }
    Ok(())
}

async fn dims_of_source(c: &mut SqliteConnection, info: &SrcInfo, line: i64) -> vab_domain::Dims {
    let Some(t) = &info.trade else {
        return vab_domain::Dims::default();
    };
    let d: Option<&TradeDims> = usize::try_from(line - 1)
        .ok()
        .and_then(|i| t.lines.get(i))
        .map(|l| &l.dims);
    match d {
        Some(d) => crate::purchase::dims_of_line(c, d)
            .await
            .unwrap_or_default(),
        None => vab_domain::Dims::default(),
    }
}

fn dstr(d: Decimal) -> String {
    d.normalize().to_string()
}

impl Db {
    pub(crate) async fn stock_issue_sources(
        &self,
        actor: &Actor,
        q: &IssueSourceQuery,
    ) -> Result<Vec<IssueSourceRow>, AppError> {
        let price_ok = actor.has(Function::Purchase, Action::USE);
        let mut c = self.read().await?;
        let c = &mut *c;
        let mut keys: Vec<Src> = Vec::new();
        for k in &q.keys {
            keys.push(Src::parse(k)?);
        }
        if keys.is_empty() {
            if let (Some(f), Some(t)) = (q.from, q.to)
                && f > t
            {
                return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
            }
            let from = q.from.map(d2s);
            let to = q.to.map(d2s);
            let vs: Vec<Vec<u8>> = sqlx::query_scalar(
                "SELECT DISTINCT m.voucher_id FROM stock_move m JOIN trade_doc t ON t.voucher_id = m.voucher_id \
                 JOIN voucher v ON v.id = m.voucher_id \
                 WHERE t.kind = 'purchase' AND m.kind = 'receipt' AND m.adjust_of IS NULL AND v.status = 'posted' AND v.reversed_by IS NULL \
                 AND (?1 IS NULL OR m.move_date >= ?1) AND (?2 IS NULL OR m.move_date <= ?2) ORDER BY m.move_date DESC LIMIT 400",
            )
            .bind(&from)
            .bind(&to)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            for v in vs {
                keys.push(Src::Voucher(uuid_of(&v)?));
            }
            let ds: Vec<i64> = sqlx::query_scalar(
                "SELECT d.id FROM stock_doc d WHERE d.kind = 'receipt' AND d.status = 'posted' \
                 AND (?1 IS NULL OR d.doc_date >= ?1) AND (?2 IS NULL OR d.doc_date <= ?2) ORDER BY d.doc_date DESC, d.id DESC LIMIT 400",
            )
            .bind(&from)
            .bind(&to)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            keys.extend(ds.into_iter().map(Src::Slip));
        }
        let want_wh = some(q.warehouse.as_deref());
        let want_partner = some(q.partner.as_deref());
        let want_item = some(q.item.as_deref());
        let mut rows: Vec<IssueSourceRow> = Vec::new();
        let mut free_cache: BTreeMap<(Vec<u8>, Vec<u8>, String, String), Decimal> = BTreeMap::new();
        for src in keys {
            let info = match load_src(c, &src).await {
                Ok(i) => i,
                Err(e) if e.code == "not_found" || e.code == "invalid_input" => continue,
                Err(e) => return Err(e),
            };
            if !info.active || info.lines.is_empty() {
                continue;
            }
            if want_partner.is_some_and(|p| info.partner != p) {
                continue;
            }
            let used = used_of(c, &src, q.except_doc).await?;
            for r in &info.lines {
                if want_wh.is_some_and(|w| r.warehouse != w)
                    || want_item.is_some_and(|i| r.item != i)
                {
                    continue;
                }
                let u = used.get(&r.line).copied().unwrap_or_default();
                let remaining = (r.qty - u.issued).max(Decimal::ZERO);
                if q.only_open && remaining.is_zero() {
                    continue;
                }
                let over = (u.issued - r.qty).max(Decimal::ZERO);
                let day = q.as_of.unwrap_or(r.date);
                let k = (
                    r.item_id.clone(),
                    r.warehouse_id.clone(),
                    r.account.clone(),
                    d2s(day),
                );
                let free = match free_cache.get(&k) {
                    Some(f) => *f,
                    None => {
                        let (free, _) = crate::stock::available_at(
                            c,
                            &r.item_id,
                            &r.warehouse_id,
                            &r.account,
                            day,
                        )
                        .await?;
                        free_cache.insert(k, free);
                        free
                    }
                };
                let available = free.max(Decimal::ZERO);
                let suggest = (remaining - u.drafted).max(Decimal::ZERO).min(available);
                let blocked = if r.account.starts_with("151") {
                    "Hàng còn đi đường (TK 151): nhập kho hàng về trước rồi mới xuất.".to_owned()
                } else {
                    String::new()
                };
                let dims = dims_of_source(c, &info, r.line).await;
                rows.push(IssueSourceRow {
                    key: src.key(),
                    source: info.kind.to_owned(),
                    doc_no: info.doc_no.clone(),
                    date: d2s(r.date),
                    line: r.line,
                    partner: if price_ok {
                        info.partner.clone()
                    } else {
                        String::new()
                    },
                    partner_name: if price_ok {
                        info.partner_name.clone()
                    } else {
                        String::new()
                    },
                    item: r.item.clone(),
                    item_name: r.item_name.clone(),
                    unit: r.unit.clone(),
                    method: r.method.clone(),
                    warehouse: r.warehouse.clone(),
                    warehouse_name: r.warehouse_name.clone(),
                    account: r.account.clone(),
                    lot_no: r.lot_no.clone(),
                    expiry: r.expiry.clone(),
                    received: dstr(r.qty),
                    issued: dstr(u.issued),
                    drafted: dstr(u.drafted),
                    remaining: dstr(remaining),
                    over: dstr(over),
                    available: dstr(available),
                    suggest: dstr(suggest),
                    unit_price: if price_ok {
                        r.amount.map(|a| share(a, Decimal::ONE, r.qty))
                    } else {
                        None
                    },
                    amount: if price_ok { r.amount } else { None },
                    receipt_move_id: r.move_id,
                    dims,
                    blocked,
                });
            }
        }
        rows.sort_by(|a, b| {
            b.date
                .cmp(&a.date)
                .then_with(|| b.doc_no.cmp(&a.doc_no))
                .then_with(|| a.line.cmp(&b.line))
        });
        rows.truncate(2000);
        Ok(rows)
    }
}
