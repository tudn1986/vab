use super::*;
use crate::trade::{TradeInput, TradeLine};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SellerLine {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub qty: String,
    #[serde(default)]
    pub unit_price: String,
    #[serde(default)]
    pub amount: i64,
    #[serde(default)]
    pub discount: i64,
    #[serde(default)]
    pub vat_code: String,
    #[serde(default)]
    pub vat_amount: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FilledCell {
    pub field: String,
    pub value: String,
    pub state: String,
}

#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct SeenInput {
    #[serde(default)]
    pub cells: Vec<SeenCell>,
}

#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct SeenCell {
    pub line_no: usize,
    pub field: String,
}

fn current(l: &TradeLine, doc_type: Option<&str>, field: &str) -> Option<String> {
    let s = |o: &Option<String>| o.as_deref().unwrap_or("").trim().to_owned();
    Some(match field {
        "item" => s(&l.item),
        "mode" => match (s(&l.item).is_empty(), s(&l.mode).as_str()) {
            (true, _) => "none".into(),
            (false, "") => "stock".into(),
            (false, m) => m.to_owned(),
        },
        "warehouse" => s(&l.warehouse),
        "account" => s(&l.account),
        "department" => s(&l.dims.department),
        "expense_item" => s(&l.dims.expense_item),
        "doc_type" => doc_type.unwrap_or("").to_owned(),
        _ => return None,
    })
}

pub fn tidy(input: &TradeInput) -> Result<TradeInput, AppError> {
    let mut t = input.clone();
    let bad = |n: usize, m: &str| AppError::bad_request("invalid_input", format!("Dòng {n}: {m}"));
    let dt = t.doc_type.clone();
    for (i, l) in t.lines.iter_mut().enumerate() {
        let n = i + 1;
        if let Some(s) = &l.seller
            && [&s.code, &s.unit, &s.qty, &s.unit_price, &s.vat_code]
                .iter()
                .any(|x| x.chars().count() > 100)
                | (s.name.chars().count() > 1000)
        {
            return Err(bad(n, "giá trị gốc trên hóa đơn quá dài."));
        }
        let mut seen = BTreeSet::new();
        for c in &l.filled {
            if !FILL_FIELDS.contains(&c.field.as_str())
                || !matches!(c.state.as_str(), "new" | "seen" | "edited")
                || c.value.chars().count() > 60
                || !seen.insert(c.field.clone())
            {
                return Err(bad(n, "dấu ô VAB điền không hợp lệ."));
            }
        }
        let now: Vec<Option<String>> = l
            .filled
            .iter()
            .map(|c| current(l, dt.as_deref(), &c.field))
            .collect();
        for (c, v) in l.filled.iter_mut().zip(now) {
            if let Some(v) = v {
                if v != c.value.trim() {
                    c.state = "edited".into();
                } else if c.state == "edited" {
                    c.state = "seen".into();
                }
            }
        }
    }
    Ok(t)
}

pub fn strip_marks(t: &mut TradeInput) {
    for l in &mut t.lines {
        l.seller = None;
        l.filled.clear();
    }
}

fn counts(t: &TradeInput) -> (usize, usize) {
    let c = || t.lines.iter().flat_map(|l| &l.filled);
    (c().count(), c().filter(|x| x.state == "new").count())
}

pub fn fill_summary(t: &TradeInput) -> String {
    let mut out = Vec::new();
    let (n, new) = counts(t);
    if n > 0 {
        out.push(format!("VAB điền {n} ô, chưa xem {new}."));
    }
    let mut diff = Vec::new();
    for (i, l) in t.lines.iter().enumerate() {
        let Some(s) = &l.seller else { continue };
        let mut d = Vec::new();
        if l.description.trim() != s.name.trim() {
            d.push("tên".to_owned());
        }
        if l.amount != s.amount {
            d.push(format!("thành tiền {} thành {}", s.amount, l.amount));
        }
        if l.discount.unwrap_or(0) != s.discount {
            d.push(format!(
                "chiết khấu {} thành {}",
                s.discount,
                l.discount.unwrap_or(0)
            ));
        }
        let vat = l.vat_code.as_deref().unwrap_or("").trim();
        if vat != s.vat_code.trim() {
            d.push(format!(
                "thuế suất {} thành {}",
                s.vat_code,
                if vat.is_empty() { "trống" } else { vat }
            ));
        }
        if let (Some(a), Some(b)) = (s.vat_amount, l.vat_amount)
            && a != b
        {
            d.push(format!("tiền thuế {a} thành {b}"));
        }
        if !d.is_empty() {
            diff.push(format!("dòng {} {}", i + 1, d.join(", ")));
        }
    }
    if !diff.is_empty() {
        let more = diff.len().saturating_sub(5);
        diff.truncate(5);
        let more = if more > 0 {
            format!("; và {more} dòng nữa")
        } else {
            String::new()
        };
        out.push(format!("Khác hóa đơn: {}{more}.", diff.join("; ")));
    }
    out.join(" ")
}

pub fn mark_seen(t: &mut TradeInput, i: &SeenInput) -> usize {
    let mut n = 0;
    for (k, l) in t.lines.iter_mut().enumerate() {
        for c in l.filled.iter_mut().filter(|c| c.state == "new") {
            if i.cells.is_empty()
                || i.cells
                    .iter()
                    .any(|x| x.line_no == k + 1 && x.field == c.field)
            {
                c.state = "seen".into();
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(lines: serde_json::Value) -> TradeInput {
        serde_json::from_value(serde_json::json!({ "date": "2026-12-26", "partner": "N1", "doc_type": "service", "lines": lines })).unwrap()
    }

    #[test]
    fn a_cell_changed_by_the_accountant_is_edited_whatever_the_screen_says() {
        let x = t(
            serde_json::json!([{ "amount": 1, "account": "242", "filled": [
            { "field": "account", "value": "6427", "state": "new" }, { "field": "doc_type", "value": "service", "state": "new" }] }]),
        );
        let y = tidy(&x).unwrap();
        assert_eq!(
            y.lines[0]
                .filled
                .iter()
                .map(|c| c.state.as_str())
                .collect::<Vec<_>>(),
            ["edited", "new"]
        );
        assert_eq!(fill_summary(&y), "VAB điền 2 ô, chưa xem 1.");
        let bad = t(
            serde_json::json!([{ "amount": 1, "filled": [{ "field": "x", "value": "", "state": "new" }] }]),
        );
        assert!(tidy(&bad).is_err());
    }

    #[test]
    fn differences_from_the_invoice_are_told() {
        let x = t(
            serde_json::json!([{ "description": "Cước", "amount": 90, "vat_code": "8", "vat_amount": 7,
            "seller": { "name": "Cước Internet", "amount": 100, "vat_code": "10", "vat_amount": 10 } }]),
        );
        assert_eq!(
            fill_summary(&x),
            "Khác hóa đơn: dòng 1 tên, thành tiền 100 thành 90, thuế suất 10 thành 8, tiền thuế 10 thành 7."
        );
    }

    #[test]
    fn marks_are_seen_by_cell_or_all_and_a_copy_has_none() {
        let mut x = t(
            serde_json::json!([{ "amount": 1, "account": "6427", "seller": { "name": "a" }, "filled": [
            { "field": "account", "value": "6427", "state": "new" }, { "field": "mode", "value": "none", "state": "new" }] }]),
        );
        assert_eq!(
            mark_seen(
                &mut x,
                &SeenInput {
                    cells: vec![SeenCell {
                        line_no: 1,
                        field: "mode".into()
                    }]
                }
            ),
            1
        );
        assert_eq!(mark_seen(&mut x, &SeenInput::default()), 1);
        assert_eq!(mark_seen(&mut x, &SeenInput::default()), 0);
        strip_marks(&mut x);
        assert!(x.lines[0].seller.is_none() && x.lines[0].filled.is_empty());
        let j = serde_json::to_string(&x).unwrap();
        assert!(
            !j.contains("filled") && !j.contains("seller"),
            "phiếu nhập tay giữ nguyên dạng đã lưu"
        );
    }
}
