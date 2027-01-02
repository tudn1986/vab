#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::path::PathBuf;
use time::Date;
use time::macros::date;
use vab_app::input::{
    CreateDataInput, NewObjectInput, NewUserInput, VoucherInput, VoucherLineInput,
};
use vab_domain::permission::Actor;
use vab_domain::*;
use vab_store_sqlite::{Db, create_data};

pub mod contract;

pub fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vab-test-{tag}-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&d).expect("temp dir");
    d
}

pub struct TestEnv {
    pub dir: PathBuf,
    pub db: Db,
    pub admin: Actor,
    pub admin_token: String,
}

pub fn create_input(code: &str, foreign: bool) -> CreateDataInput {
    CreateDataInput {
        code: code.into(),
        company_name: "Công ty TNHH Thử Nghiệm".into(),
        tax_code: "0101234567".into(),
        address: "1 Phố Thử, Hà Nội".into(),
        rule_package: "VN-TT99-2026".into(),
        fy_start_month: 1,
        books_start_date: date!(2026 - 01 - 01),
        functional_currency: "VND".into(),
        foreign_enabled: foreign,
        vat_method: "deduction".into(),
        vat_period: "month".into(),
        admin_username: "admin".into(),
        admin_password: "matkhau-123".into(),
        admin_display_name: "Quản trị".into(),
    }
}

pub async fn env() -> TestEnv {
    env_with(true).await
}

pub async fn env_with(foreign: bool) -> TestEnv {
    let dir = temp_dir("env");
    let db = create_data(&dir, &create_input("test", foreign))
        .await
        .expect("create data");
    let login = db.login("admin", "matkhau-123").await.expect("login");
    let admin = db.authenticate(&login.token).await.expect("auth").actor;
    TestEnv {
        dir,
        db,
        admin,
        admin_token: login.token,
    }
}

impl TestEnv {
    pub async fn account(&self, code: &str) -> AccountId {
        let v = self
            .db
            .catalog_ops()
            .list_accounts(&self.admin)
            .await
            .expect("accounts");
        v.into_iter()
            .find(|a| a.code.as_str() == code)
            .unwrap_or_else(|| panic!("no account {code}"))
            .id
    }

    pub async fn object(&self, code: &str, kind: &str) -> ObjectId {
        self.db
            .catalog_ops()
            .add_object(
                &self.admin,
                &NewObjectInput {
                    code: code.into(),
                    name: format!("Đối tượng {code}"),
                    kind: kind.into(),
                    tax_code: "0309876543".into(),
                    address: String::new(),
                    roles: None,
                },
            )
            .await
            .expect("object")
            .id
    }

    pub async fn user(&self, name: &str, roles: &[&str], self_posting: bool) -> Actor {
        self.db
            .users()
            .create_user(
                &self.admin,
                &NewUserInput {
                    username: name.into(),
                    display_name: name.into(),
                    password: "matkhau-456".into(),
                    self_posting,
                    role_codes: roles.iter().map(|s| (*s).to_owned()).collect(),
                },
            )
            .await
            .expect("create user");
        let first = self
            .db
            .login(name, "matkhau-456")
            .await
            .expect("first login");
        let id = self
            .db
            .authenticate(&first.token)
            .await
            .expect("first session")
            .actor
            .user_id;
        for (old, new) in [
            ("matkhau-456", "matkhau-tam-1"),
            ("matkhau-tam-1", "matkhau-456"),
        ] {
            self.db
                .change_password(id, old, new)
                .await
                .expect("first password change");
        }
        let l = self
            .db
            .login(name, "matkhau-456")
            .await
            .expect("login user");
        self.db
            .authenticate(&l.token)
            .await
            .expect("auth user")
            .actor
    }

    pub async fn totals(&self) -> (i64, i64) {
        let mut c = self.db.write_conn().await.expect("conn");
        let r: (Option<i64>, Option<i64>) =
            sqlx::query_as("SELECT SUM(debit), SUM(credit) FROM account_balance")
                .fetch_one(&mut *c)
                .await
                .expect("sum");
        (r.0.unwrap_or(0), r.1.unwrap_or(0))
    }

    pub async fn nets(&self) -> HashMap<String, i64> {
        let mut c = self.db.write_conn().await.expect("conn");
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT a.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) FROM ledger_line l JOIN account a ON a.id = l.account_id GROUP BY a.code",
        )
        .fetch_all(&mut *c)
        .await
        .expect("nets");
        rows.into_iter().collect()
    }

    pub async fn account_rules(&self, mode: &str) {
        for r in self
            .db
            .pairs()
            .pair_rules(&self.admin)
            .await
            .expect("rules")
        {
            if r.kind == "account_missing" && mode == "allow" {
                continue;
            }
            if vab_app::pairs::SINGLE_KINDS.contains(&r.kind.as_str()) {
                let i = vab_app::pairs::PairRuleInput {
                    kind: r.kind,
                    doc_type: r.doc_type,
                    debit: r.debit,
                    credit: r.credit,
                    mode: mode.to_owned(),
                    message: r.message,
                };
                self.db
                    .pairs()
                    .pair_rule_update(&self.admin, r.id, &i)
                    .await
                    .expect("rule mode");
            }
        }
    }

    pub async fn verify_clean(&self) {
        let r = self.db.verify().await.expect("verify");
        assert!(r.ok(), "verify issues: {:?}", r.issues);
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn line(debit: &str, credit: &str, amount: i64) -> VoucherLineInput {
    VoucherLineInput {
        debit_code: Some(debit.into()),
        credit_code: Some(credit.into()),
        amount: Some(amount),
        ..Default::default()
    }
}

pub fn voucher(ty: &str, d: Date, lines: Vec<VoucherLineInput>) -> VoucherInput {
    VoucherInput {
        memo: "Thử nghiệm".into(),
        ..VoucherInput::new(ty.into(), d, d, lines)
    }
}
