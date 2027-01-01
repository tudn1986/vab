macro_rules! mine {
    ($b:expr) => {
        concat!(
            "EXISTS (SELECT 1 FROM temp.vab_mine gm WHERE gm.id IS ",
            $b,
            ")"
        )
    };
}

macro_rules! seen {
    ($v:expr) => {
        concat!(
            "EXISTS (SELECT 1 FROM main.voucher gv WHERE gv.id = ",
            $v,
            " AND ",
            mine!("gv.branch_id"),
            ")"
        )
    };
}

macro_rules! foreign {
    ($v:expr) => {
        concat!(
            "EXISTS (SELECT 1 FROM main.voucher gv WHERE gv.id = ",
            $v,
            " AND NOT ",
            mine!("gv.branch_id"),
            ")"
        )
    };
}

macro_rules! entry {
    ($on:expr, $not:expr) => {
        concat!(
            "EXISTS (SELECT 1 FROM main.ledger_entry ge LEFT JOIN main.voucher gv ON gv.id = ge.voucher_id WHERE ",
            $on,
            " AND ",
            $not,
            mine!("gv.branch_id"),
            ")"
        )
    };
}

macro_rules! maker {
    ($r:literal) => {
        mine!(concat!(
            "(SELECT ub.branch_id FROM main.user_branch ub WHERE ub.user_id = ",
            $r,
            ".created_by)"
        ))
    };
}

macro_rules! maker_name {
    ($r:literal) => {
        mine!(concat!(
            "(SELECT ub.branch_id FROM main.user_branch ub JOIN main.app_user gu ON gu.id = ub.user_id WHERE gu.username = ",
            $r,
            ".created_by)"
        ))
    };
}

pub(crate) struct Rule {
    pub table: &'static str,
    pub(super) see: Option<&'static str>,
    pub(super) old: Option<&'static str>,
    pub(super) new: Option<&'static str>,
}

macro_rules! part {
    ($t:literal, $c:literal) => {
        Rule {
            table: $t,
            see: Some(seen!(concat!("t.", $c))),
            old: Some(foreign!(concat!("OLD.", $c))),
            new: Some(foreign!(concat!("NEW.", $c))),
        }
    };
}

macro_rules! doc {
    ($t:literal, $c:literal) => {
        Rule {
            table: $t,
            see: Some(concat!(
                "(t.",
                $c,
                " IS NULL OR ",
                seen!(concat!("t.", $c)),
                ")"
            )),
            old: Some(foreign!(concat!("OLD.", $c))),
            new: Some(foreign!(concat!("NEW.", $c))),
        }
    };
}

macro_rules! draft {
    ($t:literal, $c:literal, $by:ident) => {
        Rule {
            table: $t,
            see: Some(concat!(
                "CASE WHEN t.",
                $c,
                " IS NULL THEN ",
                $by!("t"),
                " ELSE ",
                seen!(concat!("t.", $c)),
                " END"
            )),
            old: Some(concat!(
                "CASE WHEN OLD.",
                $c,
                " IS NULL THEN NOT ",
                $by!("OLD"),
                " ELSE ",
                foreign!(concat!("OLD.", $c)),
                " END"
            )),
            new: Some(concat!(
                "CASE WHEN NEW.",
                $c,
                " IS NULL THEN NOT ",
                $by!("NEW"),
                " ELSE ",
                foreign!(concat!("NEW.", $c)),
                " END"
            )),
        }
    };
}

macro_rules! row_of {
    ($t:literal, $c:literal, $p:literal, $v:literal) => {
        Rule {
            table: $t,
            see: Some(concat!(
                "NOT EXISTS (SELECT 1 FROM main.",
                $p,
                " gp WHERE gp.id = t.",
                $c,
                " AND ",
                foreign!(concat!("gp.", $v)),
                ")"
            )),
            old: Some(concat!(
                "EXISTS (SELECT 1 FROM main.",
                $p,
                " gp WHERE gp.id = OLD.",
                $c,
                " AND ",
                foreign!(concat!("gp.", $v)),
                ")"
            )),
            new: Some(concat!(
                "EXISTS (SELECT 1 FROM main.",
                $p,
                " gp WHERE gp.id = NEW.",
                $c,
                " AND ",
                foreign!(concat!("gp.", $v)),
                ")"
            )),
        }
    };
}

macro_rules! row_of_draft {
    ($t:literal, $c:literal, $p:literal, $v:literal, $by:ident) => {
        Rule {
            table: $t,
            see: Some(concat!(
                "EXISTS (SELECT 1 FROM main.",
                $p,
                " gp WHERE gp.id = t.",
                $c,
                " AND CASE WHEN gp.",
                $v,
                " IS NULL THEN ",
                $by!("gp"),
                " ELSE ",
                seen!(concat!("gp.", $v)),
                " END)"
            )),
            old: Some(concat!(
                "EXISTS (SELECT 1 FROM main.",
                $p,
                " gp WHERE gp.id = OLD.",
                $c,
                " AND CASE WHEN gp.",
                $v,
                " IS NULL THEN NOT ",
                $by!("gp"),
                " ELSE ",
                foreign!(concat!("gp.", $v)),
                " END)"
            )),
            new: Some(concat!(
                "EXISTS (SELECT 1 FROM main.",
                $p,
                " gp WHERE gp.id = NEW.",
                $c,
                " AND CASE WHEN gp.",
                $v,
                " IS NULL THEN NOT ",
                $by!("gp"),
                " ELSE ",
                foreign!(concat!("gp.", $v)),
                " END)"
            )),
        }
    };
}

macro_rules! link {
    ($t:literal, $c:literal) => {
        Rule {
            table: $t,
            see: None,
            old: Some(foreign!(concat!("OLD.", $c))),
            new: Some(foreign!(concat!("NEW.", $c))),
        }
    };
}

macro_rules! of_entry {
    ($t:literal, $k:literal, $c:literal) => {
        Rule {
            table: $t,
            see: Some(entry!(concat!("ge.", $k, " = t.", $c), "")),
            old: Some(entry!(concat!("ge.", $k, " = OLD.", $c), "NOT ")),
            new: Some(entry!(concat!("ge.", $k, " = NEW.", $c), "NOT ")),
        }
    };
}

macro_rules! offset_foreign {
    ($r:literal) => {
        concat!(
            "(",
            offset_side!($r, ".raise_ref"),
            " OR ",
            offset_side!($r, ".settle_ref"),
            ")"
        )
    };
}
macro_rules! offset_side {
    ($r:literal, $c:literal) => {
        concat!(
            "(",
            $r,
            $c,
            " LIKE 'e:%' AND ",
            entry!(
                concat!("ge.id = unhex(substr(", $r, $c, ", 3, 32))"),
                "NOT "
            ),
            ")"
        )
    };
}

pub(crate) const RULES: &[Rule] = &[
    Rule {
        table: "voucher",
        see: Some(mine!("t.branch_id")),
        old: Some(concat!(
            "NOT ",
            mine!("OLD.branch_id"),
            " AND NOT (OLD.branch_id IS NULL AND NEW.branch_id IS NOT NULL)"
        )),
        new: Some(concat!("NOT ", mine!("NEW.branch_id"))),
    },
    Rule {
        table: "ledger_entry",
        see: Some(mine!(
            "(SELECT gv.branch_id FROM main.voucher gv WHERE gv.id = t.voucher_id)"
        )),
        old: Some(concat!(
            "NOT ",
            mine!("(SELECT gv.branch_id FROM main.voucher gv WHERE gv.id = OLD.voucher_id)")
        )),
        new: Some(concat!(
            "NOT ",
            mine!("(SELECT gv.branch_id FROM main.voucher gv WHERE gv.id = NEW.voucher_id)")
        )),
    },
    Rule {
        see: None,
        ..of_entry!("ledger_line", "id", "entry_id")
    },
    of_entry!("fx_issue_pick", "id", "entry_id"),
    of_entry!("bank_match_book", "entry_no", "entry_no"),
    part!("voucher_line", "voucher_id"),
    part!("voucher_cash_item", "voucher_id"),
    part!("voucher_due", "voucher_id"),
    part!("voucher_flag", "voucher_id"),
    part!("voucher_snapshot", "voucher_id"),
    part!("invoice_line", "voucher_id"),
    part!("invoice_receipt", "voucher_id"),
    part!("invoice_receipt_line", "voucher_id"),
    part!("trade_doc", "voucher_id"),
    part!("trade_input", "voucher_id"),
    part!("trade_line", "voucher_id"),
    part!("trade_adjust_doc", "voucher_id"),
    part!("trade_adjust_tax", "voucher_id"),
    part!("purchase_cost", "voucher_id"),
    part!("purchase_cost_alloc", "voucher_id"),
    part!("transit_arrival", "voucher_id"),
    part!("transit_arrival_line", "voucher_id"),
    part!("salary_advance_doc", "voucher_id"),
    part!("order_link", "voucher_id"),
    part!("loan_voucher", "voucher_id"),
    part!("loan_interest", "voucher_id"),
    part!("recurring_run", "voucher_id"),
    part!("advance_settlement", "voucher_id"),
    part!("payroll_payment", "voucher_id"),
    part!("retro_adjustment", "voucher_id"),
    part!("vat_offset", "voucher_id"),
    row_of!(
        "advance_settlement_item",
        "settlement_id",
        "advance_settlement",
        "voucher_id"
    ),
    row_of!(
        "payroll_payment_line",
        "payment_id",
        "payroll_payment",
        "voucher_id"
    ),
    doc!("ai_draft", "voucher_id"),
    doc!("cit_run", "voucher_id"),
    doc!("jobcost_run", "voucher_id"),
    doc!("overhead_run", "voucher_id"),
    doc!("prodcost_run", "voucher_id"),
    doc!("stage_run", "voucher_id"),
    row_of!("jobcost_line", "run_id", "jobcost_run", "voucher_id"),
    row_of!("jobcost_output", "run_id", "jobcost_run", "voucher_id"),
    row_of!("overhead_source", "run_id", "overhead_run", "voucher_id"),
    row_of!("overhead_target", "run_id", "overhead_run", "voucher_id"),
    row_of!("prodcost_line", "run_id", "prodcost_run", "voucher_id"),
    row_of!("prodcost_output", "run_id", "prodcost_run", "voucher_id"),
    row_of!("stage_run_cost", "run_id", "stage_run", "voucher_id"),
    row_of!("stage_run_line", "run_id", "stage_run", "voucher_id"),
    row_of!("stage_run_step", "run_id", "stage_run", "voucher_id"),
    row_of!("cit_loss_use", "run_id", "cit_run", "voucher_id"),
    doc!("stock_provision", "voucher_id"),
    row_of!(
        "stock_provision_line",
        "provision_id",
        "stock_provision",
        "voucher_id"
    ),
    doc!("stock_count_resolution", "voucher_id"),
    draft!("payroll_run", "voucher_id", maker_name),
    row_of_draft!(
        "payroll_line",
        "run_id",
        "payroll_run",
        "voucher_id",
        maker_name
    ),
    row_of_draft!(
        "payroll_deduction",
        "run_id",
        "payroll_run",
        "voucher_id",
        maker_name
    ),
    draft!("cash_count", "voucher_id", maker_name),
    row_of_draft!(
        "cash_count_denom",
        "count_id",
        "cash_count",
        "voucher_id",
        maker_name
    ),
    draft!("assembly", "completion_voucher_id", maker_name),
    row_of_draft!(
        "assembly_line",
        "assembly_id",
        "assembly",
        "completion_voucher_id",
        maker_name
    ),
    draft!("stock_doc", "voucher_id", maker),
    row_of_draft!(
        "stock_doc_line_source",
        "doc_id",
        "stock_doc",
        "voucher_id",
        maker
    ),
    row_of_draft!(
        "stock_transit_line",
        "doc_id",
        "stock_doc",
        "voucher_id",
        maker
    ),
    draft!("stock_move", "voucher_id", maker),
    link!("asset", "disposal_voucher_id"),
    link!("asset_run", "voucher_id"),
    link!("asset_disposal_doc", "voucher_id"),
    link!("asset_disposal_voucher", "voucher_id"),
    link!("asset_increase", "voucher_id"),
    link!("asset_revalue", "voucher_id"),
    link!("asset_upgrade", "voucher_id"),
    link!("deferred_revenue_run", "voucher_id"),
    Rule {
        table: "debt_offset",
        see: Some(concat!("NOT ", offset_foreign!("t"))),
        old: Some(offset_foreign!("OLD")),
        new: Some(offset_foreign!("NEW")),
    },
    Rule {
        table: "opening_invoice",
        see: Some(mine!("NULL")),
        old: Some(concat!("NOT ", mine!("NULL"))),
        new: Some(concat!("NOT ", mine!("NULL"))),
    },
    Rule {
        table: "statement_run",
        see: Some(concat!(
            "CASE WHEN json_extract(t.params_json, '$.branches') IS NOT NULL THEN NOT EXISTS (SELECT 1 FROM \
               json_each(t.params_json, '$.branches') j WHERE NOT EXISTS (SELECT 1 FROM main.branch gb \
                 WHERE gb.code = j.value AND ",
            mine!("gb.id"),
            ")) \
             ELSE EXISTS (SELECT 1 FROM main.branch gb WHERE gb.code = json_extract(t.params_json, '$.branch') COLLATE NOCASE \
               AND ",
            mine!("gb.id"),
            " AND (json_extract(t.params_json, '$.branch_only') = 1 \
                 OR NOT EXISTS (SELECT 1 FROM main.branch gk WHERE gk.parent_id = gb.id))) END"
        )),
        old: None,
        new: None,
    },
];
