use std::time::Instant;
use time::macros::date;
use vab_catalog::Catalog;
use vab_reports::books::{self, BookOptions};
use vab_reports::statements::run_statement;
use vab_testkit::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "heavy: several minutes in debug builds"]
async fn ten_thousand_entries_stay_gap_free_and_post_fast() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let n: i64 = 10_000;
    let t = Instant::now();
    let mut slowest = std::time::Duration::ZERO;
    for i in 0..n {
        let day = u8::try_from(1 + i % 28).unwrap();
        let d = date!(2026 - 05 - 01).replace_day(day).unwrap();
        let (ty, mut l) = match i % 3 {
            0 => ("PKT", line("131", "511", 10_000 + i)),
            1 => ("PT", line("111", "131", 5_000 + i)),
            _ => ("PC", line("6428", "111", 100 + i)),
        };
        l.debit_object = (i % 3 == 0).then_some(cust);
        l.credit_object = (i % 3 == 1).then_some(cust);
        let s = Instant::now();
        env.db
            .save_and_post(&env.admin, &voucher(ty, d, vec![l]), None)
            .await
            .unwrap();
        slowest = slowest.max(s.elapsed());
    }
    let total = t.elapsed();
    let avg = total / u32::try_from(n).unwrap();
    let v = Instant::now();
    let rep = env.db.verify().await.unwrap();
    let verify_time = v.elapsed();
    eprintln!(
        "VOLUME entries={n} total={total:?} avg_post={avg:?} slowest_post={slowest:?} verify={verify_time:?}"
    );
    assert!(rep.ok(), "{:?}", rep.issues);
    assert_eq!(rep.entries, n, "no gap in entry numbers after {n} entries");
    let (d, c) = env.totals().await;
    assert_eq!(d, c);
    assert!(
        avg.as_millis() < 50,
        "REQ: posting one voucher under 50 ms; got {avg:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "heavy"]
async fn one_hundred_thousand_ledger_lines_report_in_time() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let vouchers = 1_000;
    let per = 50;
    let t = Instant::now();
    for v in 0..vouchers {
        let d = date!(2026 - 01 - 01)
            .replace_ordinal(1 + (v % 360) as u16)
            .unwrap();
        let lines: Vec<_> = (0..per)
            .map(|k| {
                let mut l = if k % 2 == 0 {
                    line("131", "511", 1_000 + k as i64)
                } else {
                    line("6428", "111", 10 + k as i64)
                };
                l.debit_object = (k % 2 == 0).then_some(cust);
                l
            })
            .collect();
        env.db
            .save_and_post(&env.admin, &voucher("PKT", d, lines), None)
            .await
            .unwrap();
    }
    let seed = t.elapsed();
    let cat = Catalog::tt99().unwrap();
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    let lines: (i64,) = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_as("SELECT COUNT(*) FROM ledger_line")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    let t1 = Instant::now();
    let b01 = run_statement(&env.db, &cat, "B01", from, to).await.unwrap();
    let b01_time = t1.elapsed();
    let t2 = Instant::now();
    let tb = books::trial_balance(&env.db, from, to, None, BookOptions::default())
        .await
        .unwrap();
    let tb_time = t2.elapsed();
    let t3 = Instant::now();
    let gl = books::general_ledger(&env.db, "111", from, to, BookOptions::default())
        .await
        .unwrap();
    let gl_time = t3.elapsed();
    let t4 = Instant::now();
    assert!(env.db.verify().await.unwrap().ok());
    let verify_time = t4.elapsed();
    eprintln!(
        "VOLUME ledger_lines={} seed={seed:?} B01={b01_time:?} trial_balance={tb_time:?} ledger_111({} rows)={gl_time:?} verify={verify_time:?}",
        lines.0,
        gl.rows.len()
    );
    assert!(lines.0 >= 100_000);
    assert!(tb.balanced);
    assert!(!b01.rows.is_empty());
    assert!(
        b01_time.as_secs_f64() < 2.0,
        "REQ-6.1: B01 under 2 s on 100,000 lines; got {b01_time:?}"
    );
}
