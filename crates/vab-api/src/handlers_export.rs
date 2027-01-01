use crate::handlers_books::{
    Interim, book_opts, interim_form, interim_q, ledger_of, note_text_form, opt_date,
    run_statement_query,
};
use crate::handlers_core::date_q;
use crate::handlers_taxreturn::{gtgt01_form, invoice_list_of, kk05_form, qtt05_form, tndn03_form};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_domain::permission::{Action, Function};
use vab_reports::books::{self};
use vab_reports::review;
use vab_store_sqlite::VatRateRow;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

type ExportRight = (&'static str, &'static str, &'static [(Function, Action)]);

const SHEETS: &[(Function, Action)] = &[(Function::Reports, Action::PRINT)];
const CASH: &[(Function, Action)] = &[(Function::CashBooks, Action::PRINT)];
const VAT: &[(Function, Action)] = &[(Function::TaxReports, Action::PRINT)];
const CIT: &[(Function, Action)] = &[
    (Function::TaxReports, Action::PRINT),
    (Function::PeriodClosing, Action::USE),
];
const PIT: &[(Function, Action)] = &[(Function::PitReports, Action::PRINT)];
const STATEMENTS: &[(Function, Action)] = &[(Function::FinancialStatements, Action::PRINT)];

const EXPORT_RIGHTS: &[ExportRight] = &[
    ("trial-balance", "Báo cáo", SHEETS),
    ("journal", "Báo cáo", SHEETS),
    ("ledger", "Báo cáo", SHEETS),
    ("by-dimension", "Báo cáo", SHEETS),
    ("deposit-book", "Sổ quỹ, sổ tiền gửi", CASH),
    ("deposit-summary", "Sổ quỹ, sổ tiền gửi", CASH),
    ("cash-book", "Sổ quỹ, sổ tiền gửi", CASH),
    ("vat-input", "Báo cáo thuế", VAT),
    ("vat-output", "Báo cáo thuế", VAT),
    ("gtgt01", "Báo cáo thuế", VAT),
    ("s61", "Báo cáo thuế", VAT),
    ("tndn03", "Báo cáo thuế và Kết chuyển", CIT),
    ("kk05", "Báo cáo thuế TNCN", PIT),
    ("qtt05", "Báo cáo thuế TNCN", PIT),
    ("b09", "Báo cáo tài chính", STATEMENTS),
    ("b09a", "Báo cáo tài chính", STATEMENTS),
    ("B01", "Báo cáo tài chính", STATEMENTS),
    ("B02", "Báo cáo tài chính", STATEMENTS),
    ("B03", "Báo cáo tài chính", STATEMENTS),
    ("B03G", "Báo cáo tài chính", STATEMENTS),
];

fn check_right(cx: &Ctx, kind: &str) -> Result<(), AppError> {
    let actor = &cx.session.actor;
    match EXPORT_RIGHTS.iter().find(|r| r.0 == kind) {
        None => Err(AppError::forbidden()),
        Some((_, _, need)) if need.iter().all(|(f, a)| actor.has(*f, *a)) => Ok(()),
        Some((_, label, _)) => Err(AppError::new(
            vab_app::ErrorKind::Forbidden,
            "forbidden",
            format!("Bạn chưa có quyền {label} – In, xuất tệp."),
        )),
    }
}

async fn level_text(cx: &Ctx, kind: &str) -> Result<Option<String>, AppError> {
    let (code, text) = match kind {
        "vat-input" | "vat-output" => (
            review::VAT_SUMMARY,
            review::text(review::VAT_SUMMARY).to_owned(),
        ),
        "trial-balance" | "journal" | "ledger" | "by-dimension" | "deposit-book"
        | "deposit-summary" | "cash-book" => {
            (review::PACK, cx.db.rule_catalog().await?.review_status)
        }
        _ => return Ok(None),
    };
    let actor = &cx.session.actor;
    let shown = match cx.db.review().review_text(actor, code, &text).await {
        Ok(t) => t,
        Err(e) if e.kind == vab_app::ErrorKind::Forbidden => text,
        Err(e) => return Err(e),
    };
    Ok(Some(if kind.starts_with("vat-") {
        format!("chưa đối chiếu văn bản gốc. {shown}")
    } else {
        shown
    }))
}

pub(crate) async fn export(
    axum::Extension(mut cx): Cx,
    Path(kind): Path<String>,
    Query(q): Q,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    use vab_reports::export as x;
    check_right(&cx, &kind)?;
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    let c = cx.db.company().await?;
    let mut period = format!(
        "Từ ngày {} đến ngày {}",
        vab_domain::dates::format_date(from),
        vab_domain::dates::format_date(to)
    );
    let tax = kind.starts_with("vat-")
        || matches!(
            kind.as_str(),
            "gtgt01" | "tndn03" | "kk05" | "qtt05" | "s61"
        );
    if tax {
        cx.db = cx.db.whole_company();
    }
    if let Some(b) = cx.db.branch_scope() {
        let only = q
            .get("branch_only")
            .is_some_and(|s| s == "1" || s == "true");
        period.push_str(&format!(
            ". Phạm vi: chi nhánh {}{}",
            b.code,
            if only { " (riêng)" } else { "" }
        ));
    }
    if let Some(list) = cx.db.limited_to() {
        period.push_str(&format!(
            ". Chỉ gồm chứng từ của chi nhánh: {}",
            list.join(", ")
        ));
    }
    if let Some(level) = level_text(&cx, &kind).await? {
        period.push_str(&format!(". Mức đối chiếu của mẫu: {level}"));
    }
    let head = |form: &str, title: &str| x::Header {
        company: c.name.clone(),
        address: c.address.clone(),
        tax_code: c.tax_code.clone(),
        form: form.into(),
        title: title.into(),
        period: period.clone(),
    };
    let opts = book_opts(&q);
    let bytes = match kind.as_str() {
        "trial-balance" => x::trial_balance_xlsx(
            &head("Bảng cân đối số phát sinh", "BẢNG CÂN ĐỐI SỐ PHÁT SINH"),
            &books::trial_balance(
                &ledger_of(&cx).await?,
                from,
                to,
                q.get("level").and_then(|s| s.parse().ok()),
                opts,
            )
            .await?,
        )?,
        "journal" => x::journal_xlsx(
            &head("Mẫu số S03a-DN", "SỔ NHẬT KÝ CHUNG"),
            &books::general_journal(&ledger_of(&cx).await?, from, to, opts).await?,
        )?,
        "by-dimension" => {
            let (dkind, prefix) = crate::handlers_books::dimension_q(&q)?;
            let rep = vab_reports::dimension::by_dimension(
                &ledger_of(&cx).await?,
                dkind,
                &prefix,
                from,
                to,
            )
            .await?;
            x::dimension_xlsx(
                &head(
                    "Báo cáo theo chiều phân tích",
                    &format!("PHÁT SINH THEO {}", dkind.label().to_uppercase()),
                ),
                &rep,
            )?
        }
        "deposit-book" => {
            let acct = crate::handlers_bankacct::bank_account_q(&cx, &q).await?;
            let rep =
                vab_reports::deposit::deposit_book(&ledger_of(&cx).await?, &acct, from, to, opts)
                    .await?;
            x::deposit_book_xlsx(
                &head(
                    "Mẫu số S08-DN",
                    &format!("SỔ TIỀN GỬI NGÂN HÀNG — {}", acct.code),
                ),
                &rep,
            )?
        }
        "cash-book" => {
            let gl = q.get("gl_account").cloned().unwrap_or_default();
            crate::handlers_cashcount::cash_book_xlsx(
                &cx,
                &q,
                &head("Mẫu số S07-DN", &format!("SỔ QUỸ TIỀN MẶT — TK {gl}")),
                from,
                to,
            )
            .await?
        }
        "deposit-summary" => {
            let accounts = cx
                .db
                .bank_accounts()
                .list_bank_accounts(&cx.session.actor)
                .await?;
            let rep = vab_reports::deposit::deposit_summary(
                &ledger_of(&cx).await?,
                &accounts,
                from,
                to,
                opts,
            )
            .await?;
            x::deposit_summary_xlsx(
                &head("Tiền gửi ngân hàng", "TỔNG HỢP TIỀN GỬI NGÂN HÀNG"),
                &rep,
            )?
        }
        "ledger" => {
            let acct = q
                .get("account")
                .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu tài khoản."))?;
            x::ledger_xlsx(
                &head("Mẫu số S03b-DN", &format!("SỔ CÁI — TÀI KHOẢN {acct}")),
                &books::general_ledger(&ledger_of(&cx).await?, acct, from, to, opts).await?,
            )?
        }
        "vat-input" | "vat-output" => {
            let dir = if kind == "vat-input" {
                "input"
            } else {
                "output"
            };
            let title = if dir == "input" {
                "BẢNG KÊ HÓA ĐƠN, CHỨNG TỪ HÀNG HÓA, DỊCH VỤ MUA VÀO"
            } else {
                "BẢNG KÊ HÓA ĐƠN, CHỨNG TỪ HÀNG HÓA, DỊCH VỤ BÁN RA"
            };
            x::invoice_list_xlsx(
                &head("Bảng kê (bản nháp, chờ chuyên gia thuế)", title),
                &invoice_list_of(&cx, dir, from, to).await?,
            )?
        }
        "gtgt01" => {
            let form = gtgt01_form(&cx, from, to, &q).await?;
            x::gtgt01_xlsx(
                &head(
                    &format!("{} (bản nháp, chờ chuyên gia thuế)", form.form_name),
                    "TỜ KHAI THUẾ GIÁ TRỊ GIA TĂNG",
                ),
                &form,
            )?
        }
        "tndn03" => {
            let year = match q.get("year") {
                Some(y) => y
                    .parse::<i32>()
                    .map_err(|_| AppError::bad_request("invalid_input", "Năm không hợp lệ."))?,
                None => from.year(),
            };
            let inp = cx
                .db
                .cit()
                .cit_return_inputs(&cx.session.actor, year)
                .await?;
            let form = tndn03_form(&cx, &inp, &q).await?;
            x::tndn03_xlsx(
                &head(
                    &format!("{} (bản nháp, chờ chuyên gia thuế)", form.form_name),
                    "TỜ KHAI QUYẾT TOÁN THUẾ THU NHẬP DOANH NGHIỆP",
                ),
                &form,
            )?
        }
        "kk05" => {
            let inp = cx
                .db
                .payroll()
                .payroll_pit_return_inputs(&cx.session.actor, from, to)
                .await?;
            let form = kk05_form(&cx, &inp, from, to, &q).await?;
            x::kk05_xlsx(
                &head(
                    &format!("{} (bản nháp, chờ chuyên gia thuế)", form.form_name),
                    "TỜ KHAI KHẤU TRỪ THUẾ THU NHẬP CÁ NHÂN",
                ),
                &form,
            )?
        }
        "qtt05" => {
            let year = match q.get("year") {
                Some(y) => y
                    .parse::<i32>()
                    .map_err(|_| AppError::bad_request("invalid_input", "Năm không hợp lệ."))?,
                None => from.year(),
            };
            let inp = cx
                .db
                .payroll()
                .payroll_qtt_inputs(&cx.session.actor, year)
                .await?;
            let form = qtt05_form(&cx, &inp, &q).await?;
            x::qtt05_xlsx(
                &head(
                    &format!("{} (bản nháp, chờ chuyên gia thuế)", form.form_name),
                    "TỜ KHAI QUYẾT TOÁN THUẾ THU NHẬP CÁ NHÂN",
                ),
                &form,
            )?
        }
        "s61" => {
            let book = vab_reports::vat::s61_book(&ledger_of(&cx).await?, from, to).await?;
            let book =
                crate::handlers_core::reviewed(&cx, vab_reports::review::VAT_S61, book).await?;
            x::s61_xlsx(&head("Mẫu số S61-DN", "SỔ THEO DÕI THUẾ GTGT"), &book)?
        }
        "b09" => {
            let form = vab_reports::notes::build(&ledger_of(&cx).await?, from, to).await?;
            let form =
                crate::handlers_core::reviewed(&cx, vab_reports::review::NOTES_B09, form).await?;
            let text = note_text_form(&cx, to.year()).await?;
            x::notes_xlsx(
                &head(
                    "Mẫu số B 09-DN (bản nháp, chờ kế toán trưởng)",
                    "THUYẾT MINH BÁO CÁO TÀI CHÍNH",
                ),
                &form,
                Some(&text),
            )?
        }
        "b09a" => {
            let form = interim_form(&cx, from, to).await?;
            let form =
                crate::handlers_core::reviewed(&cx, vab_reports::review::NOTES_B09A, form).await?;
            x::interim_notes_xlsx(
                &head(
                    "Mẫu số B 09a-DN (bản nháp, chờ kế toán trưởng)",
                    "BẢN THUYẾT MINH BÁO CÁO TÀI CHÍNH CHỌN LỌC",
                ),
                &form,
            )?
        }
        "B01" | "B02" | "B03" | "B03G" => {
            let mode = interim_q(&q)?;
            let r = run_statement_query(&cx, &kind, from, to, &q).await?;
            let base = kind.trim_end_matches('G');
            let suffix = match mode {
                Interim::No => "",
                Interim::Full => "a",
                Interim::Short => "b",
            };
            let form = cx
                .db
                .rule_catalog()
                .await?
                .statement(&kind)
                .and_then(|d| d.form.clone())
                .unwrap_or_else(|| format!("{base}{suffix}-DN"));
            x::statement_xlsx(&head(&form, &r.name.to_uppercase()), &r)?
        }
        other => {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Không có báo cáo {other}."),
            )
            .into());
        }
    };
    let tag = if matches!(kind.as_str(), "B01" | "B02" | "B03" | "B03G") {
        match interim_q(&q)? {
            Interim::No => "",
            Interim::Full => "-giua-nien-do",
            Interim::Short => "-giua-nien-do-tom-luoc",
        }
    } else {
        ""
    };
    let disp = format!(
        "attachment; filename=\"{kind}{tag}-{}.xlsx\"",
        vab_domain::dates::format_date(to)
    );
    let range = format!(
        "{}..{}",
        vab_domain::dates::format_date(from),
        vab_domain::dates::format_date(to)
    );
    cx.db
        .log_export(&cx.session.actor.username, &kind, &range)
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, XLSX.to_owned()),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn export_table(
    axum::Extension(cx): Cx,
    ApiJson(t): ApiJson<vab_reports::export::TableExport>,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    let c = cx.db.company().await?;
    let head = vab_reports::export::Header {
        company: c.name.clone(),
        address: c.address.clone(),
        tax_code: c.tax_code.clone(),
        form: if t.form.trim().is_empty() {
            "Báo cáo quản trị (bản nháp)".to_owned()
        } else {
            t.form.clone()
        },
        title: t.title.to_uppercase(),
        period: t.period.clone(),
    };
    let bytes = vab_reports::export::table_xlsx(&head, &t)?;
    cx.db
        .log_export(
            &cx.session.actor.username,
            "table",
            &format!("{}; {}", t.title, t.period),
        )
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, XLSX.to_owned()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"bao-cao.xlsx\"".to_owned(),
            ),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn vat_rates(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<VatRateRow>>> {
    let on = opt_date(&q, "date")?.unwrap_or_else(vab_domain::dates::business_today);
    let expired = q
        .get("with_expired")
        .is_some_and(|s| s == "1" || s == "true");
    Ok(Json(cx.db.vat_rate_rows(on, expired).await?))
}

pub(crate) async fn vat_invoices(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::vat::InvoiceList>> {
    let dir = q.get("direction").map_or("input", String::as_str);
    Ok(Json(
        invoice_list_of(&cx, dir, date_q(&q, "from")?, date_q(&q, "to")?).await?,
    ))
}

pub(crate) async fn vat_s61(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::vat::S61Book>> {
    let book = vab_reports::vat::s61_book(
        &ledger_of(&cx).await?,
        date_q(&q, "from")?,
        date_q(&q, "to")?,
    )
    .await?;
    Ok(Json(
        crate::handlers_core::reviewed(&cx, vab_reports::review::VAT_S61, book).await?,
    ))
}

pub(crate) async fn trade_party_month(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::trade_summary::PartyMonthSummary>> {
    let dir = q.get("direction").map_or("output", String::as_str);
    if !matches!(dir, "input" | "output") {
        return Err(vab_app::AppError::bad_request(
            "invalid_input",
            "Loại báo cáo phải là input (mua hàng) hoặc output (bán hàng).",
        )
        .into());
    }
    Ok(Json(
        vab_reports::trade_summary::party_month(
            &ledger_of(&cx).await?,
            dir,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}

pub(crate) async fn books_sales(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::ledger_sets::LedgerSetBook>> {
    Ok(Json(
        vab_reports::ledger_sets::sales_book(
            &ledger_of(&cx).await?,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}

pub(crate) async fn books_expense(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::ledger_sets::LedgerSetBook>> {
    let accounts =
        vab_reports::ledger_sets::parse_accounts(q.get("accounts").map_or("", String::as_str))?;
    Ok(Json(
        vab_reports::ledger_sets::expense_book(
            &ledger_of(&cx).await?,
            &accounts,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}

pub(crate) async fn books_journal(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::ledger_sets::LedgerSetBook>> {
    let kind = q.get("kind").map_or("receipts", String::as_str);
    if kind == "cash" {
        return Ok(Json(
            vab_reports::ledger_sets::cash_detail(
                &ledger_of(&cx).await?,
                date_q(&q, "from")?,
                date_q(&q, "to")?,
            )
            .await?,
        ));
    }
    Ok(Json(
        vab_reports::ledger_sets::special_journal(
            &ledger_of(&cx).await?,
            kind,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}

pub(crate) async fn books_dnsn(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::ledger_sets::LedgerSetBook>> {
    let form = q.get("form").map_or("S2d-DNSN", String::as_str);
    Ok(Json(
        vab_reports::dnsn_books::dnsn_book(
            &ledger_of(&cx).await?,
            form,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}

pub(crate) async fn mgmt_pnl(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::management::MonthlyPnl>> {
    Ok(Json(
        vab_reports::management::monthly_pnl(
            &ledger_of(&cx).await?,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}

pub(crate) async fn mgmt_compare(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::management::Compare>> {
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    let prefix = q.get("prefix").map_or("6", String::as_str);
    let default_side = if prefix.starts_with(['5', '7']) {
        "credit"
    } else {
        "debit"
    };
    let side = q.get("side").map_or(default_side, String::as_str);
    let level = q
        .get("level")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(3);
    let mode = q.get("mode").map_or("prev", String::as_str);
    let prev = vab_reports::management::previous_range(mode, from, to)?;
    Ok(Json(
        vab_reports::management::compare(
            &ledger_of(&cx).await?,
            prefix,
            level,
            side,
            (from, to),
            prev,
        )
        .await?,
    ))
}

pub(crate) async fn mgmt_two_way(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::management::TwoWay>> {
    let only_both = q.get("all").is_none_or(|v| v.as_str() != "1");
    Ok(Json(
        vab_reports::management::two_way(
            &ledger_of(&cx).await?,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
            only_both,
        )
        .await?,
    ))
}

pub(crate) async fn mgmt_cross(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::management::Cross>> {
    let kind = |key: &str, default: &str| {
        let v = q.get(key).map_or(default, String::as_str);
        vab_domain::DimKind::parse(v).map_err(|_| {
            vab_app::AppError::bad_request("invalid_dimension", "Loại chiều không hợp lệ.")
        })
    };
    let (row, col) = (kind("row", "department")?, kind("col", "expense_item")?);
    let prefix = q.get("prefix").map_or("6", String::as_str);
    let default_side = if prefix.starts_with(['5', '7']) {
        "credit"
    } else {
        "debit"
    };
    let side = q.get("side").map_or(default_side, String::as_str);
    Ok(Json(
        vab_reports::management::cross(
            &ledger_of(&cx).await?,
            row,
            col,
            prefix,
            side,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}
