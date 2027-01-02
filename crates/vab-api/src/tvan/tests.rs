use super::*;
use serde_json::json;

fn doc<'a>(detail: Option<&'a Value>, xml: Option<&'a str>) -> Doc<'a> {
    Doc {
        seller_tax_code: "0101234567",
        series: "C26TAA",
        number: "12",
        detail,
        xml,
        pos: false,
    }
}

fn info(d: &Doc<'_>) -> TvanInfo {
    info_with(d, "", false)
}

#[test]
fn the_provider_and_the_code_come_from_the_portal_data() {
    let v = json!({ "msttcgp": "0101243150", "hdhhdvu": [{ "ten": "Bút", "ttkhac": [{ "ttruong": "Mã tra cứu", "dlieu": "SAI" }] }],
        "cttkhac": [{ "ttruong": "TransactionID", "kdlieu": "string", "dlieu": "N6F3TW0XMV3A" }] });
    let i = info(&doc(Some(&v), None));
    assert_eq!(
        (i.name.as_str(), i.pdf, i.lookup_code.as_str()),
        ("MISA meInvoice", true, "N6F3TW0XMV3A")
    );
    let v = json!({ "msttcgp": "0106026495-001", "ttkhac": [{ "ttruong": "Số bảo mật", "dlieu": "AB12" }] });
    let i = info(&doc(Some(&v), None));
    assert_eq!(
        (i.name.as_str(), i.pdf, i.lookup_code.as_str()),
        ("M-Invoice", false, "AB12")
    );
    assert_eq!(i.page, "https://tracuuhoadon.minvoice.com.vn/");
    let i = info(&doc(Some(&json!({ "ngcnhat": "tvan_misa" })), None));
    assert_eq!(
        (i.name.as_str(), i.provider, i.pdf, i.captcha),
        ("MISA meInvoice", Some(Provider::Misa), true, false)
    );
    for detail in [
        json!({ "nbten": "Công ty A" }),
        json!({ "msttcgp": "", "nbten": "Công ty A" }),
    ] {
        let i = info(&doc(Some(&detail), None));
        assert_eq!(
            (i.name.as_str(), i.provider, i.pdf, i.captcha),
            ("", None, false, false)
        );
    }
    let i = info(&doc(
        Some(&json!({ "ngcnhat": "tvan_misa", "msttcgp": "0100109106" })),
        None,
    ));
    assert_eq!(
        (i.name.as_str(), i.pdf, i.captcha),
        ("Viettel SInvoice", true, true)
    );
    let i = info(&doc(
        Some(&json!({ "nbten": "Công ty Xăng dầu B12 - PETROLIMEX" })),
        None,
    ));
    assert_eq!(
        (i.name.as_str(), i.provider, i.pdf, i.captcha),
        ("Petrolimex", Some(Provider::Plx), true, true)
    );
    let i = info(&doc(
        Some(
            &json!({ "msttcgp": "0999999999", "ttkhac": [{ "ttruong": "PortalLink", "dlieu": "javascript:alert(1)" }] }),
        ),
        None,
    ));
    assert_eq!(
        (i.name.as_str(), i.link.as_str(), i.tax_code.as_str()),
        ("", "", "0999999999")
    );
}

#[test]
fn a_field_both_sides_have_must_be_equal_and_a_missing_field_is_only_not_matched() {
    let make = |seller: &'static str, series: &'static str, number: &'static str| Doc {
        seller_tax_code: seller,
        series,
        number,
        ..Default::default()
    };
    let all = Match {
        seller: true,
        series: true,
        number: true,
    };
    assert_eq!(
        check(
            "MISA meInvoice",
            &doc(None, None),
            "0101234567",
            "C26TAA",
            "12"
        )
        .unwrap(),
        all
    );
    assert_eq!(
        check(
            "MISA meInvoice",
            &doc(None, None),
            "0101234567",
            "c26taa",
            "0000012"
        )
        .unwrap(),
        all
    );
    for (s, k, n) in [
        ("0101234568", "C26TAA", "12"),
        ("0101234567", "C26TAB", "12"),
        ("0101234567", "C26TAA", "13"),
    ] {
        assert_eq!(
            check("MISA meInvoice", &doc(None, None), s, k, n)
                .unwrap_err()
                .code,
            "tvan_mismatch",
            "{s} {k} {n}"
        );
    }
    let branch = make("0101234567-001", "C26TAA", "12");
    assert_eq!(
        check("M", &branch, "0101234567-001", "C26TAA", "12").unwrap(),
        all
    );
    for other in ["0101234567-002", "0101234567"] {
        assert_eq!(
            check("M", &branch, other, "C26TAA", "12").unwrap_err().code,
            "tvan_mismatch",
            "{other}"
        );
    }
    let m = check("M", &doc(None, None), "", "", "12").unwrap();
    assert_eq!(
        (m, m.header().as_str()),
        (
            Match {
                number: true,
                ..Default::default()
            },
            "number"
        )
    );
    assert_eq!(
        check("M", &doc(None, None), "", "", "").unwrap(),
        Match::default()
    );
    for (d, want) in [
        (make("", "C26TAA", "12"), "series,number"),
        (make("0101234567", "", "12"), "seller,number"),
        (make("0101234567", "C26TAA", ""), "seller,series"),
    ] {
        assert_eq!(
            check("M", &d, "0101234567", "C26TAA", "12")
                .unwrap()
                .header(),
            want
        );
    }
    assert_eq!(
        (
            all.full(),
            all.header().as_str(),
            Match::default().header().as_str()
        ),
        (true, "seller,series,number", "")
    );
}

#[test]
fn every_provider_in_the_directory_has_its_reason() {
    let (mut google, mut cloudflare, mut login, mut not_built, mut no_page, mut direct) =
        (0, 0, 0, 0, 0, 0);
    let mut names = std::collections::HashSet::new();
    for k in KNOWN {
        assert_eq!(k.how.is_some(), k.why.is_empty(), "{}", k.name);
        match k.why {
            "" => direct += 1,
            "google" => google += 1,
            "cloudflare" => cloudflare += 1,
            "login" => login += 1,
            "not_built" => not_built += names.insert(k.name) as usize,
            "no_page" => no_page += 1,
            other => panic!("{}: mã lý do lạ {other}", k.name),
        }
        if k.why == "no_page" {
            assert!(k.page.is_empty() && k.need.is_empty(), "{}", k.name);
        }
    }
    assert_eq!(
        (direct, google + cloudflare, login, not_built, no_page),
        (22, 7, 1, 25, 5)
    );
    assert_eq!((google, cloudflare), (6, 1));
}

#[test]
fn the_reason_is_the_missing_code_first_then_the_page_of_the_provider() {
    let with = |tax: &str, code: &str| {
        let mut v = json!({ "msttcgp": tax });
        if !code.is_empty() {
            v["cttkhac"] = json!([{ "ttruong": "Mã tra cứu", "dlieu": code }]);
        }
        v
    };
    let why = |v: &Value, xml: Option<&str>, pos: bool| {
        info(&Doc {
            detail: Some(v),
            xml,
            pos,
            ..doc(None, None)
        })
        .why
    };
    assert_eq!(why(&with("0101243150", "N6F3"), None, false), "");
    assert_eq!(why(&with("0100109106", "V1"), None, false), "");
    for (tax, want) in [
        ("0106026495", "google"),
        ("0104128565", "google"),
        ("0102519041", "google"),
        ("0106713804", "google"),
        ("0101289966", "google"),
        ("0306784030", "google"),
        ("0309478306", "cloudflare"),
        ("0100100079", "login"),
        ("0302712571", "not_built"),
        ("0101352495", "not_built"),
        ("0102182292", "no_page"),
        ("0101778163", "no_page"),
    ] {
        assert_eq!(why(&with(tax, "X1"), None, false), want, "{tax}");
    }
    for tax in ["0101243150", "0106026495", "0102182292"] {
        assert_eq!(why(&with(tax, ""), None, false), "need_xml", "{tax}");
        assert_eq!(
            why(&with(tax, ""), Some("<HDon/>"), false),
            "no_code",
            "{tax}"
        );
        assert_eq!(why(&with(tax, ""), None, true), "no_code", "{tax}");
    }
    assert_eq!(
        why(&json!({ "msttcgp": "0999999999" }), None, false),
        "unknown"
    );
    assert_eq!(
        why(&with("0999999999", "X1"), Some("<HDon/>"), false),
        "unknown"
    );
    let v = with("0104128565", "");
    let i = info_with(&doc(Some(&v), Some("<HDon/>")), "  AB12CD ", false);
    assert_eq!((i.lookup_code.as_str(), i.why), ("AB12CD", "google"));
    assert!(
        i.page
            .starts_with("https://tracuuhoadon.fpt.com.vn/search.html?")
            && i.page.contains("sec=AB12CD"),
        "{}",
        i.page
    );
    let v = with("0101243150", "N6F3");
    assert_eq!(
        info_with(&doc(Some(&v), None), "KHAC", false).lookup_code,
        "N6F3"
    );
    assert_eq!(
        info_with(&doc(Some(&v), None), "KHAC", true).lookup_code,
        "KHAC"
    );
    assert_eq!(
        info_with(&doc(Some(&v), None), "  ", true).lookup_code,
        "N6F3"
    );
    let eh = with("0314743623", "");
    let xml = "<HDon><DLHDon Id='202611100000011234567890'/></HDon>";
    assert_eq!(why(&eh, Some(xml), false), "");
    assert_eq!(
        why(&eh, Some("<HDon><DLHDon Id='x'/></HDon>"), false),
        "no_code"
    );
}

#[test]
fn the_code_is_read_from_the_xml_outside_the_goods_lines() {
    let x = "<HDon><DLHDon Id=\"d1\"><TTChung><MSTTCGP>0104908371</MSTTCGP></TTChung><NDHDon><DSHHDVu><HHDVu><TTKhac><TTin><TTruong>Mã tra cứu</TTruong><DLieu>DONG</DLieu></TTin></TTKhac></HHDVu></DSHHDVu></NDHDon><TTKhac><TTin><TTruong>MA_TRA_CUU</TTruong><DLieu>K&amp;1</DLieu></TTin></TTKhac></DLHDon></HDon>";
    let i = info(&doc(None, Some(x)));
    assert_eq!(
        (i.name.as_str(), i.lookup_code.as_str()),
        ("ACMAN AC-Invoice", "K&1")
    );
    assert_eq!(
        xml_reference("<HDon><DLHDon Id='202611100000011234567890'/></HDon>").unwrap(),
        "ct_20261110000001_1234567890"
    );
    assert_eq!(xml_reference(x).unwrap_err().code, "tvan_no_code");
}

#[test]
fn html_is_read_with_quotes_entities_and_hidden_cells() {
    let h = "<!-- <input type=hidden name=x value=1> --><script>var a='<input type=\"hidden\" name=\"y\">'</script><INPUT TYPE='hidden' name=\"a$b\" value='1 > 0 &amp; \"q\"'><input type=text name=c><br/>";
    assert_eq!(
        hidden_inputs(h),
        vec![("a$b".to_owned(), "1 > 0 & \"q\"".to_owned())]
    );
    assert_eq!(
        text("<b>Số&nbsp;</b>  h&#243;a &#x111;ơn &khong; &"),
        "Số hóa đơn &khong; &"
    );
    assert_eq!(
        (plain_no("0000012"), plain_no("000"), plain_no("A01")),
        ("12", "0", "A01")
    );
}

const EH: &str = "<table><tr><th>STT</th><th style='display: none'>Ẩn</th><th>Số Seri</th><th>Số hóa đơn</th></tr><tr><td><span id='lblStt'>7</span></td><td style=\"display:none\"><span id=lblData>20261110</span></td><td>C26TAA</td><td>0000012</td></tr></table>";

#[test]
fn the_ehoadondientu_result_must_be_this_invoice() {
    let d = doc(None, None);
    assert_eq!(
        ehoadon_result(EH, &d, "E").unwrap(),
        (
            "ct_20261110_7".to_owned(),
            Match {
                seller: false,
                series: true,
                number: true
            }
        )
    );
    assert_eq!(
        ehoadon_result(&EH.replace("0000012", "13"), &d, "E")
            .unwrap_err()
            .code,
        "tvan_mismatch"
    );
    assert_eq!(
        ehoadon_result("<p>Không có dữ liệu</p>", &d, "E")
            .unwrap_err()
            .code,
        "tvan_not_found"
    );
    assert_eq!(
        ehoadon_result(&EH.replace("20261110", "../x"), &d, "E")
            .unwrap_err()
            .code,
        "tvan_changed"
    );
}

#[test]
fn the_acman_button_is_the_one_on_the_row_of_this_invoice() {
    let row = |n: &str, id: &str| {
        format!(
            "<tr><td>0101234567</td><td>C26TAA</td><td> {n} </td><td><a href=\"javascript:__doPostBack(&#39;ctl00$g${id}$btnDownloadPDF&#39;,&#39;&#39;)\">PDF</a></td></tr>"
        )
    };
    let html = format!(
        "<table>{}{}</table>",
        row("11", "ctl02"),
        row("0012", "ctl03")
    );
    let d = doc(None, None);
    let all = Match {
        seller: true,
        series: true,
        number: true,
    };
    assert_eq!(
        acman_button(&html, &d, "A").unwrap(),
        ("ctl00$g$ctl03$btnDownloadPDF".to_owned(), all)
    );
    assert_eq!(
        acman_button(&row("9", "x"), &d, "A").unwrap_err().code,
        "tvan_mismatch"
    );
    assert_eq!(
        acman_button("<table></table>", &d, "A").unwrap_err().code,
        "tvan_not_found"
    );
    let other = Doc {
        seller_tax_code: "0999999999",
        ..doc(None, None)
    };
    assert_eq!(
        acman_button(&html, &other, "A").unwrap_err().code,
        "tvan_mismatch"
    );
    let no_seller = Doc {
        seller_tax_code: "",
        ..doc(None, None)
    };
    assert_eq!(
        acman_button(&html, &no_seller, "A").unwrap(),
        (
            "ctl00$g$ctl03$btnDownloadPDF".to_owned(),
            Match {
                seller: false,
                series: true,
                number: true
            }
        )
    );
    let no_number = Doc {
        number: "",
        ..doc(None, None)
    };
    assert_eq!(
        acman_button(&html, &no_number, "A").unwrap_err().code,
        "tvan_mismatch"
    );
    assert_eq!(
        acman_button(&row("9", "x"), &no_number, "A").unwrap(),
        (
            "ctl00$g$x$btnDownloadPDF".to_owned(),
            Match {
                seller: true,
                series: true,
                number: false
            }
        )
    );
}
