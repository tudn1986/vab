use std::collections::HashSet;
use time::macros::date;
use vab_testkit::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn fifty_tasks_with_a_period_lock_in_between() {
    let env = env().await;
    let periods = env.db.catalog_ops().list_periods(&env.admin).await.unwrap();
    let march = periods
        .iter()
        .find(|p| p.start == date!(2026 - 03 - 01))
        .unwrap()
        .clone();
    for p in periods.iter().filter(|p| p.start < march.start) {
        env.db
            .catalog_ops()
            .lock_period(&env.admin, p.id)
            .await
            .unwrap();
    }

    let mut handles = Vec::new();
    for i in 0..50i64 {
        let (db, actor) = (env.db.clone(), env.admin.clone());
        handles.push(tokio::spawn(async move {
            let d = if i % 2 == 0 {
                date!(2026 - 03 - 10)
            } else {
                date!(2026 - 04 - 10)
            };
            let v = voucher("PT", d, vec![line("111", "511", 1_000 + i)]);
            let r = db.save_and_post(&actor, &v, None).await;
            (i, d, r.map(|x| x.voucher.voucher_no.to_string()))
        }));
    }
    let locker = {
        let (db, actor, id) = (env.db.clone(), env.admin.clone(), march.id);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            db.catalog_ops()
                .lock_period(&actor, id)
                .await
                .map(|r| r.period.locked_at)
        })
    };
    let mut ok_numbers = HashSet::new();
    let (mut ok, mut closed) = (0, 0);
    for h in handles {
        let (i, d, r) = h.await.unwrap();
        match r {
            Ok(no) => {
                assert!(
                    ok_numbers.insert(no.clone()),
                    "voucher number {no} issued twice"
                );
                ok += 1;
            }
            Err(e) => {
                assert_eq!(
                    e.code, "period_closed",
                    "task {i} failed for another reason: {e}"
                );
                assert_eq!(
                    d,
                    date!(2026 - 03 - 10),
                    "only a March voucher can meet the lock"
                );
                closed += 1;
            }
        }
    }
    let locked_at = locker.await.unwrap().unwrap().expect("lock time");
    assert_eq!(ok + closed, 50);
    assert!(ok >= 25, "all 25 April vouchers succeed: {ok}");

    env.verify_clean().await;
    let n: (i64, i64) = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_as("SELECT COUNT(*), COALESCE(MAX(entry_no), 0) FROM ledger_entry")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(n, (ok, ok));
    let late: (i64,) = {
        let mut c = env.db.write_conn().await.unwrap();
        let ts = vab_store_sqlite::t2s(locked_at);
        sqlx::query_as("SELECT COUNT(*) FROM ledger_entry WHERE posting_date BETWEEN '2026-03-01' AND '2026-03-31' AND posted_at > ?1")
            .bind(ts)
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(
        late.0, 0,
        "a voucher slipped into the period after it was locked"
    );
    let sum: i64 = {
        let mut c = env.db.write_conn().await.unwrap();
        let r: (i64,) = sqlx::query_as("SELECT COALESCE(SUM(amount),0) FROM ledger_line l JOIN account a ON a.id = l.account_id WHERE a.code = '111' AND l.side = 'D'").fetch_one(&mut *c).await.unwrap();
        r.0
    };
    assert_eq!(env.nets().await["111"], sum);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_entries_stay_gap_free_and_balances_match() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let n = 600;
    for i in 0..n {
        let day = 1 + (i % 28) as u8;
        let d = date!(2026 - 05 - 01).replace_day(day).unwrap();
        let mut l = if i % 3 == 0 {
            line("131", "511", 10_000 + i)
        } else if i % 3 == 1 {
            line("111", "131", 5_000 + i)
        } else {
            line("6428", "111", 100 + i)
        };
        l.debit_object = (i % 3 == 0).then_some(cust);
        l.credit_object = (i % 3 == 1).then_some(cust);
        let ty = if i % 3 == 1 {
            "PT"
        } else if i % 3 == 2 {
            "PC"
        } else {
            "PKT"
        };
        env.db
            .save_and_post(&env.admin, &voucher(ty, d, vec![l]), None)
            .await
            .unwrap();
    }
    let t = std::time::Instant::now();
    env.verify_clean().await;
    let r = env.db.verify().await.unwrap();
    assert_eq!(r.entries, i64::from(n as i32));
    eprintln!("verify of {n} entries took {:?}", t.elapsed());
    let (d, c) = env.totals().await;
    assert_eq!(d, c);
}
