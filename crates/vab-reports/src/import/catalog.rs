use super::*;

pub fn parse_rates(bytes: &[u8]) -> Result<Vec<RateRow>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    for (n, r) in rows(bytes, 3)? {
        let cur = text(r.first()).to_uppercase();
        let date = date_cell(r.get(1));
        let rate = errs.number(n, "Tỷ giá", decimal(r.get(2), Dot::Refuse));
        if cur.len() != 3 {
            errs.push(format!("Dòng {n}: tiền tệ \"{cur}\" phải có 3 chữ cái."));
        }
        let Some(date) = date else {
            errs.push(format!("Dòng {n}: ngày không hợp lệ (dùng dd/MM/yyyy)."));
            continue;
        };
        let Some(rate) = rate.map(Option::unwrap_or_default) else {
            continue;
        };
        if vab_domain::ExchangeRate::parse(&rate).is_err() {
            errs.push(format!("Dòng {n}: tỷ giá \"{rate}\" không hợp lệ."));
        }
        out.push(RateRow {
            row: n,
            currency: cur,
            date,
            rate,
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

fn fold_vi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for c in s.to_lowercase().chars() {
        let f = match c {
            'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ'
            | 'ẩ' | 'ẫ' | 'ậ' => 'a',
            'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => {
                'e'
            }
            'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
            'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ'
            | 'ở' | 'ỡ' | 'ợ' => 'o',
            'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => {
                'u'
            }
            'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            'đ' => 'd',
            other => other,
        };
        if f.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(f);
            last_space = false;
        }
    }
    out.trim_end().to_owned()
}

struct ObjCols {
    code: usize,
    name: usize,
    kind: usize,
    tax_code: Option<usize>,
    address: Option<usize>,
}

fn detect_object_header(all: &[Row]) -> Option<(usize, ObjCols)> {
    for (i, row) in all.iter().enumerate().take(10) {
        let folded: Vec<(usize, String)> = row
            .cells()
            .map(|(j, c)| (j, fold_vi(&text(Some(c)))))
            .collect();
        let mut claimed: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let find =
            |needle: &str, claimed: &mut std::collections::HashSet<usize>| -> Option<usize> {
                let j = folded
                    .iter()
                    .find(|(idx, c)| !claimed.contains(idx) && c.contains(needle))
                    .map(|(idx, _)| *idx)?;
                claimed.insert(j);
                Some(j)
            };
        let tax_code = find("ma so thue", &mut claimed).or_else(|| find("mst", &mut claimed));
        let address = find("dia chi", &mut claimed);
        let kind = find("loai", &mut claimed);
        let name = find("ten", &mut claimed);
        let code = find("ma", &mut claimed);
        if let (Some(code), Some(name), Some(kind)) = (code, name, kind) {
            return Some((
                i,
                ObjCols {
                    code,
                    name,
                    kind,
                    tax_code,
                    address,
                },
            ));
        }
    }
    None
}

fn normalize_kind(raw: &str) -> String {
    match fold_vi(raw).as_str() {
        "customer" | "khach hang" | "kh" => "customer".to_owned(),
        "supplier" | "nha cung cap" | "ncc" => "supplier".to_owned(),
        "employee" | "nhan vien" | "nv" => "employee".to_owned(),
        "other" | "khac" => "other".to_owned(),
        other => other.to_owned(),
    }
}

fn looks_like_footer(folded_row: &[String]) -> bool {
    folded_row.iter().any(|c| {
        let t = c.trim_end_matches(':').trim();
        t == "tong" || t == "cong" || t == "tong cong" || t.starts_with("tong cong")
    })
}

pub fn parse_objects(bytes: &[u8]) -> Result<ParsedObjects, AppError> {
    let all = sheet(bytes)?;
    if all.len() < 2 {
        return Err(AppError::bad_request(
            "import_invalid",
            "Tệp không có dòng dữ liệu nào (dòng 1 là tiêu đề).",
        ));
    }
    let (header_row, cols) = detect_object_header(&all).unwrap_or((
        0,
        ObjCols {
            code: 0,
            name: 1,
            kind: 2,
            tax_code: Some(3),
            address: Some(4),
        },
    ));
    let col =
        |r: &Row, ci: Option<usize>| -> String { ci.map(|ci| text(r.get(ci))).unwrap_or_default() };
    let (mut out, mut errs, mut warnings) = (Vec::new(), Errors::default(), Vec::new());
    let mut seen = std::collections::HashSet::new();
    for r in all.iter().skip(header_row + 1) {
        let n = r.number;
        let folded_row: Vec<String> = r.cells().map(|(_, c)| fold_vi(&text(Some(c)))).collect();
        let code = text(r.get(cols.code));
        let name = text(r.get(cols.name));
        let kind = normalize_kind(&text(r.get(cols.kind)));
        let kind_ok = vab_domain::ObjectKind::parse(&kind).is_ok();
        if looks_like_footer(&folded_row) || (name.is_empty() && !kind_ok) {
            continue;
        }
        let o = ObjectRow {
            code,
            name,
            kind,
            tax_code: col(r, cols.tax_code),
            address: col(r, cols.address),
        };
        if o.code.is_empty() || o.name.is_empty() {
            errs.push(format!("Dòng {n}: mã và tên là bắt buộc."));
        }
        if !o.code.is_empty() && !seen.insert(o.code.clone()) {
            errs.push(format!("Dòng {n}: mã {} bị trùng trong tệp.", o.code));
        }
        if !kind_ok {
            errs.push(format!(
                "Dòng {n}: loại \"{}\" phải là customer, supplier, employee hoặc other.",
                o.kind
            ));
        }
        if !o.tax_code.is_empty() && !vab_domain::tax::valid_tax_code(&o.tax_code) {
            warnings.push(format!(
                "Dòng {n}: mã số thuế \"{}\" không đúng định dạng, cần kiểm tra lại.",
                o.tax_code
            ));
        }
        out.push(o);
    }
    if errs.is_empty() {
        Ok(ParsedObjects {
            rows: out,
            warnings,
        })
    } else {
        Err(fail(errs))
    }
}

pub fn parse_opening(bytes: &[u8]) -> Result<Vec<OpeningRow>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    for (n, r) in rows(bytes, 3)? {
        let side = text(r.get(1)).to_lowercase();
        let debit = match side.as_str() {
            "nợ" | "no" | "n" | "debit" | "d" => true,
            "có" | "co" | "c" | "credit" => false,
            _ => {
                errs.push(format!("Dòng {n}: bên \"{side}\" phải là Nợ hoặc Có."));
                continue;
            }
        };
        let Some(amount) = errs.number(n, "Số tiền", money(r.get(2), 0)) else {
            continue;
        };
        let Some(amount) = amount.filter(|a| *a > 0) else {
            errs.push(format!("Dòng {n}: số tiền phải là số nguyên dương."));
            continue;
        };
        let cur = text(r.get(4)).to_uppercase();
        let (original, rate) = if cur.is_empty() {
            (
                decimal(r.get(5), Dot::Thousands).unwrap_or_default(),
                text(r.get(6)).replace(',', "."),
            )
        } else {
            let original = errs.number(n, "Nguyên tệ", decimal(r.get(5), Dot::Thousands));
            let rate = errs.number(n, "Tỷ giá", decimal(r.get(6), Dot::Refuse));
            let (Some(original), Some(rate)) = (original, rate) else {
                continue;
            };
            (original, rate.unwrap_or_default())
        };
        if !cur.is_empty() && (original.is_none() || rate.is_empty()) {
            errs.push(format!(
                "Dòng {n}: số dư ngoại tệ cần đủ tiền tệ, nguyên tệ và tỷ giá."
            ));
        }
        let obj = text(r.get(3));
        out.push(OpeningRow {
            row: n,
            account: text(r.first()),
            debit,
            amount,
            object: (!obj.is_empty()).then_some(obj),
            currency: (!cur.is_empty()).then_some(cur),
            original,
            rate: (!rate.is_empty()).then_some(rate),
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

pub fn parse_stock_items(bytes: &[u8]) -> Result<Vec<StockItemRow>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    let mut seen = std::collections::HashSet::new();
    for (n, r) in rows(bytes, 6)? {
        let method = match text(r.get(3)).to_lowercase().as_str() {
            "" => "moving_average".to_owned(),
            m => m.to_owned(),
        };
        let row = StockItemRow {
            code: text(r.first()),
            name: text(r.get(1)),
            unit: text(r.get(2)),
            method,
            inventory_account: match text(r.get(4)) {
                a if a.is_empty() => "156".to_owned(),
                a => a,
            },
            cogs_account: match text(r.get(5)) {
                a if a.is_empty() => "632".to_owned(),
                a => a,
            },
        };
        if row.code.is_empty() || row.name.is_empty() || row.unit.is_empty() {
            errs.push(format!(
                "Dòng {n}: mã hàng, tên và đơn vị tính là bắt buộc."
            ));
        }
        if !seen.insert(row.code.clone()) {
            errs.push(format!(
                "Dòng {n}: mã hàng {} bị trùng trong tệp.",
                row.code
            ));
        }
        if !matches!(
            row.method.as_str(),
            "moving_average" | "period_average" | "fifo"
        ) {
            errs.push(format!(
                "Dòng {n}: phương pháp \"{}\" phải là moving_average, period_average hoặc fifo.",
                row.method
            ));
        }
        out.push(row);
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

pub fn parse_stock_opening(bytes: &[u8]) -> Result<Vec<StockOpeningRow>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    let mut seen = std::collections::HashSet::new();
    for (n, r) in rows(bytes, 5)? {
        let item = text(r.first());
        let warehouse = text(r.get(1));
        if item.is_empty() || warehouse.is_empty() {
            errs.push(format!("Dòng {n}: mã hàng và mã kho là bắt buộc."));
            continue;
        }
        let Some(date) = date_cell(r.get(2)) else {
            errs.push(format!("Dòng {n}: ngày không hợp lệ (dùng dd/MM/yyyy)."));
            continue;
        };
        let q = errs.number(n, "Số lượng", qty(r.get(3)));
        let amount = errs.number(n, "Giá trị", money(r.get(4), 0));
        let (Some(q), Some(amount)) = (q, amount) else {
            continue;
        };
        let above_zero =
            |t: &str| !t.starts_with('-') && t.bytes().any(|b| (b'1'..=b'9').contains(&b));
        let Some((qty, grouped)) = q.filter(|(t, _)| above_zero(t)) else {
            errs.push(format!(
                "Dòng {n}: số lượng phải lớn hơn 0, tối đa 4 chữ số thập phân."
            ));
            continue;
        };
        let Some(amount) = amount.filter(|a| *a >= 0) else {
            errs.push(format!("Dòng {n}: giá trị phải là số nguyên không âm."));
            continue;
        };
        if !seen.insert((item.clone(), warehouse.clone())) {
            errs.push(format!(
                "Dòng {n}: mặt hàng {item} ở kho {warehouse} bị trùng trong tệp."
            ));
        }
        out.push(StockOpeningRow {
            row: n,
            item,
            warehouse,
            date,
            qty,
            amount,
            grouped,
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}
