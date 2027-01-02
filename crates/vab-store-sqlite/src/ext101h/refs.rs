use super::*;

pub(super) enum Act {
    Move {
        label: &'static str,
        count: &'static str,
        update: &'static str,
    },
    Block {
        find: &'static str,
        fix: &'static str,
    },
    #[allow(dead_code)]
    Keep(&'static str),
}

pub(super) struct Ref {
    #[allow(dead_code)]
    pub(super) columns: &'static [&'static str],
    pub(super) by_code: bool,
    pub(super) act: Act,
}

const fn id(columns: &'static [&'static str], act: Act) -> Ref {
    Ref {
        columns,
        by_code: false,
        act,
    }
}

const fn code(columns: &'static [&'static str], act: Act) -> Ref {
    Ref {
        columns,
        by_code: true,
        act,
    }
}

const POSTED: &str = "Chứng từ đã ghi giữ mã cũ; số dư chuyển bằng bút toán gộp.";
const FINISH_DRAFTS: &str = "Hãy ghi sổ hoặc xóa các chứng từ đó trước.";

pub(super) const OBJECT_REFS: &[Ref] = &[
    id(
        &["fx_reval_line.object_id", "fx_reval_skip.object_id"],
        Act::Keep(
            "phiếu đánh giá lại ngoại tệ giữ mã cũ như chứng từ đã ghi; số dư chuyển bằng bút toán gộp",
        ),
    ),
    id(
        &["fx_reval_exclusion.object_id"],
        Act::Move {
            label: "Phần không đánh giá lại ngoại tệ",
            count: "SELECT COUNT(*) FROM fx_reval_exclusion WHERE object_id = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE fx_reval_exclusion SET object_id = ?2 WHERE object_id = ?1",
        },
    ),
    id(
        &[
            "voucher.object_id",
            "voucher_line.debit_object",
            "voucher_line.credit_object",
        ],
        Act::Block {
            find: "SELECT DISTINCT 'chứng từ nháp ' || v.voucher_no FROM voucher v LEFT JOIN voucher_line l ON l.voucher_id = v.id \
                   WHERE v.status IN ('draft','submitted','approved') AND (v.object_id = ?1 OR l.debit_object = ?1 OR l.credit_object = ?1) \
                   AND ?2 IS NOT NULL ORDER BY 1 LIMIT 5",
            fix: FINISH_DRAFTS,
        },
    ),
    id(
        &["trade_doc.partner_id", "trade_doc.buyer_id"],
        Act::Block {
            find: "SELECT 'chứng từ nháp ' || v.voucher_no FROM voucher v JOIN trade_doc t ON t.voucher_id = v.id \
                   WHERE v.status IN ('draft','submitted','approved') AND (t.partner_id = ?1 OR t.buyer_id = ?1) AND ?2 IS NOT NULL \
                   ORDER BY 1 LIMIT 5",
            fix: FINISH_DRAFTS,
        },
    ),
    id(
        &["employee.object_id"],
        Act::Block {
            find: "SELECT 'hồ sơ nhân viên, mà mã giữ lại ' || o.code || ' cũng có hồ sơ nhân viên riêng' FROM accounting_object o \
                   WHERE o.id = ?2 AND EXISTS (SELECT 1 FROM employee WHERE object_id = ?1) AND EXISTS (SELECT 1 FROM employee WHERE object_id = ?2)",
            fix: "Hai hồ sơ có bảng lương riêng nên không nhập làm một được: hãy xóa hồ sơ chưa có bảng lương trước, hoặc không gộp hai mã này.",
        },
    ),
    id(
        &["employee.object_id"],
        Act::Move {
            label: "Hồ sơ nhân viên",
            count: "SELECT COUNT(*) FROM employee WHERE object_id = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE employee SET object_id = ?2 WHERE object_id = ?1",
        },
    ),
    id(
        &["order_doc.partner_id"],
        Act::Move {
            label: "Báo giá, đơn hàng đang mở",
            count: "SELECT COUNT(*) FROM order_doc WHERE partner_id = ?1 AND ?2 IS NOT NULL AND status IN ('draft','confirmed')",
            update: "UPDATE order_doc SET partner_id = ?2 WHERE partner_id = ?1 AND status IN ('draft','confirmed')",
        },
    ),
    id(
        &["stock_doc.object_id"],
        Act::Move {
            label: "Phiếu kho nháp hoặc chưa tính giá",
            count: "SELECT COUNT(*) FROM stock_doc WHERE object_id = ?1 AND ?2 IS NOT NULL AND (status = 'draft' \
                    OR EXISTS (SELECT 1 FROM stock_move m WHERE m.doc_id = stock_doc.id AND m.amount IS NULL))",
            update: "UPDATE stock_doc SET object_id = ?2, input = json_set(input, '$.object_code', (SELECT code FROM accounting_object WHERE id = ?2)) \
                     WHERE object_id = ?1 AND (status = 'draft' \
                     OR EXISTS (SELECT 1 FROM stock_move m WHERE m.doc_id = stock_doc.id AND m.amount IS NULL))",
        },
    ),
    id(
        &["bank_rule.object_id"],
        Act::Move {
            label: "Quy tắc hạch toán sao kê",
            count: "SELECT COUNT(*) FROM bank_rule WHERE object_id = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE bank_rule SET object_id = ?2 WHERE object_id = ?1",
        },
    ),
    id(
        &["custody_doc.partner_id"],
        Act::Move {
            label: "Phiếu hàng giữ hộ, gia công, bán hộ",
            count: "SELECT COUNT(*) FROM custody_doc WHERE partner_id = ?1 AND ?2 IS NOT NULL AND status <> 'cancelled'",
            update: "UPDATE custody_doc SET partner_id = ?2 WHERE partner_id = ?1 AND status <> 'cancelled'",
        },
    ),
    code(
        &["loan_contract.lender_code"],
        Act::Move {
            label: "Khế ước vay, cho vay",
            count: "SELECT COUNT(*) FROM loan_contract WHERE lender_code = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE loan_contract SET lender_code = ?2, version = version + 1 WHERE lender_code = ?1",
        },
    ),
    code(
        &["contract_info.partner_code"],
        Act::Move {
            label: "Hợp đồng mua, bán",
            count: "SELECT COUNT(*) FROM contract_info WHERE partner_code = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE contract_info SET partner_code = ?2 WHERE partner_code = ?1",
        },
    ),
    code(
        &["deferred_revenue.object_code"],
        Act::Move {
            label: "Doanh thu chưa thực hiện",
            count: "SELECT COUNT(*) FROM deferred_revenue WHERE object_code = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE deferred_revenue SET object_code = ?2, version = version + 1 WHERE object_code = ?1",
        },
    ),
    code(
        &["assembly.extra_object"],
        Act::Move {
            label: "Phiếu lắp ráp, tháo dỡ đang mở",
            count: "SELECT COUNT(*) FROM assembly WHERE extra_object = ?1 AND ?2 IS NOT NULL AND status = 'open'",
            update: "UPDATE assembly SET extra_object = ?2 WHERE extra_object = ?1 AND status = 'open'",
        },
    ),
    id(
        &[
            "ledger_line.object_id",
            "object_balance.object_id",
            "voucher.object_id",
            "voucher_line.debit_object",
            "voucher_line.credit_object",
            "trade_doc.partner_id",
            "trade_doc.buyer_id",
            "trade_adjust_doc.partner_id",
            "invoice_receipt.partner_id",
            "purchase_cost.partner_id",
        ],
        Act::Keep(POSTED),
    ),
    code(&["asset_increase.object_code"], Act::Keep(POSTED)),
    id(
        &["object_role.object_id"],
        Act::Keep("Vai trò được cộng sang mã giữ lại ở bước đầu của lần gộp."),
    ),
    code(
        &["opening_invoice.object_code", "debt_offset.object_code"],
        Act::Keep(
            "Gắn với bút toán số dư đầu kỳ, chứng từ của mã cũ; phần còn nợ chuyển bằng bút toán gộp.",
        ),
    ),
];

pub(super) const ITEM_REFS: &[Ref] = &[
    id(
        &["order_line.item_id"],
        Act::Block {
            find: "SELECT DISTINCT 'đơn hàng ' || o.doc_no || ' đã giao, nhận một phần' FROM order_doc o JOIN order_line l ON l.order_id = o.id \
                   JOIN order_link k ON k.order_id = o.id JOIN voucher v ON v.id = k.voucher_id AND v.status = 'posted' AND v.reversed_by IS NULL \
                   JOIN stock_move m ON m.voucher_id = v.id AND m.item_id = ?1 \
                   WHERE l.item_id = ?1 AND ?2 IS NOT NULL AND o.status IN ('draft','confirmed') ORDER BY 1 LIMIT 5",
            fix: "Số đã giao, nhận tính theo mã cũ: hãy giao, nhận nốt hoặc đóng các đơn đó, phần còn lại lập đơn mới theo mã giữ lại.",
        },
    ),
    id(
        &["order_line.item_id"],
        Act::Move {
            label: "Dòng báo giá, đơn hàng đang mở",
            count: "SELECT COUNT(*) FROM order_line WHERE item_id = ?1 AND ?2 IS NOT NULL \
                    AND order_id IN (SELECT id FROM order_doc WHERE status IN ('draft','confirmed'))",
            update: "UPDATE order_line SET item_id = ?2 WHERE item_id = ?1 \
                     AND order_id IN (SELECT id FROM order_doc WHERE status IN ('draft','confirmed'))",
        },
    ),
    id(
        &["assembly_line.item_id"],
        Act::Block {
            find: "SELECT DISTINCT 'phiếu lắp ráp, tháo dỡ đang mở ' || a.doc_no || ' (có cả hai mã)' FROM assembly a \
                   JOIN assembly_line x ON x.assembly_id = a.id AND x.item_id = ?1 AND x.role = 'output' \
                   JOIN assembly_line y ON y.assembly_id = a.id AND y.item_id = ?2 WHERE a.status = 'open' ORDER BY 1 LIMIT 5",
            fix: "Hãy hoàn tất hoặc hủy phiếu đó trước.",
        },
    ),
    id(
        &["assembly_line.item_id"],
        Act::Move {
            label: "Thành phẩm chờ nhập của phiếu lắp ráp, tháo dỡ",
            count: "SELECT COUNT(*) FROM assembly_line WHERE item_id = ?1 AND ?2 IS NOT NULL AND role = 'output' AND move_id IS NULL \
                    AND assembly_id IN (SELECT id FROM assembly WHERE status = 'open')",
            update: "UPDATE assembly_line SET item_id = ?2 WHERE item_id = ?1 AND role = 'output' AND move_id IS NULL \
                     AND assembly_id IN (SELECT id FROM assembly WHERE status = 'open')",
        },
    ),
    id(
        &["stock_count_line.item_id"],
        Act::Block {
            find: "SELECT DISTINCT 'biên bản kiểm kê nháp ' || k.doc_no FROM stock_count k JOIN stock_count_line l ON l.count_id = k.id \
                   WHERE k.status = 'draft' AND l.item_id = ?1 AND ?2 IS NOT NULL ORDER BY 1 LIMIT 5",
            fix: "Hãy xử lý hoặc hủy biên bản đó trước.",
        },
    ),
    code(
        &[],
        Act::Block {
            find: "SELECT DISTINCT 'phiếu kho nháp ' || d.doc_no FROM stock_doc d, json_each(d.input, '$.lines') l \
                   WHERE d.status = 'draft' AND json_extract(l.value, '$.item') = ?1 AND ?2 IS NOT NULL ORDER BY 1 LIMIT 5",
            fix: "Hãy ghi sổ kho hoặc hủy phiếu nháp đó trước.",
        },
    ),
    code(
        &["trade_line.item_code"],
        Act::Block {
            find: "SELECT DISTINCT 'chứng từ mua bán nháp ' || v.voucher_no FROM trade_line t JOIN voucher v ON v.id = t.voucher_id \
                   WHERE v.status IN ('draft','submitted','approved') AND t.item_code = ?1 AND ?2 IS NOT NULL ORDER BY 1 LIMIT 5",
            fix: FINISH_DRAFTS,
        },
    ),
    code(
        &["production_order_line.item_code"],
        Act::Block {
            find: "SELECT DISTINCT 'lệnh sản xuất ' || d.code || ' (có cả hai mã)' FROM production_order o JOIN dimension_value d ON d.id = o.dim_id \
                   JOIN production_order_line x ON x.order_id = o.id AND x.item_code = ?1 \
                   JOIN production_order_line y ON y.order_id = o.id AND y.item_code = ?2 WHERE o.status = 'open' ORDER BY 1 LIMIT 5",
            fix: "Hãy sửa lệnh đó còn một mã trước.",
        },
    ),
    code(
        &["production_order_line.item_code"],
        Act::Move {
            label: "Dòng lệnh sản xuất đang mở",
            count: "SELECT COUNT(*) FROM production_order_line WHERE item_code = ?1 AND ?2 IS NOT NULL \
                    AND order_id IN (SELECT id FROM production_order WHERE status = 'open')",
            update: "UPDATE production_order_line SET item_code = ?2 WHERE item_code = ?1 \
                     AND order_id IN (SELECT id FROM production_order WHERE status = 'open')",
        },
    ),
    code(
        &["einv_item_map.item_code"],
        Act::Move {
            label: "Bảng ghép mã hóa đơn điện tử",
            count: "SELECT COUNT(*) FROM einv_item_map WHERE item_code = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE einv_item_map SET item_code = ?2 WHERE item_code = ?1",
        },
    ),
    code(
        &["stage_step.item"],
        Act::Move {
            label: "Bước của quy trình công đoạn",
            count: "SELECT COUNT(*) FROM stage_step WHERE item = ?1 AND ?2 IS NOT NULL",
            update: "UPDATE stage_step SET item = ?2 WHERE item = ?1",
        },
    ),
    code(
        &["custody_line.item"],
        Act::Move {
            label: "Dòng hàng giữ hộ, gia công, bán hộ",
            count: "SELECT COUNT(*) FROM custody_line WHERE item = ?1 AND ?2 IS NOT NULL \
                    AND doc_id IN (SELECT id FROM custody_doc WHERE status <> 'cancelled')",
            update: "UPDATE custody_line SET item = ?2 WHERE item = ?1 \
                     AND doc_id IN (SELECT id FROM custody_doc WHERE status <> 'cancelled')",
        },
    ),
    id(
        &["item_norm.product_id", "item_norm.component_id"],
        Act::Keep("Chuyển ở `move_norms`, vì hai mã có thể cùng nằm trong một định mức."),
    ),
    id(
        &[
            "stock_move.item_id",
            "stocktake.item_id",
            "stock_provision_line.item_id",
            "stock_doc_line_source.item_id",
        ],
        Act::Keep("Lịch sử sổ kho giữ mã cũ; số tồn chuyển bằng phiếu chuyển."),
    ),
    code(
        &["stage_run_step.item"],
        Act::Keep("Lần tính giá thành đã ghi giữ mã cũ."),
    ),
    code(
        &["dim_budget.item_code"],
        Act::Keep("Mã khoản mục chi phí, không phải mã mặt hàng."),
    ),
];

pub(super) async fn ensure_free(
    c: &mut SqliteConnection,
    refs: &[Ref],
    from: (&[u8], &str),
    into: (&[u8], &str),
) -> Result<(), AppError> {
    let mut found: Vec<String> = Vec::new();
    let mut fixes: Vec<&str> = Vec::new();
    for r in refs {
        let Act::Block { find, fix } = &r.act else {
            continue;
        };
        let q = sqlx::query_scalar(*find);
        let hits: Vec<String> = if r.by_code {
            q.bind(from.1).bind(into.1).fetch_all(&mut *c).await
        } else {
            q.bind(from.0).bind(into.0).fetch_all(&mut *c).await
        }
        .map_err(db)?;
        for h in hits {
            if !found.contains(&h) {
                found.push(h);
                if !fixes.contains(fix) {
                    fixes.push(fix);
                }
            }
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    Err(AppError::conflict(
        "merge_still_referenced",
        format!(
            "Chưa gộp được: {} còn ở {}. {}",
            from.1,
            found.join(", "),
            fixes.join(" ")
        ),
    ))
}

pub(super) async fn move_all(
    c: &mut SqliteConnection,
    refs: &[Ref],
    from: (&[u8], &str),
    into: (&[u8], &str),
) -> Result<Vec<MergeRef>, AppError> {
    let mut out = Vec::new();
    for r in refs {
        let Act::Move {
            label,
            count,
            update,
        } = &r.act
        else {
            continue;
        };
        let q = sqlx::query_scalar::<_, i64>(*count);
        let n = if r.by_code {
            q.bind(from.1).bind(into.1).fetch_one(&mut *c).await
        } else {
            q.bind(from.0).bind(into.0).fetch_one(&mut *c).await
        }
        .map_err(db)?;
        if n == 0 {
            continue;
        }
        let q = sqlx::query(*update);
        if r.by_code {
            q.bind(from.1).bind(into.1).execute(&mut *c).await
        } else {
            q.bind(from.0).bind(into.0).execute(&mut *c).await
        }
        .map_err(db)?;
        out.push(MergeRef {
            label: (*label).to_owned(),
            count: n,
        });
    }
    Ok(out)
}

pub(super) async fn move_recurring(
    c: &mut SqliteConnection,
    from: &[u8],
    into: &[u8],
) -> Result<Option<MergeRef>, AppError> {
    let (old, new) = (uuid_of(from)?.to_string(), uuid_of(into)?.to_string());
    let r = sqlx::query(
        "UPDATE recurring_voucher SET template = REPLACE(template, ?1, ?2) WHERE INSTR(template, ?1) > 0",
    )
    .bind(old)
    .bind(new)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok((r.rows_affected() > 0).then(|| MergeRef {
        label: "Mẫu chứng từ định kỳ".into(),
        count: r.rows_affected() as i64,
    }))
}

pub(super) async fn move_norms(
    c: &mut SqliteConnection,
    from: (&[u8], &str),
    into: (&[u8], &str),
) -> Result<Option<MergeRef>, AppError> {
    let crossed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM item_norm WHERE (product_id = ?1 AND component_id = ?2) OR (product_id = ?2 AND component_id = ?1)",
    )
    .bind(from.0)
    .bind(into.0)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if crossed > 0 {
        return Err(AppError::conflict(
            "merge_still_referenced",
            format!(
                "Chưa gộp được: định mức đang dùng mã này để làm ra mã kia ({} và {}). Hãy sửa định mức đó trước.",
                from.1, into.1
            ),
        ));
    }
    let mut moved = 0;
    let used: Vec<(Vec<u8>, String)> =
        sqlx::query_as("SELECT product_id, qty FROM item_norm WHERE component_id = ?1")
            .bind(from.0)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let parse = |s: &str| s.parse::<Decimal>().map_err(AppError::internal);
    for (product, qty) in used {
        let both: Option<String> = sqlx::query_scalar(
            "SELECT qty FROM item_norm WHERE product_id = ?1 AND component_id = ?2",
        )
        .bind(&product)
        .bind(into.0)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        if let Some(have) = both {
            let sum = parse(&have)? + parse(&qty)?;
            sqlx::query(
                "UPDATE item_norm SET qty = ?3 WHERE product_id = ?1 AND component_id = ?2",
            )
            .bind(&product)
            .bind(into.0)
            .bind(sum.normalize().to_string())
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("DELETE FROM item_norm WHERE product_id = ?1 AND component_id = ?2")
                .bind(&product)
                .bind(from.0)
                .execute(&mut *c)
                .await
                .map_err(db)?;
        } else {
            sqlx::query("UPDATE item_norm SET component_id = ?3 WHERE product_id = ?1 AND component_id = ?2")
                .bind(&product)
                .bind(from.0)
                .bind(into.0)
                .execute(&mut *c)
                .await
                .map_err(db)?;
        }
        moved += 1;
    }
    let r = sqlx::query(
        "UPDATE item_norm SET product_id = ?2 WHERE product_id = ?1 AND NOT EXISTS (SELECT 1 FROM item_norm k WHERE k.product_id = ?2)",
    )
    .bind(from.0)
    .bind(into.0)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    moved += r.rows_affected() as i64;
    Ok((moved > 0).then(|| MergeRef {
        label: "Định mức nguyên vật liệu".into(),
        count: moved,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn schema() -> SqliteConnection {
        use sqlx::Connection;
        let mut c = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for (_, script) in crate::MIGRATIONS {
            sqlx::raw_sql(*script).execute(&mut c).await.unwrap();
        }
        c
    }

    fn known(refs: &[Ref], column: &str) -> bool {
        refs.iter().any(|r| r.columns.contains(&column))
    }

    #[tokio::test]
    async fn rep_003_every_reference_column_has_a_decision() {
        let mut c = schema().await;
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx%'",
        )
        .fetch_all(&mut c)
        .await
        .unwrap();
        assert!(tables.len() > 100, "đọc được cấu trúc");
        let mut missing = Vec::new();
        for t in &tables {
            let cols: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?1)")
                .bind(t)
                .fetch_all(&mut c)
                .await
                .unwrap();
            let fks: Vec<(String, String)> =
                sqlx::query_as("SELECT \"from\", \"table\" FROM pragma_foreign_key_list(?1)")
                    .bind(t)
                    .fetch_all(&mut c)
                    .await
                    .unwrap();
            for col in cols {
                let to = |x: &str| fks.iter().any(|(f, k)| *f == col && k == x);
                let free = !fks.iter().any(|(f, _)| *f == col);
                let names = |list: &[&str]| free && list.contains(&col.as_str());
                let name = format!("{t}.{col}");
                if (to("accounting_object")
                    || names(&[
                        "object_id",
                        "partner_id",
                        "object_code",
                        "partner_code",
                        "lender_code",
                        "extra_object",
                    ]))
                    && !known(OBJECT_REFS, &name)
                {
                    missing.push(format!("đối tượng: {name}"));
                }
                if (to("stock_item") || names(&["item_id", "item_code", "item"]))
                    && !known(ITEM_REFS, &name)
                {
                    missing.push(format!("mặt hàng: {name}"));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[tokio::test]
    async fn rep_003_every_statement_fits_the_schema() {
        let mut c = schema().await;
        for refs in [OBJECT_REFS, ITEM_REFS] {
            ensure_free(&mut c, refs, (&[1; 16], "A"), (&[2; 16], "B"))
                .await
                .unwrap();
            for r in refs {
                if let Act::Move { count, update, .. } = &r.act {
                    for sql in [count, update] {
                        sqlx::query(*sql)
                            .bind("A")
                            .bind("B")
                            .execute(&mut c)
                            .await
                            .unwrap_or_else(|e| panic!("{sql}: {e}"));
                    }
                }
            }
        }
    }
}
