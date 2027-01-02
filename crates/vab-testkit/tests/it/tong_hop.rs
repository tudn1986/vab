use time::Date;
use time::macros::date;
use vab_app::advance::*;
use vab_app::cost_alloc::*;
use vab_app::dimensions::NewDimensionInput;
use vab_app::input::VoucherLineInput;
use vab_app::recurring::*;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimId, DimKind, Dims, ObjectId, VoucherId};
use vab_testkit::*;

const M: i64 = 1_000_000;

async fn post(env: &TestEnv, ty: &str, d: Date, l: VoucherLineInput) -> VoucherId {
    env.db
        .save_and_post(&env.admin, &voucher(ty, d, vec![l]), None)
        .await
        .unwrap()
        .voucher
        .id
}

fn advance(nv: ObjectId, amount: i64) -> VoucherLineInput {
    VoucherLineInput {
        debit_object: Some(nv),
        ..line("141", "111", amount)
    }
}

fn invoice(number: &str, tax_code: &str) -> LineInvoice {
    LineInvoice {
        series: "C26TAA".into(),
        number: number.into(),
        date: "2026-03-15".into(),
        party_tax_code: tax_code.into(),
        party_name: format!("Người bán {tax_code}"),
        ..LineInvoice::default()
    }
}

fn spend(account: &str, amount: i64, vat: Option<(&str, &str)>) -> ExpenseLine {
    ExpenseLine {
        debit_account: account.into(),
        amount,
        memo: "Chi phí công tác".into(),
        vat_code: vat.map(|v| v.0.to_owned()),
        invoice: vat.map(|v| invoice(v.1, "0101234567")),
        ..ExpenseLine::default()
    }
}

fn settlement(nv: ObjectId, d: Date, lines: Vec<ExpenseLine>) -> AdvanceSettlementInput {
    AdvanceSettlementInput {
        voucher_no: None,
        date: d,
        memo: String::new(),
        employee: nv,
        advance_account: String::new(),
        items: vec![],
        applied: None,
        lines,
        difference: None,
        expected_version: None,
    }
}

fn net(n: &std::collections::HashMap<String, i64>, code: &str) -> i64 {
    n.get(code).copied().unwrap_or(0)
}

async fn count(env: &TestEnv, sql: &'static str) -> i64 {
    let mut c = env.db.write_conn().await.unwrap();
    sqlx::query_scalar(sql).fetch_one(&mut *c).await.unwrap()
}

#[tokio::test]
async fn an_employee_settles_two_advances_with_several_invoices_and_pays_the_rest_back() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv = env.object("NV01", "employee").await;
    let pc1 = post(&env, "PC", date!(2026 - 03 - 05), advance(nv, 10 * M)).await;
    let pc2 = post(&env, "PC", date!(2026 - 03 - 10), advance(nv, 5 * M)).await;
    let open = env
        .db
        .advance()
        .advance_open(a, date!(2026 - 03 - 20))
        .await
        .unwrap();
    assert_eq!(open.items.len(), 2);
    assert_eq!(
        (open.employees[0].balance, open.items[0].remaining),
        (15 * M, 10 * M)
    );

    let mut odd = spend("6428", 3 * M, Some(("8", "209")));
    odd.vat_amount = Some(240_001);
    let mut lost = spend("6428", M, Some(("10", "300")));
    lost.non_deductible = true;
    let mut input = settlement(
        nv,
        date!(2026 - 03 - 20),
        vec![
            spend("6427", 4 * M, Some(("10", "101"))),
            spend("6427", M, Some(("10", "101"))),
            odd,
            spend("6428", 500_000, None),
            lost,
        ],
    );
    let item = |v: VoucherId, amount| AdvanceItemInput {
        source_ref: v.to_string(),
        amount,
    };
    input.items = vec![item(pc1, 10 * M), item(pc2, 5 * M + 1)];
    let e = env
        .db
        .advance()
        .create_advance_settlement(a, &input)
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    input.items = vec![item(pc1, 10 * M), item(pc2, 2 * M)];
    let s = env
        .db
        .advance()
        .create_advance_settlement(a, &input)
        .await
        .unwrap();
    assert_eq!(
        (s.applied, s.spent, s.difference),
        (12 * M, 10_340_001, 1_659_999)
    );
    assert_eq!(s.difference_state, "pending");
    assert!(
        s.warnings
            .iter()
            .any(|w| w.contains("101") && w.contains("không dùng tiền mặt")),
        "hóa đơn 101 tổng 5.500.000, từ mức 5.000.000: {:?}",
        s.warnings
    );
    let n = env.nets().await;
    assert_eq!(net(&n, "141"), 15 * M - 10_340_001);
    assert_eq!(net(&n, "1331"), 740_001);
    assert_eq!((net(&n, "6427"), net(&n, "6428")), (5 * M, 4_600_000));
    assert_eq!(
        count(
            &env,
            "SELECT COUNT(*) FROM invoice_line WHERE role = 'goods'"
        )
        .await,
        3
    );
    assert_eq!(
        count(&env, "SELECT COUNT(*) FROM invoice_line WHERE role = 'vat'").await,
        2
    );

    let s = env
        .db
        .advance()
        .settle_advance_difference(
            a,
            s.id,
            &AdvanceDifferenceInput {
                method: "cash".into(),
                account: "111".into(),
                date: Some("2026-03-21".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(s.difference_state, "done");
    assert_eq!(s.difference_voucher_type.as_deref(), Some("PT"));
    assert_eq!(net(&env.nets().await, "141"), 3 * M);
    let open = env
        .db
        .advance()
        .advance_open(a, date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(open.items.len(), 1);
    assert_eq!(
        (open.items[0].settled, open.items[0].remaining),
        (2 * M, 3 * M)
    );
    let before = env
        .db
        .advance()
        .advance_open(a, date!(2026 - 03 - 15))
        .await
        .unwrap();
    assert_eq!(
        before.items.iter().map(|i| i.remaining).sum::<i64>(),
        15 * M
    );

    for action in [WorkflowAction::Unpost, WorkflowAction::Cancel] {
        let e = env
            .db
            .voucher_action(a, pc1, action, "thử", None)
            .await
            .unwrap_err();
        assert_eq!(e.code, "advance_settled");
    }
    let check = env.db.cancel_check(a, pc1).await.unwrap();
    assert_eq!(check.blocked.unwrap().code, "advance_settled");
    for v in [&s.voucher_id, s.difference_voucher_id.as_ref().unwrap()] {
        let id: VoucherId = v.parse().unwrap();
        let e = env
            .db
            .voucher_action(a, id, WorkflowAction::Unpost, "thử", None)
            .await
            .unwrap_err();
        assert_eq!(e.code, "owned_by_module");
    }

    env.db
        .advance()
        .cancel_advance_settlement(
            a,
            s.id,
            &ReasonInput {
                reason: "Nhập nhầm".into(),
            },
        )
        .await
        .unwrap();
    let n = env.nets().await;
    assert_eq!(
        (net(&n, "141"), net(&n, "1331"), net(&n, "6427")),
        (15 * M, 0, 0)
    );
    assert!(
        env.db
            .advance()
            .list_advance_settlements(a, None, None)
            .await
            .unwrap()
            .is_empty()
    );
    env.db
        .voucher_action(a, pc2, WorkflowAction::Unpost, "đã bỏ quyết toán", None)
        .await
        .unwrap();
    env.verify_clean().await;
}

#[tokio::test]
async fn a_shortage_is_paid_out_and_an_edit_keeps_the_voucher_number() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv = env.object("NV01", "employee").await;
    post(&env, "PC", date!(2026 - 03 - 05), advance(nv, 2 * M)).await;
    let input = settlement(
        nv,
        date!(2026 - 03 - 20),
        vec![spend("6427", 3 * M, Some(("10", "11")))],
    );
    let s = env
        .db
        .advance()
        .create_advance_settlement(a, &input)
        .await
        .unwrap();
    assert_eq!(
        (s.applied, s.spent, s.difference),
        (2 * M, 3_300_000, -1_300_000)
    );
    let pay = |method: &str, account: &str| AdvanceDifferenceInput {
        method: method.into(),
        account: account.into(),
        date: None,
    };
    let e = env
        .db
        .advance()
        .settle_advance_difference(a, s.id, &pay("bank", "111"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input", "TK 111 không phải tiền gửi");
    let s = env
        .db
        .advance()
        .settle_advance_difference(a, s.id, &pay("bank", "112"))
        .await
        .unwrap();
    assert_eq!(s.difference_voucher_type.as_deref(), Some("BN"));
    let n = env.nets().await;
    assert_eq!((net(&n, "141"), net(&n, "112")), (0, -1_300_000));

    let mut edit = input.clone();
    edit.lines = vec![spend("6427", 2 * M, Some(("10", "11")))];
    edit.difference = Some(pay("salary", "334"));
    let e = env
        .db
        .advance()
        .update_advance_settlement(a, s.id, &edit)
        .await
        .unwrap_err();
    assert_eq!(e.code, "advance_difference_done");
    env.db
        .advance()
        .cancel_advance_difference(
            a,
            s.id,
            &ReasonInput {
                reason: "Trả cùng lương".into(),
            },
        )
        .await
        .unwrap();
    let e = env
        .db
        .advance()
        .update_advance_settlement(a, s.id, &{
            let mut x = edit.clone();
            x.difference = Some(pay("salary", "3341x"));
            x
        })
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    let t = env
        .db
        .advance()
        .update_advance_settlement(a, s.id, &edit)
        .await
        .unwrap();
    assert_eq!(t.voucher_no, s.voucher_no);
    assert_eq!(
        (t.spent, t.difference, t.difference_state.as_str()),
        (2_200_000, -200_000, "done")
    );
    let n = env.nets().await;
    assert_eq!(
        (
            net(&n, "141"),
            net(&n, "334"),
            net(&n, "112"),
            net(&n, "6427")
        ),
        (0, -200_000, 0, 2 * M)
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn money_returned_without_a_settlement_reduces_the_oldest_advance_and_bad_lines_are_refused()
{
    let env = env_with(false).await;
    env.account_rules("block").await;
    let a = &env.admin;
    let nv = env.object("NV01", "employee").await;
    let other = env.object("NV02", "employee").await;
    let pc = post(&env, "PC", date!(2026 - 03 - 05), advance(nv, 5 * M)).await;
    post(&env, "PC", date!(2026 - 03 - 06), advance(nv, 4 * M)).await;
    let back = VoucherLineInput {
        credit_object: Some(nv),
        ..line("111", "141", 6 * M)
    };
    post(&env, "PT", date!(2026 - 03 - 08), back).await;
    let open = env
        .db
        .advance()
        .advance_open(a, date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(open.items.len(), 1);
    assert_eq!(
        (open.items[0].returned, open.items[0].remaining),
        (M, 3 * M)
    );

    let day = date!(2026 - 03 - 20);
    let refused = [
        settlement(nv, day, vec![]),
        settlement(nv, day, vec![spend("111", M, None)]),
        settlement(nv, day, vec![spend("1331", M, None)]),
        settlement(nv, day, vec![spend("6427", 0, None)]),
        settlement(
            nv,
            day,
            vec![ExpenseLine {
                vat_code: Some("10".into()),
                ..spend("6427", M, None)
            }],
        ),
        settlement(
            nv,
            day,
            vec![ExpenseLine {
                vat_amount: Some(200_000),
                ..spend("6427", M, Some(("10", "1")))
            }],
        ),
        AdvanceSettlementInput {
            items: vec![AdvanceItemInput {
                source_ref: pc.to_string(),
                amount: M,
            }],
            ..settlement(other, day, vec![spend("6427", M, None)])
        },
        AdvanceSettlementInput {
            applied: Some(3 * M + 1),
            ..settlement(nv, day, vec![spend("6427", M, None)])
        },
    ];
    for (i, x) in refused.iter().enumerate() {
        let e = env
            .db
            .advance()
            .create_advance_settlement(a, x)
            .await
            .unwrap_err();
        assert_eq!(e.code, "invalid_input", "ca {i}: {}", e.message_vi);
    }
    let s = env
        .db
        .advance()
        .create_advance_settlement(a, &settlement(other, day, vec![spend("6427", M, None)]))
        .await
        .unwrap();
    assert_eq!((s.applied, s.difference), (0, -M));
    let viewer = env.user("xem", &["XEM"], false).await;
    let e = env
        .db
        .advance()
        .create_advance_settlement(&viewer, &refused[0])
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
    env.verify_clean().await;
}

async fn department(env: &TestEnv, code: &str) -> DimId {
    env.db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind: DimKind::Department,
                code: code.into(),
                name: format!("Phòng {code}"),
                note: String::new(),
            },
        )
        .await
        .unwrap()
        .id
}

fn tagged(l: VoucherLineInput, d: DimId) -> VoucherLineInput {
    VoucherLineInput {
        dims: Dims {
            department: Some(d),
            ..Dims::default()
        },
        ..l
    }
}

#[tokio::test]
async fn shared_cost_is_split_by_ratio_for_reports_without_touching_the_books() {
    let env = env_with(false).await;
    let a = &env.admin;
    let (x, y) = (department(&env, "A").await, department(&env, "B").await);
    let day = date!(2026 - 03 - 10);
    post(&env, "PKT", day, line("6427", "112", 10_000_001)).await;
    post(&env, "PKT", day, tagged(line("6427", "112", 2 * M), x)).await;
    post(&env, "PKT", day, tagged(line("112", "511", 30 * M), x)).await;
    post(&env, "PKT", day, tagged(line("112", "511", 10 * M), y)).await;
    let before = env.nets().await;
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let api = env.db.cost_alloc();
    let src = api
        .cost_alloc_sources(a, DimKind::Department, from, to, None)
        .await
        .unwrap();
    assert_eq!(src.len(), 1);
    assert_eq!(
        (src[0].account.as_str(), src[0].amount),
        ("6427", 10_000_001)
    );
    let basis = api
        .cost_alloc_basis(a, DimKind::Department, from, to, "revenue")
        .await
        .unwrap();
    let ratios: Vec<i64> = basis.iter().map(|b| b.ratio).collect();
    assert_eq!(ratios, [7_500, 2_500]);
    let mut input = CostAllocInput {
        code: "PB03".into(),
        name: "Phân bổ chi phí quản lý tháng 3".into(),
        kind: DimKind::Department,
        from,
        to,
        basis: "revenue".into(),
        note: String::new(),
        ratios: vec![
            AllocRatio {
                dim: x,
                ratio: 7_500,
            },
            AllocRatio {
                dim: y,
                ratio: 2_400,
            },
        ],
        costs: vec![AllocCostInput {
            account: "6427".into(),
            percent: Some(5_000),
            ratios: vec![],
        }],
    };
    let e = api.create_cost_alloc(a, &input).await.unwrap_err();
    assert!(e.message_vi.contains("99,00"), "{}", e.message_vi);
    input.ratios[1].ratio = 2_500;
    let v = api.create_cost_alloc(a, &input).await.unwrap();
    assert_eq!((v.total, v.stale), (5_000_001, false));
    let parts: Vec<i64> = v.costs[0].lines.iter().map(|l| l.amount).collect();
    assert_eq!(parts, [3_750_001, 1_250_000]);
    assert_eq!(env.nets().await, before, "phân bổ quản trị không ghi sổ");

    let r = api
        .cost_alloc_report(a, DimKind::Department, from, to)
        .await
        .unwrap();
    let results: Vec<i64> = r.rows.iter().map(|x| x.result).collect();
    assert_eq!(results, [24_249_999, 8_750_000, -5_000_000]);
    assert_eq!((r.total.result, r.total.allocated), (27_999_999, 0));
    assert_eq!(r.sheets, ["PB03"]);
    let part = api
        .cost_alloc_report(a, DimKind::Department, from, day)
        .await
        .unwrap();
    assert!(part.sheets.is_empty() && part.warnings.len() == 1);

    let mut twice = input.clone();
    twice.code = "PB03B".into();
    twice.to = date!(2026 - 06 - 30);
    assert_eq!(
        api.create_cost_alloc(a, &twice).await.unwrap_err().code,
        "cost_alloc_overlap"
    );
    let used = api
        .cost_alloc_sources(a, DimKind::Department, from, to, None)
        .await
        .unwrap();
    assert_eq!(used[0].used_in.as_deref(), Some("PB03"));
    let project = api
        .cost_alloc_sources(a, DimKind::Project, from, to, None)
        .await
        .unwrap();
    assert_eq!(
        (project[0].amount, project[0].used_in.clone()),
        (12_000_001, None)
    );

    post(&env, "PKT", day, line("6427", "112", M)).await;
    assert!(api.list_cost_allocs(a).await.unwrap()[0].stale);
    let v = api.update_cost_alloc(a, v.id, &input).await.unwrap();
    assert_eq!((v.total, v.stale), (5_500_001, false));
    api.delete_cost_alloc(a, v.id).await.unwrap();
    assert!(api.list_cost_allocs(a).await.unwrap().is_empty());
    assert!(
        api.create_cost_alloc(
            a,
            &CostAllocInput {
                costs: vec![AllocCostInput {
                    account: "511".into(),
                    percent: None,
                    ratios: vec![]
                }],
                ..input
            }
        )
        .await
        .is_err()
    );
    env.verify_clean().await;
}

fn rent(ncc: ObjectId) -> RecurringInput {
    RecurringInput {
        code: "THUE".into(),
        name: "Thuê văn phòng".into(),
        voucher_type: "PKT".into(),
        day_of_month: 5,
        start_month: "2026-02".into(),
        end_month: None,
        active: true,
        memo: "Thuê văn phòng tháng {MM}/{YYYY}".into(),
        object_id: Some(ncc),
        currency: None,
        lines: vec![VoucherLineInput {
            credit_object: Some(ncc),
            ..line("6427", "331", 10 * M)
        }],
        invoice: Some(RecurringInvoiceTemplate {
            vat_code: "8".into(),
            series: "C26TVP".into(),
            party_name: "Công ty Cho Thuê".into(),
            party_tax_code: "0309876543".into(),
            ..RecurringInvoiceTemplate::default()
        }),
    }
}

fn run(month: &str, invoices: Vec<RecurringRunInvoice>, without: bool) -> RecurringRunInput {
    RecurringRunInput {
        month: month.into(),
        ids: vec![],
        post: true,
        invoices,
        without_invoice: without,
    }
}

fn bill(number: &str, day: &str) -> RecurringInvoiceData {
    RecurringInvoiceData {
        number: number.into(),
        date: day.into(),
        ..RecurringInvoiceData::default()
    }
}

#[tokio::test]
async fn the_monthly_rent_carries_its_invoice_and_input_vat() {
    let env = env_with(false).await;
    let a = &env.admin;
    let ncc = env.object("NCC01", "supplier").await;
    let api = env.db.recurring();
    let mut bad = rent(ncc);
    bad.invoice.as_mut().unwrap().party_tax_code.clear();
    assert!(
        api.create_recurring(a, &bad).await.is_err(),
        "hóa đơn mua vào thiếu mã số thuế"
    );
    let t = api.create_recurring(a, &rent(ncc)).await.unwrap();
    let db = &env.db;
    let due = |m: &'static str| async move {
        db.recurring().recurring_due(a, m).await.unwrap().remove(0)
    };
    let d = due("2026-02").await;
    assert_eq!(
        (d.invoice_state.as_str(), d.total, d.vat),
        ("needed", 10 * M, 800_000)
    );

    let r = api
        .recurring_run(a, &run("2026-02", vec![], false))
        .await
        .unwrap();
    assert_eq!((r.created, r.failed), (0, 1));
    assert!(r.items[0].message.contains("số và ngày hóa đơn"));
    let feb = vec![RecurringRunInvoice {
        id: t.id,
        invoice: bill("101", "2026-02-04"),
    }];
    let r = api
        .recurring_run(a, &run("2026-02", feb, false))
        .await
        .unwrap();
    assert_eq!((r.created, r.failed), (1, 0), "{:?}", r.items);
    let n = env.nets().await;
    assert_eq!(
        (net(&n, "6427"), net(&n, "1331"), net(&n, "331")),
        (10 * M, 800_000, -10_800_000)
    );
    assert_eq!(due("2026-02").await.invoice_state, "done");
    assert_eq!(
        count(&env, "SELECT COUNT(*) FROM invoice_line WHERE role = 'goods' AND series = 'C26TVP' AND number = '101'").await,
        1
    );

    let r = api
        .recurring_run(a, &run("2026-03", vec![], true))
        .await
        .unwrap();
    assert_eq!(r.created, 1);
    let mar = due("2026-03").await;
    assert_eq!(mar.invoice_state, "missing");
    assert_eq!(net(&env.nets().await, "1331"), 800_000);
    let add = |number: &str| RecurringInvoiceInput {
        month: "2026-03".into(),
        invoice: RecurringInvoiceData {
            amount: Some(10_006_250),
            vat_amount: Some(800_501),
            ..bill(number, "2026-03-20")
        },
    };
    let done = api
        .recurring_add_invoice(a, t.id, &add("118"))
        .await
        .unwrap();
    assert_eq!(done.voucher_no, mar.voucher_no);
    let n = env.nets().await;
    assert_eq!((net(&n, "6427"), net(&n, "1331")), (20_006_250, 1_600_501));
    assert_eq!(net(&n, "331"), -21_606_751);
    assert_eq!(due("2026-03").await.invoice_state, "done");
    assert_eq!(
        api.recurring_add_invoice(a, t.id, &add("119"))
            .await
            .unwrap_err()
            .code,
        "recurring_invoice_done"
    );

    let late = |code: Option<&str>| {
        vec![RecurringRunInvoice {
            id: t.id,
            invoice: RecurringInvoiceData {
                vat_code: code.map(str::to_owned),
                ..bill("7", "2027-01-04")
            },
        }]
    };
    let r = api
        .recurring_run(a, &run("2027-01", late(None), false))
        .await
        .unwrap();
    assert!(
        r.items[0].message.contains("không có hiệu lực"),
        "{}",
        r.items[0].message
    );
    let r = api
        .recurring_run(a, &run("2027-01", late(Some("10")), false))
        .await
        .unwrap();
    assert_eq!(r.created, 1, "{:?}", r.items);
    assert_eq!(net(&env.nets().await, "1331"), 2_600_501);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_template_made_from_an_invoiced_voucher_keeps_the_seller_the_rate_and_the_dimensions() {
    let env = env_with(false).await;
    let a = &env.admin;
    let ncc = env.object("NCC01", "supplier").await;
    let dep = department(&env, "KD").await;
    let mut first = rent(ncc);
    first.lines[0] = tagged(first.lines[0].clone(), dep);
    let api = env.db.recurring();
    let t = api.create_recurring(a, &first).await.unwrap();
    let feb = vec![RecurringRunInvoice {
        id: t.id,
        invoice: bill("101", "2026-02-04"),
    }];
    api.recurring_run(a, &run("2026-02", feb, false))
        .await
        .unwrap();
    let vid = api.recurring_due(a, "2026-02").await.unwrap()[0]
        .voucher_id
        .clone()
        .unwrap();
    let made = api
        .create_recurring_from_voucher(
            a,
            &RecurringFromVoucher {
                voucher_id: vid.parse().unwrap(),
                code: "THUE2".into(),
                name: "Theo chứng từ".into(),
                day_of_month: 5,
                start_month: "2026-04".into(),
                end_month: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (made.lines.len(), made.total),
        (1, 10 * M),
        "dòng thuế không thành dòng của mẫu"
    );
    assert_eq!(made.lines[0].dims.department, Some(dep));
    let i = made.invoice.unwrap();
    assert_eq!(
        (
            i.vat_code.as_str(),
            i.vat_account.as_str(),
            i.series.as_str()
        ),
        ("8", "1331", "C26TVP")
    );
    assert_eq!(i.party_tax_code, "0309876543");
}
