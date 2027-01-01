use time::macros::date;
use vab_app::contracts::*;
use vab_app::dimensions::NewDimensionInput;
use vab_domain::{DimId, DimKind, Dims};
use vab_testkit::*;

const M: i64 = 1_000_000;

fn stage(d: &str, a: i64) -> ContractStage {
    ContractStage {
        due_date: d.into(),
        amount: a,
        note: String::new(),
    }
}

fn sale_input() -> ContractInput {
    ContractInput {
        side: "sale".into(),
        code: "hd01".into(),
        name: "Cung cấp thiết bị nhà máy A".into(),
        partner_code: "kh01".into(),
        signed_date: "2026-03-01".into(),
        end_date: "2026-12-31".into(),
        value: 1_100 * M,
        note: String::new(),
        stages: vec![
            stage("2026-06-30", 440 * M),
            stage("2026-04-30", 330 * M),
            stage("2026-09-30", 330 * M),
        ],
    }
}

#[tokio::test]
async fn sale_and_purchase_contracts_track_invoicing_and_payment_stages() {
    let env = env().await;
    let a = &env.admin;
    let k = env.db.contracts();
    let (kh, ncc) = (
        env.object("KH01", "customer").await,
        env.object("NCC01", "supplier").await,
    );
    let pre = env
        .db
        .dimensions()
        .add_dimension(
            a,
            &NewDimensionInput {
                kind: DimKind::Contract,
                code: "HD01".into(),
                name: "Tên cũ".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap();

    let base = sale_input();
    let bads = [
        ContractInput {
            side: "x".into(),
            ..base.clone()
        },
        ContractInput {
            value: 0,
            ..base.clone()
        },
        ContractInput {
            partner_code: "KHONGCO".into(),
            ..base.clone()
        },
        ContractInput {
            name: " ".into(),
            ..base.clone()
        },
        ContractInput {
            code: "HD 01".into(),
            ..base.clone()
        },
        ContractInput {
            end_date: "2026-02-01".into(),
            ..base.clone()
        },
        ContractInput {
            stages: vec![stage("2026-04-30", 100 * M)],
            ..base.clone()
        },
        ContractInput {
            stages: vec![stage("2026-04-30", 550 * M), stage("2026-04-30", 550 * M)],
            ..base.clone()
        },
        ContractInput {
            stages: vec![stage("2026-04-31", 1_100 * M)],
            ..base.clone()
        },
    ];
    for b in &bads {
        assert!(k.create_sale_contract(a, b).await.is_err(), "{:?}", b.side);
    }
    let hd = k.create_sale_contract(a, &base).await.expect("HD01");
    assert_eq!(hd.id, pre.id);
    assert_eq!(
        (hd.code.as_str(), hd.partner_code.as_str()),
        ("HD01", "KH01")
    );
    assert_eq!(hd.status, "open");
    let dup = k.create_sale_contract(a, &base).await.unwrap_err();
    assert_eq!(dup.code, "contract_exists");
    let dims = env
        .db
        .dimensions()
        .list_dimensions(a, Some(DimKind::Contract))
        .await
        .unwrap();
    assert_eq!(
        dims.iter().find(|d| d.code == "HD01").unwrap().name,
        "Cung cấp thiết bị nhà máy A"
    );

    let hm = k
        .create_purchase_contract(
            a,
            &ContractInput {
                side: "purchase".into(),
                code: "HDM01".into(),
                name: "Mua vật tư".into(),
                partner_code: "NCC01".into(),
                end_date: String::new(),
                value: 220 * M,
                stages: vec![],
                ..sale_input()
            },
        )
        .await
        .expect("HDM01");

    let tag = |id: DimId| Dims {
        contract: Some(id),
        ..Dims::default()
    };
    let post =
        |dr: &'static str, cr: &'static str, amt: i64, day: time::Date, id: Option<DimId>| {
            let env = &env;
            async move {
                let mut l = vab_app::input::VoucherLineInput {
                    dims: id.map(tag).unwrap_or_default(),
                    ..line(dr, cr, amt)
                };
                if dr == "131" {
                    l.debit_object = Some(kh);
                }
                if cr == "131" {
                    l.credit_object = Some(kh);
                }
                if dr == "331" {
                    l.debit_object = Some(ncc);
                }
                if cr == "331" {
                    l.credit_object = Some(ncc);
                }
                env.db
                    .save_and_post(&env.admin, &voucher("PKT", day, vec![l]), None)
                    .await
                    .expect("post");
            }
        };
    post("131", "511", 600 * M, date!(2026 - 04 - 10), Some(hd.id)).await;
    post("131", "33311", 60 * M, date!(2026 - 04 - 10), Some(hd.id)).await;
    post("632", "154", 450 * M, date!(2026 - 04 - 10), Some(hd.id)).await;
    post("112", "131", 400 * M, date!(2026 - 05 - 15), Some(hd.id)).await;
    post("131", "511", 100 * M, date!(2026 - 05 - 20), None).await;
    post("152", "331", 200 * M, date!(2026 - 05 - 05), Some(hm.id)).await;
    post("331", "112", 50 * M, date!(2026 - 06 - 05), Some(hm.id)).await;

    let row = |c: &Contract| {
        (
            c.invoiced,
            c.settled,
            c.to_invoice,
            c.outstanding,
            c.overdue_amount,
        )
    };
    let s = k
        .sale_contract(a, hd.id, date!(2026 - 07 - 31))
        .await
        .unwrap();
    assert_eq!(row(&s), (660 * M, 400 * M, 440 * M, 260 * M, 370 * M));
    assert_eq!(
        (s.revenue, s.cost, s.progress_permille),
        (600 * M, 450 * M, 600)
    );
    assert_eq!(
        s.stages
            .iter()
            .map(|x| (x.due_date.as_str(), x.paid, x.remaining, x.overdue))
            .collect::<Vec<_>>(),
        vec![
            ("2026-04-30", 330 * M, 0, false),
            ("2026-06-30", 70 * M, 370 * M, true),
            ("2026-09-30", 0, 330 * M, false),
        ]
    );
    let s = k
        .sale_contract(a, hd.id, date!(2026 - 05 - 01))
        .await
        .unwrap();
    assert_eq!(row(&s), (660 * M, 0, 440 * M, 660 * M, 330 * M));

    let p = k
        .purchase_contract(a, hm.id, date!(2026 - 07 - 31))
        .await
        .unwrap();
    assert_eq!(row(&p), (200 * M, 50 * M, 20 * M, 150 * M, 0));
    assert_eq!((p.revenue, p.cost, p.progress_permille), (0, 0, 909));

    let ls = k.sale_contracts(a, date!(2026 - 07 - 31)).await.unwrap();
    assert_eq!(ls.contracts.len(), 1);
    assert_eq!(
        (
            ls.total_value,
            ls.total_invoiced,
            ls.total_settled,
            ls.total_overdue
        ),
        (1_100 * M, 660 * M, 400 * M, 370 * M)
    );
    let lp = k
        .purchase_contracts(a, date!(2026 - 07 - 31))
        .await
        .unwrap();
    assert_eq!(lp.contracts.len(), 1);
    assert!(
        k.sale_contract(a, hm.id, date!(2026 - 07 - 31))
            .await
            .is_err()
    );
    assert!(k.delete_purchase_contract(a, hd.id).await.is_err());

    let up = k
        .update_sale_contract(
            a,
            hd.id,
            &ContractInput {
                name: "Thiết bị nhà máy A (phụ lục 1)".into(),
                stages: vec![stage("2026-06-30", 550 * M), stage("2026-12-31", 550 * M)],
                ..sale_input()
            },
        )
        .await
        .unwrap();
    assert_eq!(up.stages.len(), 2);
    assert!(
        k.update_sale_contract(
            a,
            hd.id,
            &ContractInput {
                side: "purchase".into(),
                ..sale_input()
            }
        )
        .await
        .is_err()
    );
    let s = k
        .sale_contract(a, hd.id, date!(2026 - 07 - 31))
        .await
        .unwrap();
    assert_eq!(
        (s.name.as_str(), s.overdue_amount),
        ("Thiết bị nhà máy A (phụ lục 1)", 150 * M)
    );
    let done = k
        .set_sale_contract_status(
            a,
            hd.id,
            &ContractStatusInput {
                status: "done".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(done.status, "done");
    assert!(
        k.set_sale_contract_status(a, hd.id, &ContractStatusInput { status: "x".into() })
            .await
            .is_err()
    );

    k.delete_purchase_contract(a, hm.id).await.unwrap();
    assert!(
        k.purchase_contract(a, hm.id, date!(2026 - 07 - 31))
            .await
            .is_err()
    );
    assert!(
        k.purchase_contracts(a, date!(2026 - 07 - 31))
            .await
            .unwrap()
            .contracts
            .is_empty()
    );
    let dims = env
        .db
        .dimensions()
        .list_dimensions(a, Some(DimKind::Contract))
        .await
        .unwrap();
    assert!(dims.iter().any(|d| d.code == "HDM01"));
    let again = k
        .create_purchase_contract(
            a,
            &ContractInput {
                side: "purchase".into(),
                code: "HDM01".into(),
                name: "Mua vật tư".into(),
                partner_code: "NCC01".into(),
                end_date: String::new(),
                value: 220 * M,
                stages: vec![],
                ..sale_input()
            },
        )
        .await
        .unwrap();
    assert_eq!(again.id, hm.id);
    env.verify_clean().await;
}
