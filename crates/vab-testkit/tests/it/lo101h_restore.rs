use time::macros::date;
use vab_store_sqlite::backup::{backup_files, restore_copy};
use vab_store_sqlite::{Db, create_data, data_path, read_registry};
use vab_testkit::*;

#[tokio::test]
async fn a_backup_restores_into_a_new_data_file_and_leaves_the_live_one_alone() {
    let dir = temp_dir("restore-copy");
    let base = dir.join("data");
    let backups = dir.join("backups");
    let live = create_data(&base, &create_input("cty", false))
        .await
        .unwrap();
    let login = live.login("admin", "matkhau-123").await.expect("login");
    let admin = live.authenticate(&login.token).await.expect("auth").actor;
    live.save_and_post(
        &admin,
        &voucher(
            "PKT",
            date!(2026 - 03 - 01),
            vec![line("111", "711", 5_000_000)],
        ),
        None,
    )
    .await
    .unwrap();
    let saved = live.backup_into(&backups, "cty").await.unwrap();
    let file = saved.file_name().unwrap().to_string_lossy().into_owned();
    live.save_and_post(
        &admin,
        &voucher(
            "PKT",
            date!(2026 - 03 - 02),
            vec![line("111", "711", 1_000_000)],
        ),
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        backup_files(&backups, "cty").first().map(|x| x.0.as_str()),
        Some(file.as_str())
    );

    for (f, code, name, want) in [
        ("../cty.vab", "cty2", "Bản phục hồi", "not_found"),
        ("khong-co.vab", "cty2", "Bản phục hồi", "not_found"),
        (file.as_str(), "cty", "Bản phục hồi", "data_exists"),
        (file.as_str(), "cty 2", "Bản phục hồi", "invalid_input"),
        (file.as_str(), "cty2", "  ", "invalid_input"),
    ] {
        let e = restore_copy(&base, &backups, "cty", f, code, name)
            .await
            .unwrap_err();
        assert_eq!(e.code, want, "{f} {code}");
    }

    let rep = restore_copy(
        &base,
        &backups,
        "cty",
        &file,
        "cty2",
        "Bản phục hồi ngày 01/03",
    )
    .await
    .unwrap();
    assert!(rep.ok() && rep.entries > 0);
    assert!(
        read_registry(&base)
            .iter()
            .any(|e| e.code == "cty2" && e.name == "Bản phục hồi ngày 01/03")
    );
    assert_eq!(
        restore_copy(&base, &backups, "cty", &file, "cty2", "Lần hai")
            .await
            .unwrap_err()
            .code,
        "data_exists"
    );

    let copy = Db::open_file(&data_path(&base, "cty2")).await.unwrap();
    let c = copy.verify().await.unwrap();
    let l = live.verify().await.unwrap();
    assert!(c.ok() && l.ok());
    assert!(
        c.entries < l.entries,
        "the copy stops at the backup; the live file kept its later voucher"
    );
    copy.close().await;
    live.close().await;
}
