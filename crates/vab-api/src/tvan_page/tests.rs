use super::*;
use crate::tvan::{easy_host, vnpt_hosts};
use serde_json::json;

fn doc() -> Doc<'static> {
    Doc {
        seller_tax_code: "0101234567",
        series: "C26TAA",
        number: "12",
        ..Default::default()
    }
}

#[test]
fn base64_goes_both_ways_and_images_are_judged_by_content() {
    for s in ["", "a", "ab", "abc", "%PDF-1.4 \u{1ec7}"] {
        assert_eq!(unb64(&b64(s.as_bytes())).unwrap(), s.as_bytes());
    }
    assert!(unb64("a*b").is_none());
    assert!(letters(b"<svg onload=alert(1)>").is_none());
    assert_eq!(
        letters(b"GIF89a..").unwrap().image,
        format!("data:image/gif;base64,{}", b64(b"GIF89a.."))
    );
    let png = |w: u32| {
        [
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(),
            &w.to_be_bytes(),
            &150u32.to_be_bytes(),
        ]
        .concat()
    };
    assert_eq!(
        (
            png_size(&png(300)),
            png_size(&png(9000)),
            png_size(b"\x89PNG")
        ),
        (Some((300, 150)), None, None)
    );
}

#[test]
fn calls_in_page_scripts_are_read_with_strings_and_entities() {
    let h = "function showDetailInv(invID, pattern, comId) {}\n<a onclick=\"showDetailInv(&quot;7&quot;, &#39;1/001&#39;,&quot;C)1&quot;)\">";
    assert_eq!(
        quoted::<3>(h, "showDetailInv").unwrap(),
        ["7", "1/001", "C)1"]
    );
    assert_eq!(
        quoted::<2>(
            "<a onclick=\"ajxCall4Portal('a&amp;b','x\\'y')\">",
            "ajxCall4Portal"
        )
        .unwrap(),
        ["a&b", "x'y"]
    );
    assert!(
        quoted::<1>(
            "function ajxCall4Portal(code) {} xajxCall4Portal('1'); ajxCall4Portal('')",
            "ajxCall4Portal"
        )
        .is_none()
    );
    assert_eq!(
        split("a, 'b,c', f(1, 2), {x: 1, y: [2, 3]}"),
        ["a", "'b,c'", "f(1, 2)", "{x: 1, y: [2, 3]}"]
    );
    assert_eq!(literal(r#""\u0110\n\\""#).unwrap(), "Đ\n\\");
}

#[test]
fn pages_say_when_the_code_was_mistyped() {
    for s in [
        "Thông tin mã xác thực không chính xác",
        "Nhập sai mã capcha !",
        "Mã kiểm tra không đúng.",
        "Nhập đúng mã capcha",
    ] {
        assert!(said_wrong(s), "{s}");
    }
    assert!(!said_wrong(&visible(
        "<script>alert('Mã kiểm tra không đúng')</script><style>x</style><p>Mã kiểm tra (*)</p>"
    )));
}

#[test]
fn the_shown_invoice_must_carry_seller_series_and_number() {
    let ok = |h: &str| check_text("X", &doc(), h).is_ok();
    assert!(ok(
        "<p>MST: 0 1 0 1 2 3 4 5 6 7</p><b>1C26TAA</b> Số: <i>00000012</i>"
    ));
    assert!(ok("0101234567 c26taa 12"));
    assert!(
        !ok("0101234567 C26TAA 112") && !ok("0101234567 C26TAB 12") && !ok("0101234568 C26TAA 12")
    );
    assert!(!ok("0101234567 C26TAA <script>12</script>"));
    let all = Match {
        seller: true,
        series: true,
        number: true,
    };
    assert_eq!(
        check_text("X", &doc(), "MST0101234567 C26TAA 00000012").unwrap(),
        all
    );
    let make = |seller: &'static str, series: &'static str, number: &'static str| Doc {
        seller_tax_code: seller,
        series,
        number,
        ..Default::default()
    };
    for (d, want) in [
        (make("", "C26TAA", "12"), "series,number"),
        (make("0101234567", "", "12"), "seller,number"),
        (make("0101234567", "C26TAA", ""), "seller,series"),
    ] {
        assert_eq!(
            check_text("X", &d, "0101234567 C26TAA 12")
                .unwrap()
                .header(),
            want
        );
    }
    assert!(check_text("X", &make("0101234567", "", "12"), "0101234567 C26TAA 99").is_err());
}

#[test]
fn a_branch_tax_code_is_compared_with_its_tail() {
    let branch = Doc {
        seller_tax_code: "0101234567-001",
        ..doc()
    };
    assert!(check_text("X", &branch, "MST: 0101234567-001 C26TAA 12").is_ok());
    assert!(check_text("X", &branch, "MST: 0101234567 - 001 C26TAA 12").is_ok());
    for page in ["MST: 0101234567-002 C26TAA 12", "MST: 0101234567 C26TAA 12"] {
        assert_eq!(
            check_text("X", &branch, page).unwrap_err().code,
            "tvan_mismatch",
            "{page}"
        );
    }
    assert!(check_text("X", &doc(), "MST: 0101234567-001 C26TAA 12").is_err());
    assert!(
        check_text(
            "X",
            &doc(),
            "Công ty mẹ 0101234567; chi nhánh 0101234567-001. C26TAA 12"
        )
        .is_ok()
    );
}

#[test]
fn the_portals_are_this_sellers_own() {
    assert_eq!(
        easy_host("0101234567", "http://0101234567hd.easyinvoice.com.vn/x").unwrap(),
        "0101234567hd.easyinvoice.com.vn"
    );
    for l in [
        "https://0999999999hd.easyinvoice.vn",
        "https://ke-xau.example",
        "",
    ] {
        assert_eq!(
            easy_host("0101234567", l).unwrap(),
            "0101234567hd.easyinvoice.vn"
        );
    }
    assert!(easy_host("evil.example/", "").is_none());
    assert_eq!(
        vnpt_hosts(
            "0101234567",
            "https://Abc-tt78.vnpt-invoice.com.vn/?strFkey=1"
        ),
        ["abc-tt78.vnpt-invoice.com.vn"]
    );
    assert_eq!(
        vnpt_hosts("0101234567", "https://vnpt-invoice.com.vn.ke-xau.example"),
        [
            "0101234567-tt78.vnpt-invoice.com.vn",
            "portaltool-miennam.vnpt-invoice.com.vn"
        ]
    );
}

#[test]
fn the_thaison_form_and_links_are_the_right_ones() {
    let f = |n: &str, t: &str| {
        format!(
            "<form action='/x'><input name='{n}'><img id=\"CaptchaImage\" src=\"/DefaultCaptcha/Generate?t={t}\"/><input id=CaptchaDeText name=\"CaptchaDeText\" type=hidden value='{t}'></form>"
        )
    };
    let h = format!("{}{}", f("Khac", "a1"), f("MaNhanHoaDon", "b2"));
    assert_eq!(
        thaison_form(&h).unwrap(),
        ("b2".into(), "/DefaultCaptcha/Generate?t=b2".into())
    );
    assert!(thaison_form(&h.replace("/Default", "//ke-xau.example/")).is_none());
    let h = "<a href='/tra-cuu/tai-hoa-don-dien-tu?id=1&amp;format=pdf'></a><a href='/tra-cuu/tai-hoa-don-dien-tu?id=1&amp;format=xml'></a>
        <a href='https://einvoice.vn/tra-cuu/xem-hoa-don?code=K1&amp;v=2#trang'></a><a href='/tra-cuu/xem-hoa-don?code=KHAC'></a><script>`/tra-cuu/xem-hoa-don?code=K1${x}`</script>";
    assert_eq!(
        thaison_links(h, "K1"),
        [
            "/tra-cuu/xem-hoa-don?code=K1&v=2",
            "/tra-cuu/tai-hoa-don-dien-tu?id=1&format=pdf"
        ]
    );
}

fn easy_page(auto: &str) -> String {
    let html = "<div class='VATTEMP'><script>x</script><table><thead><tr><th>T</th></tr></thead><tbody><tr id=1><td><table><tr><td>a</td></tr></table></td></tr><tr id=2></tr><tr id=3></tr></tbody></table><div class='x pagination'>1 2</div></div>";
    let v = json!({ "str": html })
        .to_string()
        .replace('&', "&amp;")
        .replace('"', "&quot;");
    format!("<input id=\"InvData\" value=\"{v}\"/><script>function showInv(str, a) {{}} var model = {{ IsAutoRow: {auto}, IsRowPerPage: false, toolbarType: 'DA_LIEU' }};
        $.ajax({{ success: function (data) {{ showInv(data.str, '', false, 5, '1', 'k', false, 1, 2, model, 'abcdefghij0123456789xyz'); }} }});</script>")
}

#[test]
fn the_easyinvoice_result_is_split_by_rows_as_its_template_says() {
    let e = easy_result(&easy_page("false")).unwrap();
    assert_eq!(
        (e.token.as_str(), e.rows, e.plain),
        ("abcdefghij0123456789xyz", 2, true)
    );
    let p = easy_pages(&e);
    let two: Vec<&str> = p
        .split("<p style='page-break-before: always'></p>")
        .collect();
    assert_eq!(two.len(), 2);
    assert!(
        two[0].contains("id=1")
            && two[0].contains("<td>a</td>")
            && two[0].contains("id=2")
            && !two[0].contains("id=3")
    );
    assert!(
        !two[1].contains("id=1")
            && two[1].contains("id=3")
            && two[1].contains("<th>T</th>")
            && two[1].ends_with("</div>")
    );
    assert!(!p.contains("<script") && !p.contains("pagination"));
    assert_eq!(
        easy_pages(&easy_result(&easy_page("true")).unwrap())
            .matches("VATTEMP")
            .count(),
        1
    );
    assert!(easy_result("<input id=\"InvData\" value=\"&#x27;&#x27;\" />").is_none());
}
