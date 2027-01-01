use time::macros::date;
use vab_app::ext101h::{ClosingPair, ClosingRulesInput};
use vab_testkit::*;

fn pair(from: &[&str], to: &str, memo: &str) -> ClosingPair {
    ClosingPair {
        from: from.iter().map(|s| s.to_string()).collect(),
        to: to.into(),
        memo: memo.into(),
    }
}

fn inp(pairs: Vec<ClosingPair>) -> ClosingRulesInput {
    ClosingRulesInput {
        pairs,
        reset: false,
    }
}

#[tokio::test]
async fn closing_pairs_can_be_edited_validated_used_and_reset() {
    let env = env().await;
    let a = &env.admin;
    for l in [line("6411", "3388", 300_000), line("632", "3388", 200_000)] {
        env.db
            .save_and_post(a, &voucher("PKT", date!(2026 - 03 - 10), vec![l]), None)
            .await
            .unwrap();
    }
    let x = env.db.ext101h();
    let v = x.closing_rules(a).await.unwrap();
    assert!(!v.custom);
    assert_eq!(v.pairs, v.defaults);
    assert_eq!((v.result.as_str(), v.retained.as_str()), ("911", "4212"));
    assert!(v.pairs.iter().any(|p| p.to == "154"));

    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let p0 = env
        .db
        .closing_ops()
        .closing_preview(a, from, to)
        .await
        .unwrap();
    assert!(
        p0.lines
            .iter()
            .any(|l| l.debit_code == "911" && l.credit_code == "6411")
    );

    let bads = vec![
        inp(vec![pair(&["156"], "632", "x")]),
        inp(vec![
            pair(&["641"], "632", "x"),
            pair(&["6411"], "6421", "y"),
        ]),
        inp(vec![pair(&["6411"], "641", "x")]),
        inp(vec![
            pair(&["632"], "6421", "x"),
            pair(&["641"], "632", "y"),
        ]),
        inp(vec![pair(&["641"], "632", " ")]),
        inp(vec![pair(&["999"], "632", "x")]),
        inp(vec![]),
        ClosingRulesInput {
            pairs: vec![pair(&["641"], "632", "x")],
            reset: true,
        },
    ];
    for b in bads {
        let e = x.save_closing_rules(a, &b).await.expect_err("bad");
        assert_eq!(e.code, "invalid_input", "{b:?}");
    }
    assert!(!x.closing_rules(a).await.unwrap().custom);

    let v = x
        .save_closing_rules(
            a,
            &inp(vec![
                pair(&[" 641 "], "632", "  KC chi phí bán hàng  vào giá vốn "),
                pair(
                    &["621", "622", "623", "627"],
                    "154",
                    "Kết chuyển chi phí sản xuất",
                ),
            ]),
        )
        .await
        .unwrap();
    assert!(v.custom);
    assert_eq!(v.updated_by.as_deref(), Some("admin"));
    assert_eq!(
        v.pairs[0],
        pair(&["641"], "632", "KC chi phí bán hàng vào giá vốn")
    );

    let p1 = env
        .db
        .closing_ops()
        .closing_preview(a, from, to)
        .await
        .unwrap();
    let kc = p1
        .lines
        .iter()
        .find(|l| l.credit_code == "6411")
        .expect("6411");
    assert_eq!((kc.debit_code.as_str(), kc.amount), ("632", 300_000));
    assert!(kc.memo.starts_with("KC chi phí bán hàng vào giá vốn"));
    let g = p1
        .lines
        .iter()
        .find(|l| l.credit_code == "632")
        .expect("632");
    assert_eq!((g.debit_code.as_str(), g.amount), ("911", 500_000));
    assert_eq!(p1.profit, p0.profit);
    env.db
        .closing_ops()
        .closing_post(a, from, to)
        .await
        .unwrap();
    let nets = env.nets().await;
    assert_eq!(nets.get("6411").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("632").copied().unwrap_or(0), 0);
    assert_eq!(nets["4212"], 500_000);

    let v = x
        .save_closing_rules(
            a,
            &ClosingRulesInput {
                pairs: vec![],
                reset: true,
            },
        )
        .await
        .unwrap();
    assert!(!v.custom);
    assert_eq!(v.pairs, v.defaults);
    env.verify_clean().await;
}
