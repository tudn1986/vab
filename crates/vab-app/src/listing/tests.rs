use super::*;
use serde_json::json;

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn rec(
    no: &str,
    t: &str,
    st: &str,
    date: &str,
    memo: &str,
    lines: &[(&str, &str, i64)],
) -> GridRec {
    let total: i64 = lines.iter().map(|l| l.2).sum();
    GridRec {
        head: obj(json!({ "id": no, "voucher_no": no, "voucher_type": t, "status": st, "posting_date": date, "memo": memo, "total": total })),
        lines: lines
            .iter()
            .enumerate()
            .map(|(i, (d, c, a))| obj(json!({ "line_no": i + 1, "debit_account": d, "credit_account": c, "amount": a })))
            .collect(),
    }
}

fn data() -> Vec<GridRec> {
    vec![
        rec(
            "PC01",
            "PC",
            "posted",
            "2026-12-01",
            "Chi trả tiền điện",
            &[("642", "1111", 900), ("1331", "1111", 90)],
        ),
        rec(
            "PT01",
            "PT",
            "posted",
            "2026-12-02",
            "Thu tiền bán hàng",
            &[("1111", "131", 5000)],
        ),
        rec(
            "PC02",
            "PC",
            "draft",
            "2026-12-03",
            "Tạm ứng",
            &[("141", "1111", 300)],
        ),
        rec(
            "PC03",
            "PC",
            "cancelled",
            "2026-12-04",
            "Hủy",
            &[("642", "1111", 7000)],
        ),
    ]
}

fn q() -> GridQuery {
    GridQuery {
        limit: 50,
        ..Default::default()
    }
}

#[test]
fn tim_khong_dau_khong_phan_biet_hoa_thuong() {
    assert_eq!(fold("Chi trả TIỀN ĐIỆN"), "chi tra tien dien");
    let p = run(
        data(),
        &GridQuery {
            q: Some("tien dien".into()),
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 1);
    assert_eq!(p.rows[0]["voucher_no"], "PC01");
    let p = run(
        data(),
        &GridQuery {
            q: Some("TIỀN".into()),
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 2);
}

#[test]
fn tong_tach_thu_chi_bo_huy_nhap_ghi_rieng() {
    let p = run(data(), &q()).unwrap();
    assert_eq!(p.totals.posted_receipt, 5000);
    assert_eq!(p.totals.posted_payment, 990);
    assert_eq!(p.totals.unposted_payment, 300);
    assert_eq!(p.totals.unposted_count, 1);
    assert_eq!(p.totals.cancelled_count, 1);
    assert_eq!(p.status_counts["posted"], 2);
    assert_eq!(p.totals.sums["total"], 5000 + 990 + 300);
}

#[test]
fn sap_theo_so_tien_tren_ca_bo_loc_roi_moi_chia_trang() {
    let p = run(
        data(),
        &GridQuery {
            sort: vec![("total".into(), false)],
            limit: 1,
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 4);
    assert_eq!(p.rows.len(), 1);
    assert_eq!(p.rows[0]["voucher_no"], "PC03");
    let p = run(
        data(),
        &GridQuery {
            sort: vec![("total".into(), false)],
            limit: 1,
            offset: 1,
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.rows[0]["voucher_no"], "PT01");
}

#[test]
fn mac_dinh_ngay_giam_dan() {
    let p = run(data(), &q()).unwrap();
    let nos: Vec<&str> = p
        .rows
        .iter()
        .map(|r| r["voucher_no"].as_str().unwrap())
        .collect();
    assert_eq!(nos, ["PC03", "PC02", "PT01", "PC01"]);
}

#[test]
fn loc_cot_cap_dong_khi_xem_theo_chung_tu() {
    let f = GridCond {
        field: "debit_account".into(),
        op: "prefix".into(),
        value: json!("642"),
    };
    let p = run(
        data(),
        &GridQuery {
            filters: vec![f.clone()],
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 2);
    let pc01 = p.rows.iter().find(|r| r["voucher_no"] == "PC01").unwrap();
    assert_eq!(pc01["debit_account"], "642, 1331");
    let p = run(
        data(),
        &GridQuery {
            filters: vec![f],
            line_grain: true,
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 2);
    assert_eq!(p.vouchers, 2);
    assert!(p.rows.iter().all(|r| r["debit_account"] == "642"));
}

#[test]
fn tong_tien_khong_doi_khi_doi_cach_xem() {
    let a = run(data(), &q()).unwrap();
    let b = run(
        data(),
        &GridQuery {
            line_grain: true,
            ..q()
        },
    )
    .unwrap();
    assert_eq!(a.totals, b.totals);
    assert_eq!(b.total, 5);
    assert_eq!(a.lines, 5);
}

#[test]
fn loc_so_tien_ngay_trang_thai() {
    let f = |field: &str, op: &str, value: Value| GridCond {
        field: field.into(),
        op: op.into(),
        value,
    };
    let p = run(
        data(),
        &GridQuery {
            filters: vec![f("total", "gte", json!(990))],
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 3);
    let p = run(
        data(),
        &GridQuery {
            filters: vec![f(
                "posting_date",
                "between",
                json!(["2026-12-02", "2026-12-03"]),
            )],
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 2);
    let p = run(
        data(),
        &GridQuery {
            status: Some("posted".into()),
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 2);
    assert_eq!(p.status_counts["draft"], 1);
    let p = run(
        data(),
        &GridQuery {
            status: Some("waiting".into()),
            ..q()
        },
    )
    .unwrap();
    assert_eq!(p.total, 1);
}

#[test]
fn cot_la_va_dieu_kien_sai_bi_tu_choi() {
    let bad = GridCond {
        field: "password_hash".into(),
        op: "in".into(),
        value: json!("x"),
    };
    assert!(
        run(
            data(),
            &GridQuery {
                filters: vec![bad],
                ..q()
            }
        )
        .is_err()
    );
    let bad = GridCond {
        field: "total".into(),
        op: "contains".into(),
        value: json!("x"),
    };
    assert!(
        run(
            data(),
            &GridQuery {
                filters: vec![bad],
                ..q()
            }
        )
        .is_err()
    );
    assert!(
        run(
            data(),
            &GridQuery {
                sort: vec![("v.id; DROP".into(), true)],
                ..q()
            }
        )
        .is_err()
    );
}

#[test]
fn doc_tham_so() {
    let mut p = std::collections::HashMap::new();
    p.insert("sort".to_owned(), "total:desc,voucher_no:asc".to_owned());
    p.insert("grain".to_owned(), "line".to_owned());
    p.insert(
        "filter".to_owned(),
        r#"[{"field":"credit_account","op":"prefix","value":"111"}]"#.to_owned(),
    );
    let g = parse_query(&p).unwrap();
    assert_eq!(
        g.sort,
        vec![("total".to_owned(), false), ("voucher_no".to_owned(), true)]
    );
    assert!(g.line_grain);
    assert_eq!(g.filters.len(), 1);
    p.insert("filter".to_owned(), "khong phai json".to_owned());
    assert!(parse_query(&p).is_err());
}
