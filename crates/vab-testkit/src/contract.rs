use vab_store_sqlite::Db;

#[allow(async_fn_in_trait)]
pub trait StoreFactory {
    async fn create(&self, code: &str) -> (Db, std::path::PathBuf);
}

pub struct SqliteFactory;

impl StoreFactory for SqliteFactory {
    async fn create(&self, code: &str) -> (Db, std::path::PathBuf) {
        let dir = crate::temp_dir("contract");
        let db = vab_store_sqlite::create_data(&dir, &crate::create_input(code, true))
            .await
            .expect("create");
        (db, dir)
    }
}
