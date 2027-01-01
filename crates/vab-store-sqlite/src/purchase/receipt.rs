use super::foreign::{Fx, fx_of, post_voucher_fx};
use super::*;
use crate::trade::partner_by_code;
use crate::{audit, in_tx};
use std::collections::{BTreeMap, BTreeSet};
use vab_app::stock::StockCancelInput;

struct Source {
    vid: VoucherId,
    no: String,
    date: Date,
    lines: Vec<SrcLine>,
    currency: String,
    rate: String,
}

async fn doc_rate(
    c: &mut SqliteConnection,
    vid: VoucherId,
    currency: &str,
) -> Result<String, AppError> {
    if currency.is_empty() {
        return Ok(String::new());
    }
    let r: Option<String> = sqlx::query_scalar("SELECT exchange_rate FROM voucher WHERE id = ?1")
        .bind(vid_bytes(vid))
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok(r.unwrap_or_default())
}

fn base_of(l: &SrcLine, fx: Option<&Fx>, same_rate: bool) -> Result<i64, AppError> {
    match (fx, l.original) {
        (Some(f), Some(o)) if !same_rate => f.vnd(o),
        _ => Ok(l.base),
    }
}

async fn source_of(
    c: &mut SqliteConnection,
    vid: VoucherId,
    partner: ObjectId,
    partner_code: &str,
) -> Result<Source, AppError> {
    let r: Option<(String, Vec<u8>, String, String, String)> = sqlx::query_as(
        "SELECT kind, partner_id, doc_date, invoice_no, currency FROM trade_doc WHERE voucher_id = ?1",
    )
    .bind(vid_bytes(vid))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let (kind, pid, date, invoice_no, currency) =
        r.ok_or_else(|| AppError::not_found("chứng từ mua hàng"))?;
    let (no, active) = voucher_state(c, vid).await?;
    if kind != "purchase" {
        return Err(bad(format!("Chứng từ {no} không phải chứng từ mua hàng.")));
    }
    let no_invoice: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM trade_input WHERE voucher_id = ?1 AND json_extract(input, '$.invoice_mode') = 'none'",
    )
    .bind(vid_bytes(vid))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if no_invoice.is_some() {
        return Err(AppError::conflict(
            "no_invoice_document",
            format!(
                "Chứng từ {no} ghi Không có hóa đơn: không nhận hóa đơn cho chứng từ này. Nếu thực tế có hóa đơn về sau, sửa chứng từ sang Không kèm hóa đơn."
            ),
        ));
    }
    if pid != partner.as_uuid().as_bytes().to_vec() {
        return Err(bad(format!(
            "Chứng từ {no} không phải của nhà cung cấp {partner_code}: một hóa đơn chỉ nhận cho chứng từ của cùng một nhà cung cấp."
        )));
    }
    if !active {
        return Err(conflict(
            "already_reversed",
            format!("Chứng từ {no} đã bị hủy hoặc bỏ ghi."),
        ));
    }
    if !invoice_no.trim().is_empty() {
        return Err(conflict(
            "invoice_received",
            format!("Chứng từ {no} đã kèm hóa đơn {invoice_no}."),
        ));
    }
    if let Some((inv, rno)) = received_invoice_of(c, vid).await? {
        return Err(conflict(
            "invoice_received",
            format!("Chứng từ {no} đã nhận hóa đơn {inv} ở chứng từ {rno}."),
        ));
    }
    let lines = source_lines(c, vid, &no).await?;
    Ok(Source {
        vid,
        no,
        date: s2d(&date)?,
        lines,
        rate: doc_rate(c, vid, &currency).await?,
        currency,
    })
}

async fn ensure_new_invoice(
    c: &mut SqliteConnection,
    tax_code: &str,
    form_no: &str,
    series: &str,
    number: &str,
) -> Result<(), AppError> {
    let key = (tax_code, form_no, series, number);
    if let Some(no) = crate::einvoice_inbox::invoice_booked(c, key, None, false).await? {
        return Err(conflict(
            "invoice_duplicate",
            format!(
                "Hóa đơn {form_no} {series} số {number} của mã số thuế {tax_code} đã có trên chứng từ {no}: không nhận lần nữa."
            ),
        ));
    }
    Ok(())
}

type Groups = BTreeMap<(String, String), (i64, i64, i64, i64)>;

#[allow(clippy::too_many_lines)]
async fn post_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &InvoiceReceiptInput,
    request_id: Option<&str>,
) -> Result<InvoiceReceiptView, AppError> {
    let partner = partner_by_code(c, &input.partner, "supplier").await?;
    let inv = &input.invoice;
    for (v, what) in [
        (&inv.form_no, "ký hiệu mẫu số"),
        (&inv.series, "ký hiệu hóa đơn"),
        (&inv.number, "số hóa đơn"),
    ] {
        if v.trim().is_empty() {
            return Err(bad(format!("Thiếu {what} của hóa đơn.")));
        }
    }
    let (form_no, series, number) = (inv.form_no.trim(), inv.series.trim(), inv.number.trim());
    if partner.tax_code.trim().is_empty() {
        return Err(bad(format!(
            "Nhà cung cấp {} chưa có mã số thuế: hóa đơn đầu vào phải có mã số thuế người bán.",
            input.partner.trim()
        )));
    }
    if inv.date > input.date {
        return Err(bad(format!(
            "Ngày hóa đơn {} sau ngày nhận hóa đơn {}.",
            d2s(inv.date),
            d2s(input.date)
        )));
    }
    if input.sources.is_empty() {
        return Err(bad("Chọn ít nhất một chứng từ mua để nhận hóa đơn."));
    }
    if let Some(rid) = request_id.filter(|s| !s.is_empty()) {
        let again: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT r.voucher_id FROM invoice_receipt r JOIN voucher v ON v.id = r.voucher_id \
             WHERE v.request_id IN (?1, ?2) AND v.created_by = ?3",
        )
        .bind(rid)
        .bind(format!("{}:{rid}", actor.user_id))
        .bind(actor.user_id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        if let Some(b) = again {
            return view_of(c, VoucherId::from_uuid(uuid_of(&b)?)).await;
        }
    }
    ensure_new_invoice(c, &partner.tax_code, form_no, series, number).await?;
    let mut seen = BTreeSet::new();
    let mut sources: Vec<Source> = Vec::new();
    for s in &input.sources {
        let vid = parse_vid(s)?;
        if !seen.insert(vid.to_string()) {
            continue;
        }
        let src = source_of(c, vid, partner.id, input.partner.trim()).await?;
        if input.date < src.date {
            return Err(bad(format!(
                "Ngày nhận hóa đơn {} trước ngày chứng từ gốc {} ({}).",
                d2s(input.date),
                src.no,
                d2s(src.date)
            )));
        }
        sources.push(src);
    }
    let currency = sources[0].currency.clone();
    if sources.iter().any(|s| s.currency != currency) {
        return Err(bad(
            "Một hóa đơn chỉ nhận cho các chứng từ cùng loại tiền. Bỏ chọn chứng từ khác loại tiền.",
        ));
    }
    let given_rate = input
        .exchange_rate
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if currency.is_empty() && given_rate.is_some() {
        return Err(bad("Chứng từ gốc ghi bằng đồng: không nhập tỷ giá."));
    }
    if given_rate.is_none() && sources.iter().any(|s| s.rate != sources[0].rate) {
        return Err(bad(
            "Các chứng từ gốc có tỷ giá khác nhau: nhập tỷ giá ghi trên hóa đơn.",
        ));
    }
    let fx = fx_of(
        c,
        Some(&currency),
        Some(given_rate.unwrap_or(&sources[0].rate)),
        &format!("Tỷ giá trên hóa đơn {series} số {number}"),
        input.date,
    )
    .await?;
    let mut given: BTreeMap<(String, i64), &InvoiceReceiptLineInput> = BTreeMap::new();
    for l in &input.lines {
        let vid = parse_vid(&l.voucher_id)?;
        if !seen.contains(&vid.to_string()) {
            return Err(bad(format!(
                "Dòng thuế trỏ chứng từ {} không nằm trong danh sách chứng từ nhận hóa đơn.",
                l.voucher_id
            )));
        }
        if given.insert((vid.to_string(), l.line_no), l).is_some() {
            return Err(bad(format!(
                "Dòng {} của chứng từ {} được nhập thuế hai lần.",
                l.line_no, l.voucher_id
            )));
        }
    }
    let rules = crate::load::tax_rules(c).await?;
    let settle = settle_of(c, &input.settlement, input.settlement_account.as_deref()).await?;
    let obj = settle.starts_with("331").then_some(partner.id);
    let mut groups: Groups = BTreeMap::new();
    let mut nd: Vec<(usize, usize, i64, i64)> = Vec::new();
    let mut rows: Vec<(VoucherId, i64, i64, String, i64, bool)> = Vec::new();
    let mut net = 0i64;
    let mut vat_total = 0i64;
    let mut expired: Vec<String> = Vec::new();
    let mut vat_orig: BTreeMap<(String, String), i64> = BTreeMap::new();
    let orig_of = |l: &SrcLine, base: i64, v: i64| -> Option<i64> {
        fx.as_ref()?;
        Some(crate::trade::scale(v, l.original.unwrap_or(0), base).max(1))
    };
    for (si, src) in sources.iter().enumerate() {
        for (li, l) in src.lines.iter().enumerate() {
            let key = (src.vid.to_string(), l.line_no);
            let g = given.remove(&key).ok_or_else(|| {
                bad(format!(
                    "Chứng từ {} dòng {}: chưa có mã thuế suất GTGT.",
                    src.no, l.line_no
                ))
            })?;
            if l.import {
                return Err(bad(format!(
                    "Chứng từ {} dòng {}: hàng nhập khẩu đã có thuế GTGT theo tờ khai, không nhận hóa đơn người bán.",
                    src.no, l.line_no
                )));
            }
            let code = g.vat_code.trim();
            let what = format!("Chứng từ {} dòng {}", src.no, l.line_no);
            let (rate, warning) = crate::vat_expired::rate(&rules, code, inv.date, &what, number)?;
            expired.extend(warning);
            let same = fx.as_ref().is_none_or(|f| src.rate == f.rate_text());
            let base = base_of(l, fx.as_ref(), same)?;
            let calc = vab_domain::tax::compute_vat(base, rate.percent)?;
            let v = match g.vat_amount {
                None => calc,
                Some(t) if t < 0 => {
                    return Err(bad(format!(
                        "Chứng từ {} dòng {}: tiền thuế không được âm.",
                        src.no, l.line_no
                    )));
                }
                Some(t) if rate.percent.is_zero() && t != 0 => {
                    return Err(bad(format!(
                        "Chứng từ {} dòng {}: thuế suất {code} không có tiền thuế; bỏ trống hoặc nhập 0.",
                        src.no, l.line_no
                    )));
                }
                Some(t) => t,
            };
            let non_ded = g.non_deductible == Some(true);
            net += base;
            vat_total += v;
            if non_ded {
                nd.push((si, li, v, base));
            } else {
                let acct =
                    crate::leafpick::input_vat_account(c, l.line_no as usize, None, &l.account)
                        .await?;
                let e = groups
                    .entry((code.to_owned(), acct.clone()))
                    .or_insert((0, 0, 0, 0));
                e.0 += base;
                e.1 += v;
                e.2 += calc;
                e.3 += 1;
                if v > 0 {
                    *vat_orig.entry((code.to_owned(), acct.clone())).or_default() +=
                        orig_of(l, base, v).unwrap_or(0);
                }
            }
            rows.push((src.vid, l.line_no, base, code.to_owned(), v, non_ded));
        }
    }
    if let Some(((v, n), _)) = given.into_iter().next() {
        return Err(bad(format!("Chứng từ {v} không có dòng {n} để nhận thuế.")));
    }
    let reason = input
        .vat_reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut lines: Vec<VoucherLineInput> = Vec::new();
    for ((code, acct), (_base, amount, calc, count)) in &groups {
        let gap = amount - calc;
        let tolerance = 10i64.max(*count);
        if gap.abs() > tolerance && reason.is_none() {
            return Err(bad(format!(
                "Thuế GTGT thuế suất {code}: nhập {amount}, tính theo thuế suất {calc}, lệch {gap:+} đồng, vượt mức làm tròn {tolerance} đồng. Nhập lý do sửa thuế."
            )));
        }
        if *amount == 0 {
            if *calc != 0 {
                return Err(bad(format!(
                    "Thuế suất {code} có tiền thuế bằng 0: nhập tiền thuế hoặc dùng thuế suất KCT, KKKNT, 0."
                )));
            }
            continue;
        }
        let memo = match (gap, reason) {
            (0, _) => format!("Thuế GTGT {code} hóa đơn {series} số {number}"),
            (g, Some(r)) => format!(
                "Thuế GTGT {code} hóa đơn {series} số {number} (theo hóa đơn, lệch {g:+}: {})",
                r.chars().take(120).collect::<String>()
            ),
            (g, None) => {
                format!("Thuế GTGT {code} hóa đơn {series} số {number} (theo hóa đơn, lệch {g:+})")
            }
        };
        lines.push(VoucherLineInput {
            debit_code: Some(acct.clone()),
            credit_code: Some(settle.clone()),
            amount: Some(*amount),
            original: fx
                .as_ref()
                .and_then(|_| vat_orig.get(&(code.clone(), acct.clone())).copied()),
            credit_object: obj,
            memo,
            ..Default::default()
        });
    }
    for (si, li, v, base) in &nd {
        if *v == 0 {
            continue;
        }
        let l = &sources[*si].lines[*li];
        if l.account.is_empty() {
            return Err(bad(format!(
                "Chứng từ {} dòng {}: không xác định được TK của dòng để ghi thuế không khấu trừ.",
                sources[*si].no, l.line_no
            )));
        }
        lines.push(VoucherLineInput {
            debit_code: Some(l.account.clone()),
            credit_code: Some(settle.clone()),
            amount: Some(*v),
            original: orig_of(l, *base, *v),
            credit_object: obj,
            memo: format!(
                "Thuế GTGT không được khấu trừ hóa đơn {series} số {number}: {}",
                l.description
            ),
            dims: dims_of_line(c, &l.dims).await?,
            ..Default::default()
        });
    }
    if lines.is_empty() {
        return Err(bad(
            "Hóa đơn không có tiền thuế GTGT (thuế suất 0, KCT, KKKNT): không cần chứng từ nhận hóa đơn; sửa chứng từ mua gốc để ghi hóa đơn.",
        ));
    }
    let nos: Vec<&str> = sources.iter().map(|s| s.no.as_str()).collect();
    let memo = if input.memo.trim().is_empty() {
        format!(
            "Nhận hóa đơn {series} số {number} của {} cho {}",
            partner.name,
            nos.join(", ")
        )
    } else {
        input.memo.trim().to_owned()
    };
    let vat_original = fx
        .as_ref()
        .map(|_| lines.iter().filter_map(|l| l.original).sum::<i64>());
    let (vid, _no, again) = post_voucher_fx(
        c,
        actor,
        input.date,
        memo,
        Some(partner.id),
        lines,
        request_id,
        fx.as_ref(),
    )
    .await?;
    if again {
        return view_of(c, vid).await;
    }
    let mut line_no = 1001i64;
    for ((code, acct), (base, amount, _, _)) in &groups {
        let group = format!("NHD-{number}-{code}-{acct}");
        sqlx::query(
            "INSERT INTO invoice_line (voucher_id, line_no, tax_group, role, direction, form_no, series, number, invoice_date, \
             party_tax_code, party_name, vat_code, amount) VALUES (?1,?2,?3,'goods','input',?4,?5,?6,?7,?8,?9,?10,?11)",
        )
        .bind(vid_bytes(vid))
        .bind(line_no)
        .bind(&group)
        .bind(form_no)
        .bind(series)
        .bind(number)
        .bind(d2s(inv.date))
        .bind(partner.tax_code.trim())
        .bind(&partner.name)
        .bind(code)
        .bind(base)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        line_no += 1;
        if *amount > 0 {
            sqlx::query(
                "INSERT INTO invoice_line (voucher_id, line_no, tax_group, role, amount) VALUES (?1,?2,?3,'vat',?4)",
            )
            .bind(vid_bytes(vid))
            .bind(line_no)
            .bind(&group)
            .bind(amount)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            line_no += 1;
        }
    }
    for (si, li, v, _) in &nd {
        let l = &sources[*si].lines[*li];
        if *v == 0 {
            continue;
        }
        if let Some(mid) = l.move_id {
            let target = target_move(c, mid).await?;
            check_adjust(c, &target, input.date, *v).await?;
            insert_adjust_move(
                c,
                actor,
                &target,
                input.date,
                *v,
                vid,
                &format!("Thuế GTGT không khấu trừ hóa đơn {series} số {number}"),
            )
            .await?;
        }
    }
    let j = serde_json::to_string(input).map_err(AppError::internal)?;
    sqlx::query(
        "INSERT INTO invoice_receipt (voucher_id, partner_id, doc_date, form_no, series, number, invoice_date, seller_tax_code, \
         net_amount, vat_amount, settlement, input, currency, exchange_rate, vat_original) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
    )
    .bind(vid_bytes(vid))
    .bind(partner.id.as_uuid().as_bytes().to_vec())
    .bind(d2s(input.date))
    .bind(form_no)
    .bind(series)
    .bind(number)
    .bind(d2s(inv.date))
    .bind(partner.tax_code.trim())
    .bind(net)
    .bind(vat_total)
    .bind(if input.settlement.trim().is_empty() {
        "credit"
    } else {
        input.settlement.trim()
    })
    .bind(j)
    .bind(&currency)
    .bind(fx.as_ref().map(Fx::rate_text).unwrap_or_default())
    .bind(vat_original)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    for (svid, ln, base, code, v, non_ded) in &rows {
        sqlx::query(
            "INSERT INTO invoice_receipt_line (voucher_id, source_voucher_id, source_line_no, base, vat_code, vat_amount, non_deductible) \
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
        )
        .bind(vid_bytes(vid))
        .bind(vid_bytes(*svid))
        .bind(ln)
        .bind(base)
        .bind(code)
        .bind(v)
        .bind(i64::from(*non_ded))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    let v = view_of(c, vid).await?;
    crate::vat_expired::add_flag(c, &actor.username, vid, &v.voucher_no, &expired).await?;
    let v = view_of(c, vid).await?;
    audit::append(
        c,
        &actor.username,
        "invoice_receipt",
        &v.voucher_no,
        &format!("{series} {number}"),
    )
    .await?;
    Ok(v)
}

type LineRow = (Vec<u8>, i64, i64, String, i64, i64, String);
type HeadRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    String,
    String,
    String,
);

async fn view_of(c: &mut SqliteConnection, vid: VoucherId) -> Result<InvoiceReceiptView, AppError> {
    let r: Option<HeadRow> = sqlx::query_as(
        "SELECT r.doc_date, r.form_no, r.series, r.number, r.invoice_date, r.settlement, r.net_amount, r.vat_amount, \
         o.code, o.name, v.voucher_no FROM invoice_receipt r JOIN accounting_object o ON o.id = r.partner_id \
         JOIN voucher v ON v.id = r.voucher_id WHERE r.voucher_id = ?1",
    )
    .bind(vid_bytes(vid))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let (date, form_no, series, number, idate, settlement, net, vat, pcode, pname, vno) =
        r.ok_or_else(|| AppError::not_found("chứng từ nhận hóa đơn"))?;
    let (currency, exchange_rate, vat_original): (String, String, Option<i64>) = sqlx::query_as(
        "SELECT currency, exchange_rate, vat_original FROM invoice_receipt WHERE voucher_id = ?1",
    )
    .bind(vid_bytes(vid))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let (_, active) = voucher_state(c, vid).await?;
    let rows: Vec<LineRow> = sqlx::query_as(
        "SELECT l.source_voucher_id, l.source_line_no, l.base, l.vat_code, l.vat_amount, l.non_deductible, v.voucher_no \
         FROM invoice_receipt_line l JOIN voucher v ON v.id = l.source_voucher_id WHERE l.voucher_id = ?1 \
         ORDER BY v.voucher_no, l.source_line_no",
    )
    .bind(vid_bytes(vid))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut src_cache: BTreeMap<Vec<u8>, Vec<SrcLine>> = BTreeMap::new();
    let mut source_nos: Vec<String> = Vec::new();
    let mut lines = Vec::new();
    for (svid, ln, base, code, v, nd, sno) in rows {
        if !source_nos.contains(&sno) {
            source_nos.push(sno.clone());
        }
        if !src_cache.contains_key(&svid) {
            let sv = VoucherId::from_uuid(uuid_of(&svid)?);
            let sl = source_lines(c, sv, &sno).await.unwrap_or_default();
            src_cache.insert(svid.clone(), sl);
        }
        let sl = src_cache
            .get(&svid)
            .and_then(|v| v.iter().find(|x| x.line_no == ln));
        lines.push(InvoiceReceiptLineView {
            source_voucher_id: VoucherId::from_uuid(uuid_of(&svid)?).to_string(),
            source_voucher_no: sno,
            line_no: ln,
            description: sl.map(|x| x.description.clone()).unwrap_or_default(),
            item: sl.map(|x| x.item.clone()).unwrap_or_default(),
            account: sl.map(|x| x.account.clone()).unwrap_or_default(),
            amount: base,
            vat_code: code,
            vat_amount: v,
            non_deductible: nd != 0,
        });
    }
    Ok(InvoiceReceiptView {
        voucher_id: vid.to_string(),
        voucher_no: vno,
        date,
        partner: pcode,
        partner_name: pname,
        form_no,
        series,
        number,
        invoice_date: idate,
        net_amount: net,
        vat_amount: vat,
        gross_amount: net + vat,
        settlement,
        source_nos,
        lines,
        active,
        currency,
        exchange_rate,
        vat_original,
        warnings: crate::vat_expired::warnings(c, vid).await?,
    })
}

impl Db {
    pub(crate) async fn invoice_receipt_candidates(
        &self,
        _actor: &Actor,
        partner: Option<&str>,
        from: Date,
        to: Date,
    ) -> Result<Vec<InvoiceCandidate>, AppError> {
        let mut r = self.read().await?;
        let sql = crate::sqlsafe::sql(&[
            "SELECT t.voucher_id, v.voucher_no, t.doc_date, o.code, o.name, t.net_amount, t.currency, COALESCE(v.exchange_rate, '') FROM trade_doc t \
             JOIN voucher v ON v.id = t.voucher_id JOIN accounting_object o ON o.id = t.partner_id \
             WHERE t.kind = 'purchase' AND t.invoice_no = '' AND t.doc_date BETWEEN ?1 AND ?2 \
             AND (?3 IS NULL OR o.code = ?3) AND ",
            LIVE,
            " AND NOT EXISTS (SELECT 1 FROM invoice_receipt_line l JOIN voucher rv ON rv.id = l.voucher_id \
               WHERE l.source_voucher_id = t.voucher_id AND rv.status = 'posted' AND rv.reversed_by IS NULL) \
             AND NOT EXISTS (SELECT 1 FROM trade_input ti WHERE ti.voucher_id = t.voucher_id \
               AND json_extract(ti.input, '$.invoice_mode') = 'none') \
             ORDER BY t.doc_date, v.voucher_no LIMIT 1000",
        ]);
        type Found = (Vec<u8>, String, String, String, String, i64, String, String);
        let rows: Vec<Found> = sqlx::query_as(sql)
            .bind(d2s(from))
            .bind(d2s(to))
            .bind(partner.map(str::trim).filter(|s| !s.is_empty()))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for (id, no, d, pcode, pname, net, currency, exchange_rate) in rows {
            let vid = VoucherId::from_uuid(uuid_of(&id)?);
            let Ok(src) = source_lines(&mut r, vid, &no).await else {
                continue;
            };
            let mut lines = Vec::new();
            for l in src {
                let suggested: Option<String> = if l.item.is_empty() {
                    None
                } else {
                    sqlx::query_scalar(
                        "SELECT l.vat_code FROM trade_line l JOIN trade_doc t ON t.voucher_id = l.voucher_id \
                         WHERE l.item_code = ?1 AND t.kind = 'purchase' AND l.vat_code <> '' ORDER BY t.doc_date DESC LIMIT 1",
                    )
                    .bind(&l.item)
                    .fetch_optional(&mut *r)
                    .await
                    .map_err(db)?
                };
                lines.push(InvoiceCandidateLine {
                    line_no: l.line_no,
                    description: l.description,
                    item: l.item,
                    unit: l.unit,
                    qty: l.qty,
                    account: l.account,
                    amount: l.base,
                    original: l.original,
                    suggested_vat_code: suggested.unwrap_or_default(),
                });
            }
            out.push(InvoiceCandidate {
                voucher_id: vid.to_string(),
                voucher_no: no,
                date: d,
                partner: pcode,
                partner_name: pname,
                net_amount: net,
                exchange_rate: if currency.is_empty() {
                    String::new()
                } else {
                    exchange_rate
                },
                currency,
                lines,
            });
        }
        Ok(out)
    }

    pub(crate) async fn post_invoice_receipt(
        &self,
        actor: &Actor,
        input: &InvoiceReceiptInput,
        request_id: Option<&str>,
    ) -> Result<InvoiceReceiptView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            post_in_tx(c, actor, input, request_id).await
        })
    }

    pub(crate) async fn list_invoice_receipts(
        &self,
        _actor: &Actor,
        partner: Option<&str>,
        from: Date,
        to: Date,
    ) -> Result<Vec<InvoiceReceiptView>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT r.voucher_id FROM invoice_receipt r JOIN accounting_object o ON o.id = r.partner_id \
             WHERE r.doc_date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR o.code = ?3) \
             AND NOT EXISTS (SELECT 1 FROM voucher v WHERE v.id = r.voucher_id AND v.status = 'cancelled') ORDER BY r.doc_date DESC, r.voucher_id DESC LIMIT 1000",
        )
        .bind(d2s(from))
        .bind(d2s(to))
        .bind(partner.map(str::trim).filter(|s| !s.is_empty()))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for b in ids {
            out.push(view_of(&mut r, VoucherId::from_uuid(uuid_of(&b)?)).await?);
        }
        Ok(out)
    }

    pub(crate) async fn get_invoice_receipt(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<InvoiceReceiptView, AppError> {
        let mut r = self.read().await?;
        view_of(&mut r, id).await
    }

    pub(crate) async fn cancel_invoice_receipt(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = view_of(c, id).await?;
            if !v.active {
                return Err(conflict(
                    "already_reversed",
                    "Chứng từ đã được hủy hoặc bỏ ghi.",
                ));
            }
            let moves: Vec<i64> =
                sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 ORDER BY id")
                    .bind(vid_bytes(id))
                    .fetch_all(&mut *c)
                    .await
                    .map_err(db)?;
            for m in &moves {
                let mv = find_move(c, *m).await?;
                crate::stock::ensure_receipt_removable(c, &mv).await?;
            }
            reverse_voucher(c, actor, id, s2d(&v.date)?, input, !moves.is_empty()).await?;
            audit::append(
                c,
                &actor.username,
                "invoice_receipt_cancelled",
                &v.voucher_no,
                &input.reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}
