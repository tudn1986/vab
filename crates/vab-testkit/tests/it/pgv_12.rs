use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::Date;
use time::macros::date;
use vab_app::advance::*;
use vab_app::input::{NewAccountInput, OpeningLineInput, VoucherLineInput};
use vab_app::loans::*;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId};
use vab_testkit::*;

const M: i64 = 1_000_000;

fn contract(amount: i64) -> LoanInput {
    LoanInput {
        code: "KU1".into(),
        name: "Vay".into(),
        lender_code: "NH1".into(),
        amount,
        rate: "8".into(),
        start_date: "2026-01-01".into(),
        maturity_date: "2026-12-31".into(),
        ..LoanInput::default()
    }
}

async fn loan(env: &TestEnv, amount: i64) -> i64 {
    env.object("NH1", "supplier").await;
    env.object("NH2", "supplier").await;
    env.db
        .loans()
        .create_loan(&env.admin, &contract(amount))
        .await
        .expect("khế ước")
        .id
}

async fn cash(
    env: &TestEnv,
    id: i64,
    kind: &str,
    d: &str,
    principal: i64,
    interest: i64,
) -> Result<LoanVoucherView, vab_app::AppError> {
    let input = LoanVoucherInput {
        kind: kind.into(),
        date: d.into(),
        cash_account: "112".into(),
        principal,
        interest,
        ..LoanVoucherInput::default()
    };
    env.db
        .loans()
        .create_loan_voucher(&env.admin, id, &input)
        .await
}

fn why() -> LoanCancelInput {
    LoanCancelInput {
        reason: "nhập nhầm".into(),
    }
}

async fn accrue(
    env: &TestEnv,
    id: i64,
    from: Date,
    to: Date,
    note: &str,
) -> Result<Vec<LoanInterestView>, vab_app::AppError> {
    let input = LoanInterestInput {
        from,
        to,
        contracts: vec![LoanInterestPick {
            amount_fc: None,
            rate: String::new(),
            contract_id: id,
            amount: None,
            note: note.into(),
            dims: Default::default(),
        }],
    };
    env.db.loans().post_loan_interest(&env.admin, &input).await
}

#[tokio::test]
async fn gl_008_tra_no_lui_ngay_khong_lam_du_no_am_o_ngay_sau() {
    let env = env().await;
    let id = loan(&env, 100 * M).await;
    cash(&env, id, "draw", "2026-01-01", 100 * M, 0)
        .await
        .unwrap();
    cash(&env, id, "settle", "2026-03-01", 70 * M, 0)
        .await
        .unwrap();
    let e = cash(&env, id, "settle", "2026-02-01", 30 * M + 1, 0)
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_over_paid");
    assert!(
        e.message_vi.contains("01/03/2026"),
        "câu báo nêu ngày bị âm: {}",
        e.message_vi
    );
    cash(&env, id, "settle", "2026-02-01", 30 * M, 0)
        .await
        .unwrap();
    assert_eq!(env.nets().await["3411"], 0);
    cash(&env, id, "settle", "2026-03-05", 0, 500_000)
        .await
        .unwrap();
    env.verify_clean().await;
}

#[tokio::test]
async fn gl_008_nhan_no_lui_ngay_khong_vuot_han_muc_o_ngay_sau() {
    let env = env().await;
    let id = loan(&env, 100 * M).await;
    cash(&env, id, "draw", "2026-01-01", 40 * M, 0)
        .await
        .unwrap();
    cash(&env, id, "draw", "2026-03-01", 50 * M, 0)
        .await
        .unwrap();
    let e = cash(&env, id, "draw", "2026-02-01", 10 * M + 1, 0)
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_over_limit");
    cash(&env, id, "draw", "2026-02-01", 10 * M, 0)
        .await
        .unwrap();
    cash(&env, id, "settle", "2026-04-01", 100 * M, 0)
        .await
        .unwrap();
    cash(&env, id, "draw", "2026-05-01", 100 * M, 0)
        .await
        .unwrap();
    assert_eq!(env.nets().await["3411"], -100 * M);
    env.verify_clean().await;
}

#[tokio::test]
async fn gl_008_huy_nhan_no_bi_chan_khi_da_co_tra_no_dua_vao_no() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    let id = loan(&env, 100 * M).await;
    let first = cash(&env, id, "draw", "2026-01-01", 60 * M, 0)
        .await
        .unwrap();
    let second = cash(&env, id, "draw", "2026-01-10", 40 * M, 0)
        .await
        .unwrap();
    let paid = cash(&env, id, "settle", "2026-03-01", 50 * M, 0)
        .await
        .unwrap();
    let e = l
        .cancel_loan_voucher(a, first.id, &why())
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_over_paid");
    assert!(
        e.message_vi.contains(&paid.voucher_no),
        "câu báo nêu chứng từ trả nợ: {}",
        e.message_vi
    );
    assert_eq!(l.loan_history(a, id).await.unwrap().vouchers.len(), 3);
    assert_eq!(env.nets().await["3411"], -50 * M);
    l.cancel_loan_voucher(a, second.id, &why()).await.unwrap();
    l.cancel_loan_voucher(a, paid.id, &why()).await.unwrap();
    l.cancel_loan_voucher(a, first.id, &why()).await.unwrap();
    assert_eq!(env.nets().await["3411"], 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn gl_008_cho_vay_cung_quy_tac() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    env.object("DT1", "other").await;
    let id = l
        .create_loan(
            a,
            &LoanInput {
                side: "lend".into(),
                lender_code: "DT1".into(),
                ..contract(50 * M)
            },
        )
        .await
        .unwrap()
        .id;
    let out = cash(&env, id, "draw", "2026-01-01", 50 * M, 0)
        .await
        .unwrap();
    cash(&env, id, "settle", "2026-03-01", 50 * M, 0)
        .await
        .unwrap();
    let e = cash(&env, id, "settle", "2026-02-01", 50 * M, 0)
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_over_paid");
    let e = l.cancel_loan_voucher(a, out.id, &why()).await.unwrap_err();
    assert_eq!(e.code, "loan_over_paid");
    assert_eq!(env.nets().await["1283"], 0);
}

#[tokio::test]
async fn gl_009_ky_tinh_lai_khong_duoc_bo_sot_ngay() {
    let env = env().await;
    let a = &env.admin;
    let id = loan(&env, 365 * M).await;
    cash(&env, id, "draw", "2026-01-01", 365 * M, 0)
        .await
        .unwrap();
    let (jan, feb, mar) = (
        (date!(2026 - 01 - 01), date!(2026 - 01 - 31)),
        (date!(2026 - 02 - 01), date!(2026 - 02 - 28)),
        (date!(2026 - 03 - 01), date!(2026 - 03 - 31)),
    );
    let r = accrue(&env, id, jan.0, jan.1, "").await.unwrap();
    assert_eq!(r[0].amount, 31 * 80_000);
    let p = env
        .db
        .loans()
        .loan_interest_preview(a, mar.0, mar.1)
        .await
        .unwrap();
    assert_eq!(p[0].computed, 31 * 80_000);
    assert!(
        p[0].note.contains("01/02/2026") && p[0].note.contains("28/02/2026"),
        "xem trước nhắc khoảng bỏ sót: {}",
        p[0].note
    );
    let e = accrue(&env, id, mar.0, mar.1, "").await.unwrap_err();
    assert_eq!((e.code, e.http_status()), ("run_gap", 409));
    assert!(e.message_vi.contains("01/02/2026"), "{}", e.message_vi);
    let r = accrue(&env, id, feb.0, feb.1, "").await.unwrap();
    assert_eq!(r[0].amount, 28 * 80_000);
    accrue(&env, id, mar.0, mar.1, "").await.unwrap();
    let r = accrue(&env, id, date!(2026 - 03 - 15), date!(2026 - 04 - 10), "")
        .await
        .unwrap();
    assert_eq!(
        (r[0].from.as_str(), r[0].amount),
        ("2026-04-01", 10 * 80_000)
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn gl_009_lan_tinh_dau_xet_tu_ngay_vay_va_ghi_ly_do_thi_bo_qua_duoc() {
    let env = env().await;
    let id = loan(&env, 365 * M).await;
    cash(&env, id, "draw", "2026-01-11", 365 * M, 0)
        .await
        .unwrap();
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let e = accrue(&env, id, from, to, "").await.unwrap_err();
    assert_eq!(e.code, "run_gap");
    assert!(e.message_vi.contains("11/01/2026"), "{}", e.message_vi);
    let r = accrue(&env, id, from, to, "Lãi đến 28/02 đã ghi thẳng khi trả")
        .await
        .unwrap();
    assert_eq!(r[0].amount, 31 * 80_000);
    assert_eq!(r[0].note, "Lãi đến 28/02 đã ghi thẳng khi trả");
}

#[tokio::test]
async fn gl_009_ngay_khong_co_du_no_khong_phai_khoang_bo_sot() {
    let env = env().await;
    let id = loan(&env, 365 * M).await;
    cash(&env, id, "draw", "2026-01-01", 365 * M, 0)
        .await
        .unwrap();
    accrue(&env, id, date!(2026 - 01 - 01), date!(2026 - 01 - 31), "")
        .await
        .unwrap();
    cash(&env, id, "settle", "2026-02-01", 365 * M, 0)
        .await
        .unwrap();
    cash(&env, id, "draw", "2026-03-01", 365 * M, 0)
        .await
        .unwrap();
    let r = accrue(&env, id, date!(2026 - 03 - 01), date!(2026 - 03 - 31), "")
        .await
        .unwrap();
    assert_eq!(r[0].amount, 31 * 80_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn gl_009_so_mo_giua_chung_khong_bat_tinh_lai_cua_cac_nam_truoc() {
    let env = env().await;
    let a = &env.admin;
    let nh = env.object("NH1", "supplier").await;
    let id = env
        .db
        .loans()
        .create_loan(
            a,
            &LoanInput {
                start_date: "2024-06-01".into(),
                ..contract(365 * M)
            },
        )
        .await
        .unwrap()
        .id;
    let op = |account, side: &str, object_id| OpeningLineInput {
        account,
        side: side.into(),
        amount: 365 * M,
        object_id,
        currency: None,
        original: None,
        rate: None,
    };
    let (bank, debt) = (env.account("112").await, env.account("3411").await);
    env.db
        .closing_ops()
        .set_opening(a, &[op(bank, "debit", None), op(debt, "credit", Some(nh))])
        .await
        .unwrap();
    let r = accrue(&env, id, date!(2026 - 01 - 01), date!(2026 - 01 - 31), "")
        .await
        .unwrap();
    assert_eq!(
        (r[0].from.as_str(), r[0].amount),
        ("2026-01-01", 31 * 80_000)
    );
}

async fn used_loan(env: &TestEnv) -> (i64, LoanInput) {
    let id = loan(env, 100 * M).await;
    cash(env, id, "draw", "2026-01-01", 60 * M, 0)
        .await
        .unwrap();
    accrue(env, id, date!(2026 - 01 - 01), date!(2026 - 01 - 31), "")
        .await
        .unwrap();
    let k = env
        .db
        .loans()
        .loan(&env.admin, id, date!(2026 - 01 - 31))
        .await
        .unwrap();
    let sent = LoanInput {
        code: String::new(),
        account: k.account,
        interest_account: k.interest_account,
        accrual_account: k.accrual_account,
        side: k.side,
        day_basis: k.day_basis,
        day_rule: k.day_rule,
        ..contract(100 * M)
    };
    (id, sent)
}

#[tokio::test]
async fn gl_010_khe_uoc_da_co_lai_trich_thi_khoa_tai_khoan_ben_cho_vay_ngay_vay() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    let (id, sent) = used_loan(&env).await;
    let bads = [
        LoanInput {
            lender_code: "NH2".into(),
            ..sent.clone()
        },
        LoanInput {
            account: "3412".into(),
            ..sent.clone()
        },
        LoanInput {
            accrual_account: "3388".into(),
            ..sent.clone()
        },
        LoanInput {
            interest_account: "6278".into(),
            ..sent.clone()
        },
        LoanInput {
            start_date: "2025-12-01".into(),
            ..sent.clone()
        },
        LoanInput {
            day_rule: "last".into(),
            ..sent.clone()
        },
        LoanInput {
            rate: "9".into(),
            ..sent.clone()
        },
        LoanInput {
            rates: vec![LoanRate {
                from_date: "2026-01-31".into(),
                rate: "9".into(),
            }],
            ..sent.clone()
        },
    ];
    for (i, b) in bads.iter().enumerate() {
        let e = l.update_loan(a, id, b).await.unwrap_err();
        assert_eq!(e.code, "loan_in_use", "ca {i}: {}", e.message_vi);
    }
    let k = l.loan(a, id, date!(2026 - 01 - 31)).await.unwrap();
    assert_eq!(
        (
            k.lender_code.as_str(),
            k.account.as_str(),
            k.accrual_account.as_str(),
            k.rate.as_str()
        ),
        ("NH1", "3411", "335", "8")
    );
}

#[tokio::test]
async fn gl_010_van_sua_duoc_ten_ghi_chu_lich_va_lai_suat_tu_sau_ngay_da_tinh() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    let (id, sent) = used_loan(&env).await;
    let k = l
        .update_loan(
            a,
            id,
            &LoanInput {
                name: "Vay bổ sung vốn".into(),
                purpose: "Mua hàng".into(),
                note: "Phụ lục 01".into(),
                rate: "8.0".into(),
                account: String::new(),
                interest_account: String::new(),
                accrual_account: String::new(),
                amount: 120 * M,
                maturity_date: "2027-06-30".into(),
                installments: vec![
                    LoanInstallment {
                        principal_fc: None,
                        due_date: "2026-12-31".into(),
                        principal: 50 * M,
                    },
                    LoanInstallment {
                        principal_fc: None,
                        due_date: "2027-06-30".into(),
                        principal: 70 * M,
                    },
                ],
                rates: vec![LoanRate {
                    from_date: "2026-02-01".into(),
                    rate: "9".into(),
                }],
                ..sent.clone()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            k.name.as_str(),
            k.amount,
            k.rates.len(),
            k.installments.len()
        ),
        ("Vay bổ sung vốn", 120 * M, 1, 2)
    );
    assert_eq!(
        (k.account.as_str(), k.accrual_account.as_str()),
        ("3411", "335")
    );
    let r = accrue(&env, id, date!(2026 - 02 - 01), date!(2026 - 02 - 28), "")
        .await
        .unwrap();
    assert_eq!(r[0].amount, 414_247);
}

#[tokio::test]
async fn gl_010_khe_uoc_chua_dung_va_tai_khoan_da_mo_chi_tiet_van_doi_duoc() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    let id = loan(&env, 100 * M).await;
    let free = LoanInput {
        lender_code: "NH2".into(),
        rate: "9".into(),
        start_date: "2026-01-05".into(),
        ..contract(100 * M)
    };
    let k = l.update_loan(a, id, &free).await.unwrap();
    assert_eq!((k.lender_code.as_str(), k.rate.as_str()), ("NH2", "9"));
    cash(&env, id, "draw", "2026-01-05", 60 * M, 0)
        .await
        .unwrap();
    env.db
        .catalog_ops()
        .add_account(
            a,
            &NewAccountInput {
                code: "3351".into(),
                name: "Lãi vay phải trả".into(),
                parent: env.account("335").await,
                policy_note: String::new(),
                move_balance: None,
            },
        )
        .await
        .unwrap();
    let k = l
        .update_loan(
            a,
            id,
            &LoanInput {
                accrual_account: "3351".into(),
                ..free.clone()
            },
        )
        .await
        .unwrap();
    assert_eq!(k.accrual_account, "3351");
    l.update_loan(
        a,
        id,
        &LoanInput {
            accrual_account: "3351".into(),
            rate: "10".into(),
            ..free.clone()
        },
    )
    .await
    .unwrap();
    let e = l
        .update_loan(
            a,
            id,
            &LoanInput {
                accrual_account: "3351".into(),
                lender_code: "NH1".into(),
                ..free
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_in_use");
}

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

fn by_balance(
    nv: ObjectId,
    d: Date,
    applied: Option<i64>,
    spent: i64,
    cash: bool,
) -> AdvanceSettlementInput {
    AdvanceSettlementInput {
        voucher_no: None,
        date: d,
        memo: String::new(),
        employee: nv,
        advance_account: String::new(),
        items: vec![],
        applied,
        lines: vec![ExpenseLine {
            debit_account: "6427".into(),
            amount: spent,
            ..ExpenseLine::default()
        }],
        difference: cash.then(|| AdvanceDifferenceInput {
            method: "cash".into(),
            account: "111".into(),
            date: None,
        }),
        expected_version: None,
    }
}

#[tokio::test]
async fn gl_014_quyet_toan_theo_so_du_giu_phieu_tam_ung_goc() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv = env.object("NV01", "employee").await;
    let pc = post(&env, "PC", date!(2026 - 03 - 01), advance(nv, 10 * M)).await;
    let s = env
        .db
        .advance()
        .create_advance_settlement(a, &by_balance(nv, date!(2026 - 03 - 10), None, 8 * M, true))
        .await
        .unwrap();
    for action in [WorkflowAction::Unpost, WorkflowAction::Cancel] {
        let e = env
            .db
            .voucher_action(a, pc, action, "thử", None)
            .await
            .unwrap_err();
        assert_eq!((e.code, e.http_status()), ("advance_settled", 409));
        assert!(
            e.message_vi.contains(&s.voucher_no),
            "câu báo nêu chứng từ quyết toán: {}",
            e.message_vi
        );
    }
    let check = env.db.cancel_check(a, pc).await.unwrap();
    assert_eq!(check.blocked.unwrap().code, "advance_settled");
    assert_eq!(env.nets().await["141"], 0);
    env.db
        .advance()
        .cancel_advance_settlement(
            a,
            s.id,
            &ReasonInput {
                reason: "nhập nhầm".into(),
            },
        )
        .await
        .unwrap();
    env.db
        .voucher_action(a, pc, WorkflowAction::Cancel, "nhập nhầm", None)
        .await
        .unwrap();
    env.verify_clean().await;
}

#[tokio::test]
async fn gl_014_khong_chan_nham_phieu_con_du_so_du_hoac_khong_lien_quan() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv = env.object("NV01", "employee").await;
    let nv2 = env.object("NV02", "employee").await;
    let first = post(&env, "PC", date!(2026 - 03 - 01), advance(nv, 10 * M)).await;
    let second = post(&env, "PC", date!(2026 - 03 - 05), advance(nv, 10 * M)).await;
    env.db
        .advance()
        .create_advance_settlement(
            a,
            &by_balance(nv, date!(2026 - 03 - 10), Some(8 * M), 8 * M, false),
        )
        .await
        .unwrap();
    let later = post(&env, "PC", date!(2026 - 04 - 01), advance(nv, 3 * M)).await;
    env.db
        .voucher_action(a, later, WorkflowAction::Cancel, "nhập nhầm", None)
        .await
        .unwrap();
    env.db
        .voucher_action(a, second, WorkflowAction::Unpost, "sửa", None)
        .await
        .unwrap();
    let e = env
        .db
        .voucher_action(a, first, WorkflowAction::Cancel, "thử", None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "advance_settled");
    let other = post(&env, "PC", date!(2026 - 03 - 01), advance(nv2, 5 * M)).await;
    post(
        &env,
        "PT",
        date!(2026 - 03 - 08),
        VoucherLineInput {
            credit_object: Some(nv2),
            ..line("111", "141", 5 * M)
        },
    )
    .await;
    env.db
        .voucher_action(a, other, WorkflowAction::Cancel, "nhập nhầm", None)
        .await
        .unwrap();
}

#[tokio::test]
async fn gl_014_chung_tu_chi_them_van_bo_va_sua_quyet_toan_duoc() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv = env.object("NV01", "employee").await;
    post(&env, "PC", date!(2026 - 03 - 01), advance(nv, 10 * M)).await;
    let s = env
        .db
        .advance()
        .create_advance_settlement(
            a,
            &by_balance(nv, date!(2026 - 03 - 10), None, 12 * M, true),
        )
        .await
        .unwrap();
    assert_eq!((s.applied, s.difference), (10 * M, -2 * M));
    env.db
        .advance()
        .cancel_advance_difference(
            a,
            s.id,
            &ReasonInput {
                reason: "trả cùng lương".into(),
            },
        )
        .await
        .unwrap();
    let t = env
        .db
        .advance()
        .update_advance_settlement(
            a,
            s.id,
            &by_balance(nv, date!(2026 - 03 - 10), None, 10 * M, false),
        )
        .await
        .unwrap();
    assert_eq!((t.applied, t.spent), (10 * M, 10 * M));
    assert_eq!(env.nets().await["141"], 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn web_010_khe_uoc_cat_sau_khong_de_len_ban_moi() {
    let api = Api::setup("web010-ku").await;
    api.ok("POST", "/api/v1/objects", Some(json!({ "code": "NH1", "name": "Ngân hàng A", "kind": "supplier", "tax_code": "0101234567" })))
        .await;
    let body = |name: &str| {
        json!({ "code": "KU1", "name": name, "lender_code": "NH1", "amount": 100 * M, "rate": "8",
                "start_date": "2026-01-01", "maturity_date": "2026-12-31" })
    };
    let made = api
        .ok("POST", "/api/v1/loan-contracts", Some(body("Vay")))
        .await;
    let path = format!("/api/v1/loan-contracts/{}", made["id"]);
    let v = made["version"].as_i64().expect("khế ước trả version");
    let with = |name: &str, v: i64| {
        let mut b = body(name);
        b["expected_version"] = json!(v);
        Some(b)
    };
    let first = api.ok("PUT", &path, with("Người một sửa", v)).await;
    assert_eq!(first["version"], v + 1);
    let (s, e) = api.call("PUT", &path, with("Người hai sửa", v)).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e["code"], "version_conflict");
    let msg = e["message_vi"].as_str().unwrap();
    assert!(msg.contains("admin") && msg.contains("KU1"), "{msg}");
    let now = api.ok("GET", &path, None).await;
    assert_eq!(
        (&now["name"], &now["version"]),
        (&json!("Người một sửa"), &json!(v + 1))
    );
    let closed = api
        .ok(
            "PUT",
            &format!("{path}/status"),
            Some(json!({ "status": "closed" })),
        )
        .await;
    assert_eq!(closed["version"], v + 2);
    api.ok("PUT", &path, with("Người hai sửa", v + 2)).await;
    api.ok("PUT", &path, Some(body("Không gửi phiên bản")))
        .await;
}

#[tokio::test]
async fn web_010_quyet_toan_cat_sau_khong_de_len_ban_moi() {
    let api = Api::setup("web010-qt").await;
    let nv = api
        .ok(
            "POST",
            "/api/v1/objects",
            Some(json!({ "code": "NV1", "name": "Nhân viên", "kind": "employee" })),
        )
        .await["id"]
        .clone();
    api.ok(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(json!({ "voucher_type": "PC", "voucher_date": "2026-03-01", "posting_date": "2026-03-01", "memo": "Tạm ứng",
                     "lines": [{ "debit_code": "141", "credit_code": "111", "amount": 5 * M, "debit_object": nv }] })),
    )
    .await;
    let body = |amount: i64, v: Option<i64>| {
        Some(
            json!({ "date": "2026-03-10", "employee": nv, "applied": 5 * M, "expected_version": v,
                     "lines": [{ "debit_account": "6427", "amount": amount, "memo": "Công tác" }] }),
        )
    };
    let made = api
        .ok("POST", "/api/v1/advances/settlements", body(4 * M, None))
        .await;
    let v = made["version"].as_i64().expect("quyết toán trả version");
    let path = format!("/api/v1/advances/settlements/{}", made["id"]);
    let first = api.ok("PUT", &path, body(3 * M, Some(v))).await;
    assert_eq!(
        (&first["spent"], &first["version"]),
        (&json!(3 * M), &json!(v + 1))
    );
    let (s, e) = api.call("PUT", &path, body(2 * M, Some(v))).await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::CONFLICT, &json!("version_conflict")),
        "{e}"
    );
    assert!(e["message_vi"].as_str().unwrap().contains("admin"), "{e}");
    let list = api.ok("GET", "/api/v1/advances/settlements", None).await;
    assert_eq!(
        (&list[0]["spent"], &list[0]["version"]),
        (&json!(3 * M), &json!(v + 1))
    );
    let done = api
        .ok(
            "POST",
            &format!("{path}/difference"),
            Some(json!({ "method": "cash", "account": "111", "date": null })),
        )
        .await;
    assert_eq!(done["version"], v + 2);
}
