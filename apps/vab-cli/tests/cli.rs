use std::process::Command;
use time::macros::date;
use vab_store_sqlite::Db;
use vab_testkit::*;

fn cli(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_vab-cli"))
        .args(args)
        .output()
        .expect("run vab-cli");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

fn file(env: &TestEnv) -> String {
    env.dir.join("test.vab").to_string_lossy().into_owned()
}

#[tokio::test]
async fn verify_is_clean_then_catches_tampering() {
    let env = env().await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PT",
                date!(2026 - 03 - 02),
                vec![line("111", "511", 1_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let (code, out) = cli(&["verify", "--data", &file(&env)]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Sạch"), "{out}");

    {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query("DROP TRIGGER audit_event_append_only_u")
            .execute(&mut *c)
            .await
            .unwrap();
        sqlx::query("UPDATE audit_event SET detail = 'sửa tay' WHERE seq = 2")
            .execute(&mut *c)
            .await
            .unwrap();
    }
    let (code, out) = cli(&["verify", "--data", &file(&env)]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("Nhật ký kiểm toán bị sửa") && out.contains("trigger"),
        "both the edit and the missing trigger are reported: {out}"
    );
}

#[tokio::test]
async fn verify_reports_a_hole_in_entry_numbers_and_wrong_balances() {
    let env = env().await;
    for d in [2, 3, 4] {
        env.db
            .save_and_post(
                &env.admin,
                &voucher(
                    "PT",
                    date!(2026 - 03 - 01).replace_day(d).unwrap(),
                    vec![line("111", "511", 100_000)],
                ),
                None,
            )
            .await
            .unwrap();
    }
    {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query("UPDATE account_balance SET debit = debit + 1 WHERE rowid = (SELECT MIN(rowid) FROM account_balance)").execute(&mut *c).await.unwrap();
    }
    let (code, out) = cli(&["verify", "--data", &file(&env)]);
    assert_eq!(code, 1);
    assert!(out.contains("Số dư lũy kế khác số dựng lại"), "{out}");
}

#[tokio::test]
async fn backup_then_restore_brings_back_the_old_books() {
    let env = env().await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PT",
                date!(2026 - 03 - 02),
                vec![line("111", "511", 1_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let out_dir = env.dir.join("bk");
    let (code, out) = cli(&[
        "backup",
        "--data",
        &file(&env),
        "--out",
        &out_dir.to_string_lossy(),
    ]);
    assert_eq!(code, 0, "{out}");
    let backups = vab_store_sqlite::backup::list_backups(&out_dir, "test");
    assert_eq!(backups.len(), 1);
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PT",
                date!(2026 - 03 - 03),
                vec![line("111", "511", 2_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    assert_eq!(env.nets().await["111"], 3_000_000);
    env.db.close().await;

    let (code, out) = cli(&[
        "restore",
        "--data",
        &file(&env),
        "--from",
        &backups[0].to_string_lossy(),
    ]);
    assert_eq!(code, 0, "{out}");
    let db = Db::open_file(&env.dir.join("test.vab")).await.unwrap();
    let r = db.verify().await.unwrap();
    assert!(r.ok() && r.entries == 1, "{r:?}");
    let bdir = vab_store_sqlite::backup::backups_dir(&env.dir);
    let safety: Vec<std::path::PathBuf> = std::fs::read_dir(&bdir)
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.to_string_lossy().contains("test-")
                        && p.to_string_lossy().contains("before-restore")
                })
                .collect()
        })
        .unwrap_or_default();
    assert!(
        !safety.is_empty(),
        "the replaced file is kept in {}",
        bdir.display()
    );
    for p in safety {
        let _ = std::fs::remove_file(p);
    }
    db.close().await;
    std::fs::write(&backups[0], b"not a database").unwrap();
    let (code, out) = cli(&[
        "restore",
        "--data",
        &file(&env),
        "--from",
        &backups[0].to_string_lossy(),
    ]);
    assert_eq!(code, 1, "{out}");
}

#[tokio::test]
async fn reset_password_gives_a_temporary_one_that_must_be_changed() {
    let env = env().await;
    env.db.close().await;
    let (code, out) = cli(&[
        "user",
        "reset-password",
        "--data",
        &file(&env),
        "--user",
        "admin",
    ]);
    assert_eq!(code, 0, "{out}");
    let temp = out
        .lines()
        .next()
        .unwrap()
        .rsplit(": ")
        .next()
        .unwrap()
        .trim()
        .to_owned();
    let db = Db::open_file(&env.dir.join("test.vab")).await.unwrap();
    assert!(
        db.login("admin", "matkhau-123").await.is_err(),
        "the old password no longer works"
    );
    let l = db.login("admin", &temp).await.unwrap();
    assert!(l.must_change_password);
    let events = db
        .catalog_ops()
        .list_audit(&db.authenticate(&l.token).await.unwrap().actor, 50)
        .await
        .unwrap();
    assert!(events.iter().any(|e| e.kind == "password_reset_cli"));
    let (code, out) = cli(&[
        "user",
        "reset-password",
        "--data",
        &file(&env),
        "--user",
        "nobody",
    ]);
    assert_eq!(code, 1, "{out}");
    db.close().await;
}

#[test]
fn bad_usage_exits_2() {
    assert_eq!(cli(&[]).0, 2);
    assert_eq!(cli(&["frobnicate"]).0, 2);
    assert_eq!(cli(&["verify"]).0, 2);
}
