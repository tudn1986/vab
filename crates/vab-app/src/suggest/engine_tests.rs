use super::*;

const SELLER: &str = "Công ty TNHH Viễn thông Minh Họa";

fn cat() -> Catalog {
    let mut c = Catalog {
        default_direct: "6427".into(),
        default_service: "6427".into(),
        ..Default::default()
    };
    for (a, ok) in [
        ("6427", true),
        ("6417", true),
        ("242", true),
        ("153", true),
        ("156", true),
        ("6422", false),
    ] {
        c.accounts.insert(a.into(), (format!("TK {a}"), ok));
    }
    let item = |name: &str, unit: &str, inv: &str| CatItem {
        name: name.into(),
        unit: unit.into(),
        active: true,
        inventory_account: inv.into(),
        ..Default::default()
    };
    c.items
        .insert("CAP6".into(), item("Cáp mạng loại 6", "mét", "156"));
    c.items
        .insert("GIAY".into(), item("Giấy in A4 70gsm", "ream", "156"));
    c.warehouses
        .insert("KHO".into(), ("Kho chính".into(), true));
    c.warehouses.insert("KHO2".into(), ("Kho phụ".into(), true));
    for (k, v) in [
        ("department", "VP"),
        ("department", "BH"),
        ("expense_item", "VT"),
        ("project", "CT1"),
    ] {
        c.dims.insert((k.into(), v.into()), (v.into(), true));
    }
    c
}

fn svc(n: usize, name: &str, acc: &str) -> PastLine {
    PastLine {
        voucher_id: format!("v{n}"),
        voucher_no: format!("PKT-{n:03}"),
        date: format!("2026-{:02}-28", n % 12 + 1),
        line_no: 1,
        visible: true,
        desc: name.into(),
        item: Some(String::new()),
        mode: Some("none".into()),
        warehouse: Some(String::new()),
        account: Some(acc.into()),
        department: Some("VP".into()),
        expense_item: Some("VT".into()),
        vat_code: "10".into(),
        net: 2_000_000,
        ..Default::default()
    }
}

fn cable(n: usize, boxes: f64) -> PastLine {
    PastLine {
        item: Some("CAP6".into()),
        mode: Some("stock".into()),
        warehouse: Some("KHO".into()),
        account: Some("156".into()),
        seller_code: "CB6".into(),
        seller_name: "Cáp mạng CAT6 305m".into(),
        seller_unit: "thùng".into(),
        seller_qty: boxes,
        seller_price: 1_900_000.0,
        unit: "mét".into(),
        qty: boxes * 305.0,
        ..svc(n, "Cáp CAT6", "156")
    }
}

fn new(code: &str, name: &str, unit: &str, qty: f64, price: f64) -> NewLine {
    NewLine {
        code: code.into(),
        name: name.into(),
        unit: unit.into(),
        qty,
        unit_price: price,
        amount: (qty.max(1.0) * price) as i64,
        vat_code: "10".into(),
        ..Default::default()
    }
}

fn run_with(cfg: &SuggestConfig, lines: &[NewLine], past: &[PastLine]) -> SuggestResult {
    suggest(&Input {
        cfg,
        seller_name: SELLER,
        lines,
        past,
        heads: &[],
        catalog: &cat(),
        foreign: false,
    })
}
fn run(lines: &[NewLine], past: &[PastLine]) -> SuggestResult {
    run_with(&SuggestConfig::default(), lines, past)
}
fn f<'a>(r: &'a SuggestResult, l: usize, k: &str) -> &'a SuggestField {
    r.lines[l]
        .fields
        .iter()
        .find(|f| f.field == k)
        .unwrap_or_else(|| panic!("{k}: {:?}", r.lines[l]))
}
fn has(r: &SuggestResult, l: usize, k: &str) -> bool {
    r.lines[l].fields.iter().any(|f| f.field == k)
}
fn no_fill(r: &SuggestResult) {
    assert!(r.doc_type.as_ref().is_none_or(|d| !d.prefill));
    for l in &r.lines {
        for f in &l.fields {
            assert!(!f.prefill, "{f:?}");
        }
    }
}

#[test]
fn eleven_months_of_the_same_service_fill_the_account_and_show_the_vouchers() {
    let past: Vec<_> = (1..=11)
        .map(|n| svc(n, &format!("Cước Internet tháng {n}/2026"), "6427"))
        .collect();
    let r = run(
        &[new(
            "",
            "Cước Internet tháng 12/2026",
            "tháng",
            1.0,
            2_000_000.0,
        )],
        &past,
    );
    let a = f(&r, 0, "account");
    assert_eq!(
        (a.label.as_str(), a.prefill, a.options.len()),
        ("thong_nhat", true, 1)
    );
    assert_eq!(
        (
            a.options[0].value.as_str(),
            a.options[0].count,
            a.options[0].total
        ),
        ("6427", 11, 11)
    );
    assert_eq!(a.options[0].evidence.len(), 11);
    assert_eq!(a.options[0].why, "Cùng tên hàng, dịch vụ, 11/11 phiếu");
    assert!(f(&r, 0, "department").prefill && f(&r, 0, "expense_item").prefill);
    assert!(
        !has(&r, 0, "item"),
        "dịch vụ chưa từng có mã hàng thì không nêu mã hàng"
    );
    assert_eq!(r.doc_type.as_ref().unwrap().options[0].value, "service");
    assert!(r.doc_type.as_ref().unwrap().prefill);
}

#[test]
fn two_vouchers_are_not_enough_and_two_ways_are_a_choice() {
    let past = vec![
        svc(1, "Cước Internet", "6427"),
        svc(2, "Cước Internet", "6427"),
    ];
    let r = run(&[new("", "Cước Internet T12/2026", "", 0.0, 0.0)], &past);
    let a = f(&r, 0, "account");
    assert_eq!(
        (a.label.as_str(), a.prefill, a.note.as_str()),
        ("tham_khao", false, "Mới có 2 phiếu.")
    );
    no_fill(&r);

    let mut past: Vec<_> = (1..=5).map(|n| svc(n, "Cước Internet", "6427")).collect();
    past.push(svc(6, "Cước Internet", "6417"));
    past.push(svc(7, "Cước Internet", "6417"));
    let r = run(&[new("", "Cước Internet T12/2026", "", 0.0, 0.0)], &past);
    let a = f(&r, 0, "account");
    assert_eq!(
        (a.label.as_str(), a.prefill, a.options.len()),
        ("can_chon", false, 2)
    );
    assert_eq!((a.options[0].count, a.options[1].count), (5, 2));
    assert!(
        a.note.contains("Đã đổi cách ghi từ phiếu PKT-006"),
        "{}",
        a.note
    );
    assert!(f(&r, 0, "department").prefill, "bộ phận vẫn thống nhất");
}

#[test]
fn stock_lines_give_item_warehouse_and_the_unit_factor() {
    let past: Vec<_> = (1..=4).map(|n| cable(n, n as f64)).collect();
    let r = run(
        &[new("CB6", "Cáp mạng CAT6 305m", "thùng", 2.0, 1_900_000.0)],
        &past,
    );
    assert_eq!(
        (
            f(&r, 0, "item").options[0].value.as_str(),
            f(&r, 0, "item").prefill
        ),
        ("CAP6", true)
    );
    assert_eq!(f(&r, 0, "item").options[0].basis, "same_code");
    let k = f(&r, 0, "factor");
    assert_eq!(
        (
            k.options[0].value.as_str(),
            k.options[0].name.as_str(),
            k.prefill
        ),
        ("305", "1 thùng = 305 mét", true)
    );
    assert!(f(&r, 0, "warehouse").prefill && f(&r, 0, "mode").prefill);
    assert!(
        !has(&r, 0, "account"),
        "hàng nhập kho dùng TK kho của mã hàng"
    );
    assert_eq!(r.doc_type.unwrap().options[0].value, "domestic_stock");
}

#[test]
fn a_reused_seller_code_or_another_specification_is_not_the_same_goods() {
    let past: Vec<_> = (1..=4).map(|n| cable(n, 1.0)).collect();
    let r = run(
        &[new("CB6", "Kìm bấm đầu dây", "cái", 1.0, 90_000.0)],
        &past,
    );
    no_fill(&r);
    assert!(
        r.lines[0]
            .notes
            .iter()
            .any(|x| x.contains("từng dùng cho tên hàng khác")),
        "{:?}",
        r.lines[0].notes
    );
    let r = run(
        &[new("", "Cáp mạng CAT5 305m", "thùng", 1.0, 1_900_000.0)],
        &past,
    );
    no_fill(&r);
}

#[test]
fn a_unit_without_a_conversion_holds_the_item() {
    let past: Vec<_> = (1..=4)
        .map(|n| PastLine {
            seller_unit: String::new(),
            seller_qty: 0.0,
            ..cable(n, 1.0)
        })
        .collect();
    let r = run(
        &[new("CB6", "Cáp mạng CAT6 305m", "thùng", 2.0, 1_900_000.0)],
        &past,
    );
    assert_eq!(f(&r, 0, "item").label, "thong_nhat");
    for k in ["item", "mode", "warehouse"] {
        assert!(!f(&r, 0, k).prefill, "{k}");
    }
    assert!(
        r.lines[0]
            .notes
            .iter()
            .any(|x| x.contains("chưa có quy đổi")),
        "{:?}",
        r.lines[0].notes
    );
}

#[test]
fn asset_accounts_big_amounts_new_vat_and_price_jumps_are_never_filled() {
    let past: Vec<_> = (1..=4)
        .map(|n| PastLine {
            unit_price: 2_000_000.0,
            unit: "cái".into(),
            ..svc(n, "Bộ phát wifi AX3000", "242")
        })
        .collect();
    let r = run(
        &[new("", "Bộ phát wifi AX3000", "cái", 1.0, 2_000_000.0)],
        &past,
    );
    assert_eq!(f(&r, 0, "account").label, "thong_nhat");
    no_fill(&SuggestResult {
        doc_type: None,
        ..r.clone()
    });
    assert!(r.lines[0].holds[0].contains("242"));

    let past: Vec<_> = (1..=4)
        .map(|n| PastLine {
            unit_price: 2_000_000.0,
            unit: "cái".into(),
            ..svc(n, "Bảo trì máy", "6427")
        })
        .collect();
    let ok = new("", "Bảo trì máy", "cái", 1.0, 2_100_000.0);
    assert!(f(&run(std::slice::from_ref(&ok), &past), 0, "account").prefill);
    for (n, want) in [
        (
            NewLine {
                vat_code: "8".into(),
                ..ok.clone()
            },
            "Thuế suất",
        ),
        (
            NewLine {
                unit_price: 2_700_000.0,
                ..ok.clone()
            },
            "tăng 35 phần trăm",
        ),
        (
            NewLine {
                unit_price: 1_000_000.0,
                ..ok.clone()
            },
            "giảm 50 phần trăm",
        ),
        (
            NewLine {
                amount: 30_000_000,
                ..ok.clone()
            },
            "30.000.000",
        ),
    ] {
        let r = run(&[n], &past);
        assert!(
            r.lines[0].holds.iter().any(|h| h.contains(want)),
            "{want}: {:?}",
            r.lines[0].holds
        );
        assert!(r.lines[0].fields.iter().all(|f| !f.prefill));
    }
}

#[test]
fn weak_bases_only_inform() {
    let past: Vec<_> = (1..=5)
        .map(|n| svc(n, "Lắp đặt mạng nội bộ văn phòng", "6427"))
        .collect();
    let r = run(&[new("", "Lắp đặt mạng văn phòng", "", 0.0, 0.0)], &past);
    assert_eq!(
        (
            f(&r, 0, "account").label.as_str(),
            f(&r, 0, "account").options[0].basis.as_str()
        ),
        ("tham_khao", "similar")
    );
    no_fill(&r);
    let r = run(&[new("", "Tư vấn an toàn", "", 0.0, 0.0)], &past);
    assert_eq!(f(&r, 0, "account").options[0].basis, "habit");
    no_fill(&r);
    let mut o: Vec<_> = (1..=5)
        .map(|n| PastLine {
            seller: Seller::Other,
            seller_label: "NCC X".into(),
            ..svc(n, "Thuê máy chủ", "6427")
        })
        .collect();
    let r = run(&[new("", "Thuê máy chủ", "", 0.0, 0.0)], &o);
    assert_eq!(f(&r, 0, "account").options[0].basis, "other");
    no_fill(&r);
    let c = SuggestConfig {
        others: false,
        ..Default::default()
    };
    assert_eq!(
        f(
            &run_with(&c, &[new("", "Thuê máy chủ", "", 0.0, 0.0)], &o),
            0,
            "account"
        )
        .options[0]
            .basis,
        "default"
    );
    o.iter_mut().for_each(|p| p.seller = Seller::Branch);
    let r = run(&[new("", "Thuê máy chủ", "", 0.0, 0.0)], &o);
    assert_eq!(f(&r, 0, "account").options[0].basis, "branch");
    no_fill(&r);
    let r = run(&[new("", "Giấy in A4 70gsm", "ream", 1.0, 1.0)], &[]);
    assert_eq!(
        (
            f(&r, 0, "item").options[0].value.as_str(),
            f(&r, 0, "item").options[0].basis.as_str()
        ),
        ("GIAY", "catalog")
    );
    no_fill(&r);
    let r = run(
        &[NewLine {
            map_item: "CAP6".into(),
            map_account: "6427".into(),
            ..new("", "Dây gì đó", "", 0.0, 0.0)
        }],
        &[],
    );
    assert_eq!(f(&r, 0, "item").options[0].basis, "similar");
    no_fill(&r);
}

#[test]
fn unseen_cells_do_not_become_a_habit_and_an_edit_breaks_the_agreement() {
    let mut past: Vec<_> = (1..=4).map(|n| svc(n, "Cước Internet", "6427")).collect();
    past[0].unseen.insert("account".into());
    past[1].unseen.insert("account".into());
    let r = run(&[new("", "Cước Internet", "", 0.0, 0.0)], &past);
    assert_eq!(
        (
            f(&r, 0, "account").options[0].count,
            f(&r, 0, "account").prefill
        ),
        (2, false)
    );
    assert!(
        f(&r, 0, "department").prefill,
        "ô khác của phiếu đó vẫn tính"
    );

    let mut past: Vec<_> = (1..=4).map(|n| svc(n, "Cước Internet", "6427")).collect();
    past[3].edited.insert("account".into());
    let r = run(&[new("", "Cước Internet", "", 0.0, 0.0)], &past);
    assert_eq!(
        (
            f(&r, 0, "account").label.as_str(),
            f(&r, 0, "account").prefill
        ),
        ("can_chon", false)
    );
}

#[test]
fn the_ledger_can_contradict_the_vouchers() {
    let mut past: Vec<_> = (1..=4)
        .map(|n| svc(n, "Bảo hành thiết bị", "6427"))
        .collect();
    past[1].moved = Some(Moved {
        account: "242".into(),
        voucher_no: "PKT-099".into(),
    });
    let r = run(&[new("", "Bảo hành thiết bị", "", 0.0, 0.0)], &past);
    let a = f(&r, 0, "account");
    assert_eq!(
        (a.label.as_str(), a.prefill, a.options.len()),
        ("can_chon", false, 2)
    );
    assert!(a.note.contains("242") && a.note.contains("PKT-099"));
}

#[test]
fn closed_accounts_are_named_but_not_offered_and_blanks_keep_a_field_open() {
    let past: Vec<_> = (1..=4).map(|n| svc(n, "Cước Internet", "6422")).collect();
    let r = run(&[new("", "Cước Internet", "", 0.0, 0.0)], &past);
    let a = f(&r, 0, "account");
    assert!(a.options.is_empty() && a.note.contains("6422"));
    let mut past: Vec<_> = (1..=11).map(|n| svc(n, "Cước Internet", "6427")).collect();
    past[0].department = Some(String::new());
    past[1].department = Some(String::new());
    let r = run(&[new("", "Cước Internet", "", 0.0, 0.0)], &past);
    let d = f(&r, 0, "department");
    assert_eq!(
        (
            d.label.as_str(),
            d.prefill,
            d.options[0].count,
            d.options[0].total
        ),
        ("tham_khao", false, 9, 11)
    );
}

#[test]
fn vouchers_the_user_may_not_open_are_only_counted() {
    let mut past: Vec<_> = (1..=4).map(|n| svc(n, "Cước Internet", "6427")).collect();
    past[0].visible = false;
    let r = run(&[new("", "Cước Internet", "", 0.0, 0.0)], &past);
    let o = &f(&r, 0, "account").options[0];
    assert_eq!((o.count, o.evidence.len(), o.hidden), (4, 3, 1));
    assert!(!format!("{r:?}").contains("PKT-001"));
}

#[test]
fn a_chosen_item_or_account_moves_the_dependent_fields() {
    let mut past: Vec<_> = (1..=4).map(|n| cable(n, 1.0)).collect();
    for n in 5..=7 {
        past.push(PastLine {
            warehouse: Some("KHO2".into()),
            item: Some("GIAY".into()),
            ..cable(n, 1.0)
        });
    }
    let base = new("CB6", "Cáp mạng CAT6 305m", "thùng", 1.0, 1_900_000.0);
    let r = run(std::slice::from_ref(&base), &past);
    assert_eq!(f(&r, 0, "item").label, "can_chon");
    assert!(
        !has(&r, 0, "warehouse"),
        "chưa chọn mã hàng thì chưa nêu kho"
    );
    let r = run(
        &[NewLine {
            given_item: Some("CAP6".into()),
            ..base
        }],
        &past,
    );
    assert_eq!(
        (
            f(&r, 0, "warehouse").options[0].value.as_str(),
            f(&r, 0, "warehouse").prefill
        ),
        ("KHO", true)
    );

    let mut past: Vec<_> = (1..=3).map(|n| svc(n, "Cước Internet", "6427")).collect();
    for n in 4..=6 {
        past.push(PastLine {
            department: Some("BH".into()),
            ..svc(n, "Cước Internet", "6417")
        });
    }
    let r = run(
        &[NewLine {
            given_account: Some("6417".into()),
            ..new("", "Cước Internet", "", 0.0, 0.0)
        }],
        &past,
    );
    assert_eq!(
        (
            f(&r, 0, "department").options[0].value.as_str(),
            f(&r, 0, "department").prefill
        ),
        ("BH", true)
    );
    assert!(!f(&r, 0, "account").prefill);
}

#[test]
fn projects_come_from_the_latest_voucher_and_are_never_filled() {
    let past: Vec<_> = (1..=5)
        .map(|n| PastLine {
            project: Some("CT1".into()),
            ..svc(n, "Cước Internet", "6427")
        })
        .collect();
    let r = run(&[new("", "Cước Internet", "", 0.0, 0.0)], &past);
    assert_eq!(
        (
            f(&r, 0, "project").label.as_str(),
            f(&r, 0, "project").prefill
        ),
        ("tham_khao", false)
    );
}

#[test]
fn show_mode_fills_nothing_and_off_says_nothing() {
    let past: Vec<_> = (1..=5).map(|n| svc(n, "Cước Internet", "6427")).collect();
    let l = [new("", "Cước Internet", "", 0.0, 0.0)];
    let show = SuggestConfig {
        mode: "show".into(),
        ..Default::default()
    };
    let r = run_with(&show, &l, &past);
    assert_eq!(f(&r, 0, "account").label, "thong_nhat");
    no_fill(&r);
    let off = SuggestConfig {
        mode: "off".into(),
        ..Default::default()
    };
    assert_eq!(run_with(&off, &l, &past), SuggestResult::default());
}

#[test]
fn no_history_gives_signs_not_accounts_except_the_declared_default() {
    let mut c = cat();
    c.default_service.clear();
    c.default_direct.clear();
    let r = suggest(&Input {
        cfg: &SuggestConfig::default(),
        seller_name: SELLER,
        lines: &[new("", "Tư vấn hệ thống", "gói", 1.0, 5.0)],
        past: &[],
        heads: &[],
        catalog: &c,
        foreign: false,
    });
    assert!(r.lines[0].fields.is_empty());
    assert_eq!(
        r.lines[0].notes,
        ["Có thể là dịch vụ, không qua kho.", "Chưa có căn cứ."]
    );
}

#[test]
fn equal_lines_share_a_group_and_the_result_is_stable() {
    let l = [
        new("", "Cước T1", "", 0.0, 0.0),
        new("", "Phí A", "", 0.0, 0.0),
        new("", "Cước T2", "", 0.0, 0.0),
    ];
    let past: Vec<_> = (1..=5).map(|n| svc(n, "Cước T3", "6427")).collect();
    let r = run(&l, &past);
    assert_eq!(
        r.lines.iter().map(|l| l.group).collect::<Vec<_>>(),
        [1, 2, 1]
    );
    assert_eq!(r, run(&l, &past));
}

#[test]
fn a_merged_voucher_line_speaks_only_for_the_account() {
    let past: Vec<_> = (1..=3)
        .map(|n| PastLine {
            merged: true,
            seller_name: "Vật tư vệ sinh".into(),
            portal: true,
            ..svc(n, "Mua đồ", "6427")
        })
        .collect();
    let r = run(&[new("", "Vật tư vệ sinh", "", 0.0, 0.0)], &past);
    assert!(f(&r, 0, "account").prefill);
    assert!(!has(&r, 0, "mode") && r.doc_type.is_none());
}

#[test]
fn the_configuration_is_checked_and_falls_back_to_the_default() {
    assert_eq!(SuggestConfig::read("{}"), SuggestConfig::default());
    assert_eq!(
        SuggestConfig::read(r#"{"mode":"x"}"#),
        SuggestConfig::default()
    );
    assert_eq!(
        SuggestConfig::read(r#"{"mode":"show","months":12}"#).months,
        12
    );
    for bad in [
        r#"{"mode":"auto"}"#,
        r#"{"months":0}"#,
        r#"{"asset_floor":-1}"#,
        r#"{"price_pct":0}"#,
        "[]",
    ] {
        assert!(SuggestConfig::check_json(bad).is_err(), "{bad}");
    }
}

#[test]
fn twenty_lines_against_two_thousand_old_ones_are_quick() {
    let past: Vec<_> = (0..2_200)
        .map(|n| {
            svc(
                n,
                &format!(
                    "Vật tư số hiệu {} loại {} tháng {}/2026",
                    n % 97,
                    n % 7,
                    n % 12 + 1
                ),
                "6427",
            )
        })
        .collect();
    let l: Vec<_> = (0..20)
        .map(|n| {
            new(
                "",
                &format!("Vật tư số hiệu {n} loại {} tháng 12/2026", n % 7),
                "cái",
                1.0,
                1000.0,
            )
        })
        .collect();
    let t = std::time::Instant::now();
    let r = run(&l, &past);
    let ms = t.elapsed().as_millis();
    assert_eq!(r.lines.len(), 20);
    assert!(ms < 3_000, "{ms} ms");
}
