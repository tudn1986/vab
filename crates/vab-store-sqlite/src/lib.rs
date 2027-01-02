#![forbid(unsafe_code)]

macro_rules! impl_port {
    (
        $port:ident, $svc:ident;
        $( $name:ident ( $( $arg:ident : $ty:ty ),* ) -> $ret:ty = $( $func:ident . $act:ident )|+ ; )*
        $( @guarded $gname:ident ( $( $garg:ident : $gty:ty ),* ) -> $gret:ty = $( $gfunc:ident . $gact:ident )|+ , $extra:ident ; )*
    ) => {
        impl vab_app::service::$port for Db {
            $(
                async fn $name(
                    &self,
                    actor: &vab_domain::permission::Actor
                    $(, $arg: $ty)*
                ) -> Result<$ret, vab_app::AppError> {
                    Db::$name(self, actor $(, $arg)*).await
                }
            )*
            $(
                async fn $gname(
                    &self,
                    actor: &vab_domain::permission::Actor
                    $(, $garg: $gty)*
                ) -> Result<$gret, vab_app::AppError> {
                    Db::$gname(self, actor $(, $garg)*).await
                }
                async fn $extra(
                    &self,
                    actor: &vab_domain::permission::Actor
                    $(, $garg: $gty)*
                ) -> Result<Vec<(vab_domain::permission::Function, vab_domain::permission::Action)>, vab_app::AppError> {
                    Db::$extra(self, actor $(, $garg)*).await
                }
            )*
        }
    };
}

mod account_move;
mod advance;
mod ai;
mod ai_skills;
mod assembly;
mod assets;
mod audit;
pub mod backup;
mod bank;
mod bankacct;
mod branch;
mod branch_guard;
mod cancel;
mod cash_forecast;
mod cash_item;
mod cashcount;
mod cashctl;
mod catalog_ext;
mod catalog_ops;
mod cit;
mod closing_fx;
mod closing_opening_view;
mod closing_ops;
mod closing_rules;
mod codec;
mod comparative;
mod contracts;
mod copy;
mod cost_alloc;
mod custody;
mod deferred;
mod dim_extra;
mod dimensions;
mod drill;
mod ext101h;
mod fx_issue;
mod fx_reval;
pub use fx_reval::{FxSkipped, FxTrial};
mod jobcost_out;
mod leafpick;
mod loans;
mod order_profit;
mod overhead;
pub mod pairs;
mod production;
mod purchase;
mod purchase_suggest;
pub mod request_log;
mod reversal;
mod stagecost;
mod term_class;
mod vat_expired;
mod voucher_due;
pub use branch::BranchScope;
mod appsettings;
mod einvoice_inbox;
mod invoice_lines;
mod jobcost;
mod ledger_read;
mod listing;
mod load;
mod notetext;
mod orders;
mod package;
mod partners;
mod payroll;
mod policy;
mod posting;
mod prodcost;
mod recurring;
mod reports_store;
mod review;
mod setup;
mod signers;
mod sqlsafe;
mod stock;
mod stock_doc;
mod taxreturn;
mod trade;
mod trade_adjust;
mod trade_lines;
mod trade_list;
mod trade_rights;
mod user_pref;
mod users;
mod vat_ops;
mod vouchers;

pub use ledger_read::LedgerSnapshot;
pub mod verify;

pub(crate) async fn reference_schema(
    version: i64,
) -> Result<std::collections::HashMap<(String, String), Option<String>>, AppError> {
    use sqlx::{ConnectOptions, Connection};
    let mut c = SqliteConnectOptions::new()
        .filename(":memory:")
        .connect()
        .await
        .map_err(db)?;
    for (_, script) in MIGRATIONS.iter().filter(|(v, _)| *v <= version) {
        sqlx::raw_sql(*script).execute(&mut c).await.map_err(db)?;
    }
    let rows: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT type, name, sql FROM sqlite_master")
            .fetch_all(&mut c)
            .await
            .map_err(db)?;
    let _ = c.close().await;
    Ok(rows.into_iter().map(|(k, n, s)| ((k, n), s)).collect())
}

pub use ai::*;
pub use ai_skills::*;
pub use catalog_ops::*;
pub use closing_ops::*;
pub use codec::*;
pub use reports_store::*;
pub use setup::*;
pub use users::*;
pub use vouchers::*;

use sqlx::pool::PoolConnection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Sqlite, SqliteConnection, SqlitePool};
use std::path::{Path, PathBuf};
use std::time::Duration;
use vab_app::AppError;

pub const SCHEMA_VERSION: i64 = 73;
const MIGRATION_0001: &str = include_str!("../migrations/0001_init.sql");
const MIGRATION_0002: &str = include_str!("../migrations/0002_invoices.sql");
const MIGRATION_0003: &str = include_str!("../migrations/0003_stock.sql");
const MIGRATION_0004: &str = include_str!("../migrations/0004_assets_payroll.sql");
const MIGRATION_0005: &str = include_str!("../migrations/0005_trade_adjust.sql");
const MIGRATION_0006: &str = include_str!("../migrations/0006_stock_transfer.sql");
const MIGRATION_0007: &str = include_str!("../migrations/0007_stocktake.sql");
const MIGRATION_0008: &str = include_str!("../migrations/0008_specific_cost.sql");
const MIGRATION_0009: &str = include_str!("../migrations/0009_attendance.sql");
const MIGRATION_0010: &str = include_str!("../migrations/0010_cit.sql");
const MIGRATION_0011: &str = include_str!("../migrations/0011_prodcost.sql");
const MIGRATION_0012: &str = include_str!("../migrations/0012_cash_control.sql");
const MIGRATION_0013: &str = include_str!("../migrations/0013_prodcost_receipt.sql");
const MIGRATION_0014: &str = include_str!("../migrations/0014_bank_recon.sql");
const MIGRATION_0015: &str = include_str!("../migrations/0015_asset_disposal.sql");
const MIGRATION_0016: &str = include_str!("../migrations/0016_asset_transfer.sql");
const MIGRATION_0017: &str = include_str!("../migrations/0017_recurring_voucher.sql");
const MIGRATION_0018: &str = include_str!("../migrations/0018_cit_category.sql");
const MIGRATION_0019: &str = include_str!("../migrations/0019_tax_return.sql");
const MIGRATION_0020: &str = include_str!("../migrations/0020_report_note_text.sql");
const MIGRATION_0021: &str = include_str!("../migrations/0021_tax_return_kk05.sql");
const MIGRATION_0022: &str = include_str!("../migrations/0022_pit_settlement_return.sql");
const MIGRATION_0023: &str = include_str!("../migrations/0023_payroll_advance.sql");
const MIGRATION_0024: &str = include_str!("../migrations/0024_payroll_deduction.sql");
const MIGRATION_0025: &str = include_str!("../migrations/0025_asset_upgrade.sql");
const MIGRATION_0026: &str = include_str!("../migrations/0026_employee_bhxh_no.sql");
const MIGRATION_0027: &str = include_str!("../migrations/0027_employee_leave.sql");
const MIGRATION_0028: &str = include_str!("../migrations/0028_report_note_text_interim.sql");
const MIGRATION_0029: &str = include_str!("../migrations/0029_report_signers.sql");
const MIGRATION_0030: &str = include_str!("../migrations/0030_review_item.sql");
const MIGRATION_0031: &str = include_str!("../migrations/0031_dimensions.sql");
const MIGRATION_0032: &str = include_str!("../migrations/0032_bank_account.sql");
const MIGRATION_0033: &str = include_str!("../migrations/0033_cash_count.sql");
const MIGRATION_0034: &str = include_str!("../migrations/0034_policy_and_account_params.sql");
const MIGRATION_0035: &str = include_str!("../migrations/0035_orders.sql");
const MIGRATION_0036: &str = include_str!("../migrations/0036_asset_methods.sql");
const MIGRATION_0037: &str = include_str!("../migrations/0037_assembly_jobcost.sql");
const MIGRATION_0038: &str = include_str!("../migrations/0038_object_roles.sql");
const MIGRATION_0039: &str = include_str!("../migrations/0039_trade_lines_einvoice_inbox.sql");
const MIGRATION_0040: &str = include_str!("../migrations/0040_stock_move_account.sql");
const MIGRATION_0041: &str = include_str!("../migrations/0041_catalog_ext.sql");
const MIGRATION_0042: &str = include_str!("../migrations/0042_lo101h.sql");
const MIGRATION_0043: &str = include_str!("../migrations/0043_lo101h_offset.sql");
const MIGRATION_0044: &str = include_str!("../migrations/0044_lo101i_branch.sql");
const MIGRATION_0045: &str = include_str!("../migrations/0045_lo101i_cash_item.sql");
const MIGRATION_0046: &str = include_str!("../migrations/0046_lo101i_dims2.sql");
const MIGRATION_0047: &str = include_str!("../migrations/0047_lo101i_production.sql");
const MIGRATION_0048: &str = include_str!("../migrations/0048_lo101i_deferred.sql");
const MIGRATION_0049: &str = include_str!("../migrations/0049_lo101i_loans.sql");
const MIGRATION_0050: &str = include_str!("../migrations/0050_lo101i_contracts.sql");
const MIGRATION_0051: &str = include_str!("../migrations/0051_lo101i_fx_issue.sql");
const MIGRATION_0052: &str = include_str!("../migrations/0052_lo101k_assistant.sql");
const MIGRATION_0053: &str = include_str!("../migrations/0053_lo102_mua.sql");
const MIGRATION_0054: &str = include_str!("../migrations/0054_lo103_einv.sql");
const MIGRATION_0055: &str = include_str!("../migrations/0055_sxdm_settings.sql");
const MIGRATION_0056: &str = include_str!("../migrations/0056_ds_view_template.sql");
const MIGRATION_0057: &str = include_str!("../migrations/0057_huy_chung_tu.sql");
const MIGRATION_0058: &str = include_str!("../migrations/0058_chung_tu_dao.sql");
const MIGRATION_0059: &str = include_str!("../migrations/0059_phieu_kho.sql");
const MIGRATION_0060: &str = include_str!("../migrations/0060_khau_hao_theo_ngay.sql");
const MIGRATION_0061: &str = include_str!("../migrations/0061_tong_hop.sql");
const MIGRATION_0062: &str = include_str!("../migrations/0062_tien_gia_thanh_kho_mua.sql");
const MIGRATION_0063: &str = include_str!("../migrations/0063_cap_tai_khoan.sql");
const MIGRATION_0064: &str = include_str!("../migrations/0064_canh_bao_tai_khoan.sql");
const MIGRATION_0065: &str = include_str!("../migrations/0065_goi_y_phieu_mua.sql");
const MIGRATION_0066: &str = include_str!("../migrations/0066_phieu_xuat_tu_phieu_nhap.sql");
const MIGRATION_0067: &str = include_str!("../migrations/0067_hoan_thien.sql");
const MIGRATION_0068: &str = include_str!("../migrations/0068_khung_sua_loi.sql");
const MIGRATION_0069: &str = include_str!("../migrations/0069_cong_no_ngoai_te.sql");
const MIGRATION_0070: &str = include_str!("../migrations/0070_khe_uoc_ngoai_te.sql");
const MIGRATION_0071: &str = include_str!("../migrations/0071_hoa_don_dau_ky_ngoai_te.sql");
const MIGRATION_0072: &str = include_str!("../migrations/0072_lop_chan.sql");
const MIGRATION_0073: &str = include_str!("../migrations/0073_danh_gia_lai_ngoai_te.sql");

const MIGRATIONS: &[(i64, &str)] = &[
    (1, MIGRATION_0001),
    (2, MIGRATION_0002),
    (3, MIGRATION_0003),
    (4, MIGRATION_0004),
    (5, MIGRATION_0005),
    (6, MIGRATION_0006),
    (7, MIGRATION_0007),
    (8, MIGRATION_0008),
    (9, MIGRATION_0009),
    (10, MIGRATION_0010),
    (11, MIGRATION_0011),
    (12, MIGRATION_0012),
    (13, MIGRATION_0013),
    (14, MIGRATION_0014),
    (15, MIGRATION_0015),
    (16, MIGRATION_0016),
    (17, MIGRATION_0017),
    (18, MIGRATION_0018),
    (19, MIGRATION_0019),
    (20, MIGRATION_0020),
    (21, MIGRATION_0021),
    (22, MIGRATION_0022),
    (23, MIGRATION_0023),
    (24, MIGRATION_0024),
    (25, MIGRATION_0025),
    (26, MIGRATION_0026),
    (27, MIGRATION_0027),
    (28, MIGRATION_0028),
    (29, MIGRATION_0029),
    (30, MIGRATION_0030),
    (31, MIGRATION_0031),
    (32, MIGRATION_0032),
    (33, MIGRATION_0033),
    (34, MIGRATION_0034),
    (35, MIGRATION_0035),
    (36, MIGRATION_0036),
    (37, MIGRATION_0037),
    (38, MIGRATION_0038),
    (39, MIGRATION_0039),
    (40, MIGRATION_0040),
    (41, MIGRATION_0041),
    (42, MIGRATION_0042),
    (43, MIGRATION_0043),
    (44, MIGRATION_0044),
    (45, MIGRATION_0045),
    (46, MIGRATION_0046),
    (47, MIGRATION_0047),
    (48, MIGRATION_0048),
    (49, MIGRATION_0049),
    (50, MIGRATION_0050),
    (51, MIGRATION_0051),
    (52, MIGRATION_0052),
    (53, MIGRATION_0053),
    (54, MIGRATION_0054),
    (55, MIGRATION_0055),
    (56, MIGRATION_0056),
    (57, MIGRATION_0057),
    (58, MIGRATION_0058),
    (59, MIGRATION_0059),
    (60, MIGRATION_0060),
    (61, MIGRATION_0061),
    (62, MIGRATION_0062),
    (63, MIGRATION_0063),
    (64, MIGRATION_0064),
    (65, MIGRATION_0065),
    (66, MIGRATION_0066),
    (67, MIGRATION_0067),
    (68, MIGRATION_0068),
    (69, MIGRATION_0069),
    (70, MIGRATION_0070),
    (71, MIGRATION_0071),
    (72, MIGRATION_0072),
    (73, MIGRATION_0073),
];

fn unreadable() -> AppError {
    AppError::new(
        vab_app::ErrorKind::Invariant,
        "data_unreadable",
        "Không đọc được tệp dữ liệu. Nếu tệp được chép khi chương trình đang chạy, hãy chép cả tệp .vab-wal và .vab-shm cùng thư mục, hoặc đóng chương trình rồi chép lại; có thể dùng bản sao lưu trong thư mục backups.",
    )
}

async fn has_0065(pool: &SqlitePool) -> Result<bool, AppError> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM pragma_table_info('trade_line') WHERE name = 'unseen'",
    )
    .fetch_one(pool)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

pub(crate) fn db(e: sqlx::Error) -> AppError {
    if let Some(refused) = branch_guard::refused(&e) {
        return refused;
    }
    if let Some(refused) = posting::refused(&e) {
        return refused;
    }
    if is_busy(&e) {
        return AppError::busy();
    }
    AppError::internal(e)
}

fn is_busy(e: &sqlx::Error) -> bool {
    match e {
        sqlx::Error::PoolTimedOut => true,
        sqlx::Error::Database(d) => d
            .code()
            .and_then(|c| c.parse::<i64>().ok())
            .is_some_and(|c| c & 0xff == 5),
        _ => false,
    }
}

async fn revoke_lock_rights(c: &mut SqliteConnection) -> Result<(), AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT r.code, r.name FROM role r WHERE r.is_admin = 0 AND r.code <> 'KTT' AND EXISTS (SELECT 1 FROM role_grant g WHERE g.role_id = r.id AND g.function IN ('period_lock','period_unlock') AND g.actions <> 0) ORDER BY r.code",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (code, name) in &rows {
        let detail = format!(
            "Nâng cấp dữ liệu: thu quyền Khóa kỳ, Mở khóa kỳ của vai trò {name} ({code}). Chỉ Quản trị dữ liệu và Kế toán trưởng được khóa, mở khóa sổ."
        );
        audit::append(c, "system", "role_rights_revoked", code, &detail).await?;
    }
    sqlx::raw_sql(
        "UPDATE role SET version = version + 1 WHERE is_admin = 0 AND code <> 'KTT' AND id IN (SELECT role_id FROM role_grant WHERE function IN ('period_lock','period_unlock'));
         DELETE FROM role_grant WHERE function IN ('period_lock','period_unlock') AND role_id IN (SELECT id FROM role WHERE is_admin = 0 AND code <> 'KTT');",
    )
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn grant_fx_revaluation(c: &mut SqliteConnection) -> Result<(), AppError> {
    use vab_domain::permission::Action;
    let rows: Vec<(Vec<u8>, String, String, Option<i64>)> = sqlx::query_as(
        "SELECT r.id, r.code, r.name, g.actions FROM role r \
         LEFT JOIN role_grant g ON g.role_id = r.id AND g.function = 'period_closing' \
         WHERE r.is_admin = 0 ORDER BY r.code",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let draft = Action::USE | Action::CREATE | Action::EDIT | Action::DELETE | Action::PRINT;
    for (id, code, name, closing) in rows {
        let closing = closing.unwrap_or(0);
        let can_close = closing & i64::from(Action::CREATE.bits()) != 0;
        let actions = if can_close {
            closing
                | i64::from((Action::DELETE | Action::PRINT | Action::POST | Action::UNPOST).bits())
        } else if code == "KTTH" && closing == 0 {
            i64::from(draft.bits())
        } else {
            continue;
        };
        sqlx::query(
            "INSERT OR IGNORE INTO role_grant (role_id, function, actions) VALUES (?1, 'fx_revaluation', ?2)",
        )
        .bind(&id)
        .bind(actions)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE role SET version = version + 1 WHERE id = ?1")
            .bind(&id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
        let detail = if can_close {
            format!(
                "Nâng cấp dữ liệu: vai trò {name} ({code}) có quyền Đánh giá lại ngoại tệ, gồm Ghi sổ và Bỏ ghi (theo quyền Kết chuyển cuối kỳ đang có)."
            )
        } else {
            format!(
                "Nâng cấp dữ liệu: vai trò {name} ({code}) được lập phiếu Đánh giá lại ngoại tệ và xem số liệu thử; không được ghi sổ."
            )
        };
        audit::append(c, "system", "role_rights_granted", &code, &detail).await?;
    }
    Ok(())
}

#[derive(Clone)]
pub struct Db {
    writer: SqlitePool,
    readers: SqlitePool,
    path: PathBuf,
    scope: Option<BranchScope>,
    guard: Option<std::sync::Arc<branch_guard::Guard>>,
    whole: Option<(SqlitePool, SqlitePool)>,
    guards: branch_guard::Guards,
}

fn options(path: &Path, create: bool, read_only: bool) -> SqliteConnectOptions {
    let o = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(create)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Full);
    if read_only { o.read_only(true) } else { o }
}

impl Db {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn create_file(path: &Path) -> Result<Db, AppError> {
        if path.exists() {
            return Err(AppError::conflict("data_exists", "Dữ liệu này đã tồn tại."));
        }
        let writer = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options(path, true, false))
            .await
            .map_err(db)?;
        {
            let mut c = writer.acquire().await.map_err(db)?;
            for (_, script) in MIGRATIONS {
                sqlx::raw_sql(*script).execute(&mut *c).await.map_err(db)?;
            }
        }
        Self::finish_open(path, writer).await
    }

    #[doc(hidden)]
    pub async fn create_file_at_version(path: &Path, version: i64) -> Result<Db, AppError> {
        let writer = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options(path, true, false))
            .await
            .map_err(db)?;
        {
            let mut c = writer.acquire().await.map_err(db)?;
            for (v, script) in MIGRATIONS.iter().filter(|(v, _)| *v <= version) {
                let _ = v;
                sqlx::raw_sql(*script).execute(&mut *c).await.map_err(db)?;
            }
        }
        Self::finish_open(path, writer).await
    }

    pub async fn open_file(path: &Path) -> Result<Db, AppError> {
        if !path.exists() {
            return Err(AppError::not_found("tệp dữ liệu"));
        }
        let writer = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options(path, false, false))
            .await
            .map_err(|_| unreadable())?;
        let v: Option<(String,)> =
            sqlx::query_as("SELECT value FROM meta WHERE key = 'schema_version'")
                .fetch_optional(&writer)
                .await
                .map_err(|_| unreadable())?;
        let found: i64 = v.and_then(|(s,)| s.parse().ok()).unwrap_or(0);
        if found > SCHEMA_VERSION {
            return Err(AppError::new(
                vab_app::ErrorKind::Conflict,
                "schema_too_new",
                format!(
                    "Tệp dữ liệu được tạo bởi phiên bản VAB mới hơn (cấu trúc {found}, bản này hỗ trợ đến {SCHEMA_VERSION}). Hãy dùng bản VAB mới hơn."
                ),
            ));
        }
        let missing_65 = found == 66 && !has_0065(&writer).await?;
        if found < SCHEMA_VERSION || missing_65 {
            let code = path
                .file_stem()
                .map_or_else(|| "data".into(), |x| x.to_string_lossy().into_owned());
            let dir = backup::backups_dir(path.parent().unwrap_or(Path::new(".")));
            std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
            let stamp = backup::stamp_now();
            let mut dest = dir.join(format!("{code}-{stamp}-before-migrate-v{found}.vab"));
            let mut n = 1;
            while dest.exists() {
                n += 1;
                dest = dir.join(format!("{code}-{stamp}-before-migrate-v{found}-{n}.vab"));
            }
            {
                let mut c = writer.acquire().await.map_err(db)?;
                sqlx::query("VACUUM INTO ?1")
                    .bind(dest.to_string_lossy().into_owned())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            let mut c = writer.acquire().await.map_err(db)?;
            sqlx::query("BEGIN IMMEDIATE")
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if found < 72
                && let Err(e) = posting::ensure_all_balanced(&mut c).await
            {
                let _ = sqlx::query("ROLLBACK").execute(&mut *c).await;
                return Err(e);
            }
            for (v, script) in MIGRATIONS.iter().filter(|(v, _)| *v > found) {
                if let Err(e) = sqlx::raw_sql(*script).execute(&mut *c).await {
                    let _ = sqlx::query("ROLLBACK").execute(&mut *c).await;
                    return Err(AppError::internal(format!("migration {v}: {e}")));
                }
            }
            if missing_65 {
                if let Err(e) = sqlx::raw_sql(MIGRATION_0065).execute(&mut *c).await {
                    let _ = sqlx::query("ROLLBACK").execute(&mut *c).await;
                    return Err(AppError::internal(format!("migration 65 (bổ sung): {e}")));
                }
                sqlx::query("UPDATE meta SET value = ?1 WHERE key = 'schema_version'")
                    .bind(SCHEMA_VERSION.to_string())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            if found < 68
                && let Err(e) = revoke_lock_rights(&mut c).await
            {
                let _ = sqlx::query("ROLLBACK").execute(&mut *c).await;
                return Err(e);
            }
            if found < 73
                && let Err(e) = grant_fx_revaluation(&mut c).await
            {
                let _ = sqlx::query("ROLLBACK").execute(&mut *c).await;
                return Err(e);
            }
            sqlx::query("COMMIT").execute(&mut *c).await.map_err(db)?;
        }
        Self::finish_open(path, writer).await
    }

    pub async fn open_read_only(path: &Path) -> Result<Db, AppError> {
        if !path.exists() {
            return Err(AppError::not_found("tệp dữ liệu"));
        }
        let readers = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options(path, false, true))
            .await
            .map_err(|_| unreadable())?;
        let v: Option<(String,)> =
            sqlx::query_as("SELECT value FROM meta WHERE key = 'schema_version'")
                .fetch_optional(&readers)
                .await
                .map_err(|_| unreadable())?;
        let found: i64 = v.and_then(|(s,)| s.parse().ok()).unwrap_or(0);
        if found != SCHEMA_VERSION {
            return Err(AppError::conflict(
                "schema_needs_upgrade",
                format!(
                    "Tệp dữ liệu ở cấu trúc {found}, bản VAB này dùng cấu trúc {SCHEMA_VERSION}. Mở bằng VAB (bản đủ mới) để nâng cấp, chương trình sẽ sao lưu trước."
                ),
            ));
        }
        Ok(Db {
            writer: readers.clone(),
            readers,
            path: path.to_owned(),
            scope: None,
            guard: None,
            whole: None,
            guards: Default::default(),
        })
    }

    pub(crate) fn reader_pool(&self) -> &SqlitePool {
        &self.readers
    }

    async fn finish_open(path: &Path, writer: SqlitePool) -> Result<Db, AppError> {
        let readers = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options(path, false, true))
            .await
            .map_err(db)?;
        Ok(Db {
            writer,
            readers,
            path: path.to_owned(),
            scope: None,
            guard: None,
            whole: None,
            guards: Default::default(),
        })
    }

    pub async fn read(&self) -> Result<PoolConnection<Sqlite>, AppError> {
        self.readers.acquire().await.map_err(db)
    }

    pub async fn begin(&self) -> Result<WriteTx, AppError> {
        let turn = match &self.whole {
            Some((_, writer)) => Some(writer.acquire().await.map_err(db)?),
            None => None,
        };
        let mut conn = self.writer.acquire().await.map_err(db)?;
        pairs::begin(&mut conn).await?;
        cashctl::begin(&mut conn).await?;
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        Ok(WriteTx {
            conn: Some(conn),
            _turn: turn,
        })
    }

    pub async fn write_conn(&self) -> Result<PoolConnection<Sqlite>, AppError> {
        self.writer.acquire().await.map_err(db)
    }

    pub async fn backup_to(&self, dest: &Path) -> Result<(), AppError> {
        if dest.exists() {
            return Err(AppError::conflict("data_exists", "Tệp sao lưu đã tồn tại."));
        }
        let mut c = self.writer.acquire().await.map_err(db)?;
        sqlx::query("VACUUM INTO ?1")
            .bind(dest.to_string_lossy().into_owned())
            .execute(&mut *c)
            .await
            .map_err(db)?;
        Ok(())
    }

    pub async fn close(&self) {
        self.guards.close().await;
        self.readers.close().await;
        self.writer.close().await;
    }
}

pub struct WriteTx {
    conn: Option<PoolConnection<Sqlite>>,
    _turn: Option<PoolConnection<Sqlite>>,
}

impl WriteTx {
    pub(crate) fn c(&mut self) -> &mut SqliteConnection {
        self.conn.as_mut().expect("transaction already finished")
    }

    #[doc(hidden)]
    pub fn conn(&mut self) -> &mut SqliteConnection {
        self.c()
    }

    pub async fn commit(mut self) -> Result<(), AppError> {
        if pairs::previewing() {
            self.rollback().await;
            return Err(AppError::bad_request(
                "preview_unsupported",
                "Nghiệp vụ này chưa xem trước được.",
            ));
        }
        let mut conn = self.conn.take().expect("transaction already finished");
        if let Err(e) = cashctl::before_commit(&mut conn).await {
            if sqlx::query("ROLLBACK").execute(&mut *conn).await.is_err() {
                conn.close_on_drop();
            }
            return Err(e);
        }
        let stamped = match request_log::stamp(&mut conn).await {
            Ok(stamped) => stamped,
            Err(e) => {
                conn.close_on_drop();
                return Err(e);
            }
        };
        match sqlx::query("COMMIT").execute(&mut *conn).await {
            Ok(_) => {
                if stamped {
                    request_log::mark_recorded();
                }
                Ok(())
            }
            Err(e) => {
                conn.close_on_drop();
                Err(db(e))
            }
        }
    }

    pub async fn rollback(mut self) {
        if let Some(mut conn) = self.conn.take()
            && sqlx::query("ROLLBACK").execute(&mut *conn).await.is_err()
        {
            conn.close_on_drop();
        }
    }
}

impl Drop for WriteTx {
    fn drop(&mut self) {
        if let Some(mut conn) = self.conn.take() {
            conn.close_on_drop();
        }
    }
}

#[macro_export]
macro_rules! in_tx {
    ($db:expr, |$tx:ident| $body:expr) => {{
        let mut $tx = $db.begin().await?;
        let r: Result<_, vab_app::AppError> = async { $body }.await;
        match r {
            Ok(v) => match async {
                $crate::cashctl::before_commit($tx.conn()).await?;
                $crate::pairs::before_commit($tx.conn()).await
            }
            .await
            {
                Ok(true) => {
                    $tx.commit().await?;
                    Ok(v)
                }
                Ok(false) => {
                    $tx.rollback().await;
                    Ok(v)
                }
                Err(e) => {
                    $tx.rollback().await;
                    Err(e)
                }
            },
            Err(e) => {
                $tx.rollback().await;
                Err(e)
            }
        }
    }};
}
