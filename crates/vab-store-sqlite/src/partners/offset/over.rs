use super::{Key, docs, label, share};
use crate::db;
use std::collections::{BTreeMap, HashMap};
use vab_app::AppError;
use vab_app::partners::DebtDoc;

pub(crate) async fn over_offset(c: &mut sqlx::SqliteConnection) -> Result<Vec<String>, AppError> {
    let accounts: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT account FROM debt_offset ORDER BY account")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let mut out = Vec::new();
    for account in accounts {
        let all: HashMap<Key, (bool, DebtDoc)> = docs(c, &account, "", "9999-12-31", None)
            .await?
            .into_iter()
            .map(|(raise, d)| {
                (
                    (d.account.clone(), d.object_code.clone(), d.doc_ref.clone()),
                    (raise, d),
                )
            })
            .collect();
        let offs: Vec<(String, String, String, i64, Option<i64>)> = sqlx::query_as(
            "SELECT object_code, raise_ref, settle_ref, amount, fc_original FROM debt_offset WHERE account = ?1 ORDER BY id",
        )
        .bind(&account)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut used: BTreeMap<Key, (i64, i64)> = BTreeMap::new();
        for (object, raise_ref, settle_ref, amount, original) in offs {
            let rk = (account.clone(), object.clone(), raise_ref);
            let sk = (account.clone(), object, settle_ref);
            if !matches!(
                (all.get(&rk), all.get(&sk)),
                (Some((true, _)), Some((false, _)))
            ) {
                continue;
            }
            for k in [rk, sk] {
                let d = &all[&k].1;
                let fc = d.original.map_or(0, |total| {
                    original.unwrap_or_else(|| share(total, amount, d.amount))
                });
                let e = used.entry(k).or_default();
                e.0 += amount;
                e.1 += fc;
            }
        }
        for (k, (dong, fc)) in used {
            let d = &all[&k].1;
            let (taken, total, unit) = match (d.original, &d.currency) {
                (Some(total), Some(cur)) => {
                    (fc, total, format!(" (nguyên tệ {cur}, đơn vị nhỏ nhất)"))
                }
                _ => (dong, d.amount, " đồng".to_owned()),
            };
            if taken > total {
                out.push(format!(
                    "Đối trừ vượt chứng từ: {} trên TK {account}, đối tượng {}, đã đối trừ {taken}{unit}, chứng từ chỉ có {total}. Bỏ bớt dòng đối trừ ở mục Đối trừ chứng từ.",
                    label(d),
                    d.object_code
                ));
            }
        }
    }
    Ok(out)
}
