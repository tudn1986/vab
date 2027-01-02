use time::macros::date;
use vab_app::fx_issue::*;
use vab_app::input::VoucherLineInput;
use vab_testkit::*;

fn usd(debit: &str, credit: &str, cents: i64) -> VoucherLineInput {
    VoucherLineInput {
        debit_code: Some(debit.into()),
        credit_code: Some(credit.into()),
        original: Some(cents),
        ..Default::default()
    }
}

fn usd_voucher(
    ty: &str,
    d: time::Date,
    lines: Vec<VoucherLineInput>,
) -> vab_app::input::VoucherInput {
    let mut v = voucher(ty, d, lines);
    v.currency = Some("USD".into());
    v
}

fn jan() -> FxIssueRange {
    FxIssueRange {
        from: "2026-01-01".into(),
        to: "2026-01-31".into(),
    }
}

fn method(m: &str) -> FxMethodInput {
    FxMethodInput { method: m.into() }
}

#[tokio::test]
async fn cash_out_rate_by_date_average_and_specific_identification() {
    let env = env().await;
    let a = &env.admin;
    for (d, r) in [
        (date!(2026 - 01 - 02), "25000"),
        (date!(2026 - 01 - 20), "27000"),
    ] {
        env.db
            .catalog_ops()
            .set_exchange_rate(a, "USD", d, r)
            .await
            .unwrap();
    }
    let e = &env;
    let post = |ty: &'static str, d: time::Date, l: VoucherLineInput| {
        let v = usd_voucher(ty, d, vec![l]);
        async move {
            e.db.save_and_post(a, &v, None).await.unwrap();
        }
    };
    post("BC", date!(2026 - 01 - 02), usd("112", "711", 10_000)).await;
    post("BC", date!(2026 - 01 - 20), usd("112", "711", 10_000)).await;
    post("PKT", date!(2026 - 01 - 10), usd("156", "112", 5_000)).await;
    let n = env.nets().await;
    assert_eq!(n["112"], 2_500_000 + 2_700_000 - 1_250_000);
    assert_eq!(n.get("635").copied().unwrap_or(0), 0);

    let k = env.db.fx_issue();
    let v = k.fx_issue_preview(a, &jan()).await.unwrap();
    assert_eq!(v.method, "weighted_average");
    assert_eq!(v.lines.len(), 1);
    assert_eq!(
        (v.lines[0].booked, v.lines[0].expected),
        (1_250_000, Some(1_250_000))
    );
    assert!(v.adjust.is_empty());
    assert_eq!(
        k.fx_issue_post(a, &jan()).await.unwrap_err().code,
        "nothing_to_do"
    );

    k.set_fx_issue_method(a, &method("specific_identification"))
        .await
        .unwrap();
    post("PKT", date!(2026 - 01 - 25), usd("156", "112", 5_000)).await;
    assert_eq!(env.nets().await["112"], 3_950_000 - 1_350_000);
    k.set_fx_issue_method(a, &method("weighted_average"))
        .await
        .unwrap();
    assert!(k.set_fx_issue_method(a, &method("fifo")).await.is_err());
    let v = k.fx_issue_preview(a, &jan()).await.unwrap();
    assert_eq!(v.lines.len(), 2);
    assert_eq!(
        (v.lines[1].booked, v.lines[1].expected, v.lines[1].diff),
        (1_350_000, Some(1_316_667), 33_333)
    );
    assert_eq!((v.gain, v.loss), (33_333, 0));
    let done = k.fx_issue_post(a, &jan()).await.unwrap();
    assert!(done.entry_no.is_some());
    let n = env.nets().await;
    assert_eq!(n["112"], 2_633_333);
    assert_eq!(n["515"], -33_333);
    let v = k.fx_issue_preview(a, &jan()).await.unwrap();
    assert_eq!(
        (v.adjust[0].computed, v.adjust[0].posted, v.adjust[0].diff),
        (33_333, 33_333, 0)
    );
    assert!(k.fx_issue_post(a, &jan()).await.is_err());
    assert!(
        k.fx_issue_preview(
            a,
            &FxIssueRange {
                from: "2026-02-01".into(),
                to: "2026-01-31".into()
            }
        )
        .await
        .is_err()
    );

    k.set_fx_issue_method(a, &method("specific_identification"))
        .await
        .unwrap();
    let v = k.fx_issue_preview(a, &jan()).await.unwrap();
    assert_eq!(v.unpicked, 2);
    let (l10, l25) = (v.lines[0].line.clone(), v.lines[1].line.clone());
    let s = k.fx_issue_sources(a, &l10).await.unwrap();
    assert_eq!(
        (s.original, s.sources.len()),
        (5_000, 1),
        "chỉ dòng thu 02/01 có trước 10/01"
    );
    let src02 = s.sources[0].line.clone();
    let pick = |line: &str, src: &str, o: i64| FxPickInput {
        line: line.into(),
        picks: vec![FxPick {
            source: src.into(),
            original: o,
        }],
    };
    k.set_fx_issue_picks(a, &pick(&l10, &src02, 5_000))
        .await
        .unwrap();
    let s = k.fx_issue_sources(a, &l25).await.unwrap();
    assert_eq!(
        s.sources.iter().map(|x| x.remaining).collect::<Vec<_>>(),
        vec![5_000, 10_000]
    );
    let src20 = s.sources[1].line.clone();
    assert!(
        k.set_fx_issue_picks(a, &pick(&l25, &src02, 6_000))
            .await
            .is_err()
    );
    assert!(
        k.set_fx_issue_picks(a, &pick(&l10, &src20, 5_000))
            .await
            .is_err()
    );
    assert!(
        k.set_fx_issue_picks(a, &pick(&l25, &l25, 5_000))
            .await
            .is_err()
    );
    assert!(
        k.set_fx_issue_picks(
            a,
            &FxPickInput {
                line: l25.clone(),
                picks: vec![
                    FxPick {
                        source: src20.clone(),
                        original: 1_000
                    },
                    FxPick {
                        source: src20.clone(),
                        original: 1_000
                    }
                ],
            }
        )
        .await
        .is_err()
    );
    assert!(
        k.set_fx_issue_picks(a, &pick("x:1", &src02, 1))
            .await
            .is_err()
    );
    k.set_fx_issue_picks(a, &pick(&l25, &src20, 5_000))
        .await
        .unwrap();
    let v = k.fx_issue_preview(a, &jan()).await.unwrap();
    assert_eq!(v.unpicked, 0);
    assert_eq!((v.adjust[0].computed, v.adjust[0].diff), (0, -33_333));
    k.set_fx_issue_picks(a, &pick(&l25, &src02, 5_000))
        .await
        .unwrap();
    let v = k.fx_issue_preview(a, &jan()).await.unwrap();
    assert_eq!(v.lines[1].expected, Some(1_250_000));
    assert_eq!(
        (v.adjust[0].computed, v.adjust[0].posted, v.adjust[0].diff),
        (100_000, 33_333, 66_667)
    );
    k.fx_issue_post(a, &jan()).await.unwrap();
    let n = env.nets().await;
    assert_eq!(n["112"], 2_700_000, "còn lại đúng lô 20/01");
    assert_eq!(n["515"], -100_000);
    let s = k
        .set_fx_issue_picks(
            a,
            &FxPickInput {
                line: l25.clone(),
                picks: vec![],
            },
        )
        .await
        .unwrap();
    assert!(s.picks.is_empty());
    env.verify_clean().await;
}
