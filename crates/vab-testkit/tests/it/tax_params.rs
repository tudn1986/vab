use time::macros::date;
use vab_reports::vat::s61_book;
use vab_testkit::*;

#[tokio::test]
async fn tx4_vat_method_and_period_are_stored_and_used() {
    let dir = temp_dir("tx4");
    let mut input = create_input("tx4", false);
    input.vat_method = "direct".into();
    input.vat_period = "quarter".into();
    let db = vab_store_sqlite::create_data(&dir, &input).await.unwrap();

    let stored: (String, String) = {
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_as("SELECT vat_method, vat_period FROM accounting_settings WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(stored, ("direct".to_owned(), "quarter".to_owned()));

    let s61 = s61_book(&db, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(s61.vat_method, "direct");
    assert!(
        s61.applicability_note.is_none(),
        "S61-DN is the book of the direct method: no warning: {:?}",
        s61.applicability_note
    );
    drop(db);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn tx4_unknown_vat_method_or_period_is_refused_cleanly() {
    for (method, period) in [("khac", "month"), ("deduction", "year")] {
        let dir = temp_dir("tx4-bad");
        let mut input = create_input("tx4bad", false);
        input.vat_method = method.into();
        input.vat_period = period.into();
        let err = vab_store_sqlite::create_data(&dir, &input)
            .await
            .err()
            .unwrap_or_else(|| panic!("{method}/{period} must be refused"));
        assert_eq!(err.code, "invalid_input", "{method}/{period}: {err}");
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert!(left.is_empty(), "no data file is left behind: {left:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
