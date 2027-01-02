use serde_json::{Value, json};
use std::process::Command;

const DOMAIN_ALLOWED: &[&str] = &[
    "serde",
    "thiserror",
    "uuid",
    "time",
    "rust_decimal",
    "bitflags",
    "sha2",
    "hex",
];

fn deps<'a>(meta: &'a Value, name: &str) -> Vec<&'a str> {
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("package {name} not found"))["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["kind"].is_null())
        .map(|d| d["name"].as_str().unwrap())
        .collect()
}

fn deps_with_optional<'a>(meta: &'a Value, name: &str) -> Vec<(&'a str, bool)> {
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("package {name} not found"))["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["kind"].is_null())
        .map(|d| {
            (
                d["name"].as_str().unwrap(),
                d["optional"].as_bool().unwrap_or(false),
            )
        })
        .collect()
}

pub fn violations(meta: &Value) -> Vec<String> {
    let mut v = Vec::new();
    for (d, optional) in deps_with_optional(meta, "vab-domain") {
        if !(DOMAIN_ALLOWED.contains(&d) || (d == "utoipa" && optional)) {
            v.push(format!("vab-domain must not depend on {d}"));
        }
    }
    for pkg in ["vab-app", "vab-catalog"] {
        for d in deps(meta, pkg) {
            if ["sqlx", "axum", "tokio", "tower-http"].contains(&d) {
                v.push(format!("{pkg} must not depend on {d}"));
            }
        }
    }
    if deps(meta, "vab-api").contains(&"sqlx") {
        v.push("vab-api must not depend on sqlx".into());
    }
    for d in deps(meta, "vab-reports") {
        if ["sqlx", "vab-store-sqlite", "tokio", "axum"].contains(&d) {
            v.push(format!("vab-reports must not depend on {d}"));
        }
    }
    for p in meta["packages"].as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        let path = p["manifest_path"].as_str().unwrap().replace('\\', "/");
        if !name.starts_with("vab-") || path.contains("/apps/") {
            continue;
        }
        if deps(meta, name).contains(&"anyhow") {
            v.push(format!("{name}: anyhow is allowed in binaries only"));
        }
    }
    v
}

fn metadata() -> Value {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn the_workspace_follows_the_layering_rules() {
    let v = violations(&metadata());
    assert!(v.is_empty(), "layering violations: {v:#?}");
}

#[test]
fn utoipa_is_allowed_in_the_domain_only_as_an_optional_dependency() {
    let meta = metadata();
    let real = deps_with_optional(&meta, "vab-domain");
    assert!(
        real.contains(&("utoipa", true)),
        "vab-domain should carry utoipa as an optional dependency: {real:?}"
    );
    let mut meta = metadata();
    for p in meta["packages"].as_array_mut().unwrap() {
        if p["name"] == "vab-domain" {
            for d in p["dependencies"].as_array_mut().unwrap() {
                if d["name"] == "utoipa" {
                    d["optional"] = json!(false);
                }
            }
        }
    }
    let v = violations(&meta);
    assert!(
        v.iter()
            .any(|x| x.contains("vab-domain must not depend on utoipa")),
        "{v:?}"
    );
}

#[test]
fn adding_a_forbidden_dependency_turns_the_test_red() {
    let mut meta = metadata();
    for p in meta["packages"].as_array_mut().unwrap() {
        match p["name"].as_str().unwrap() {
            "vab-domain" => p["dependencies"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": "tokio", "kind": null })),
            "vab-app" => p["dependencies"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": "sqlx", "kind": null })),
            "vab-reports" => {
                let d = p["dependencies"].as_array_mut().unwrap();
                d.push(json!({ "name": "anyhow", "kind": null }));
                d.push(json!({ "name": "sqlx", "kind": null }));
            }
            _ => {}
        }
    }
    let v = violations(&meta);
    assert!(
        v.iter()
            .any(|x| x.contains("vab-domain must not depend on tokio")),
        "{v:?}"
    );
    assert!(
        v.iter()
            .any(|x| x.contains("vab-app must not depend on sqlx")),
        "{v:?}"
    );
    assert!(v.iter().any(|x| x.contains("vab-reports: anyhow")), "{v:?}");
    assert!(
        v.iter()
            .any(|x| x.contains("vab-reports must not depend on sqlx")),
        "{v:?}"
    );
    let mut meta = metadata();
    for p in meta["packages"].as_array_mut().unwrap() {
        if p["name"] == "vab-domain" {
            p["dependencies"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": "tokio", "kind": "dev" }));
        }
    }
    assert!(violations(&meta).is_empty());
}

const MOVED_TO_SERVICE: &[&str] = &[
    "custody",
    "pairs",
    "stagecost",
    "overhead",
    "cash_forecast",
    "advance",
    "comparative",
    "cost_alloc",
    "payroll",
    "listing",
    "assembly",
    "jobcost",
    "assets",
    "bank",
    "bankacct",
    "cashcount",
    "cashctl",
    "catalog_ops",
    "cit",
    "closing_ops",
    "dimensions",
    "notetext",
    "orders",
    "policy",
    "prodcost",
    "recurring",
    "signers",
    "stock",
    "stock_doc",
    "taxreturn",
    "trade",
    "trade_adjust",
    "users",
    "vat_ops",
];

const NEED_LEFT: &[(&str, usize)] = &[("vouchers.rs", 3)];

fn adapter_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../vab-store-sqlite/src")
}

fn adapter_sources(module: &str) -> Vec<(String, String)> {
    let src = adapter_dir();
    let mut files = vec![src.join(format!("{module}.rs"))];
    if let Ok(dir) = std::fs::read_dir(src.join(module)) {
        files.extend(dir.map(|e| e.unwrap().path()));
    }
    files
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .map(|p| {
            (
                p.display().to_string(),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect()
}

fn public_signatures(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        if line.trim_start().starts_with("pub async fn") {
            let mut sig = line.to_owned();
            while !sig.contains('{') && !sig.contains(';') {
                match lines.next() {
                    Some((_, l)) => sig.push_str(l),
                    None => break,
                }
            }
            out.push((i + 1, sig));
        }
    }
    out
}

fn need_calls(text: &str) -> usize {
    text.lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with("//") && !t.contains("fn need") && t.contains("need(")
        })
        .count()
}

#[test]
fn moved_modules_have_no_permission_checks_or_public_methods_with_an_actor_in_the_adapter() {
    let mut bad = Vec::new();
    for module in MOVED_TO_SERVICE {
        let files = adapter_sources(module);
        assert!(!files.is_empty(), "no source found for {module}");
        for (path, text) in files {
            let allowed = NEED_LEFT
                .iter()
                .find(|(f, _)| path.ends_with(&format!("/{f}")))
                .map_or(0, |x| x.1);
            let n = need_calls(&text);
            if n != allowed {
                bad.push(format!("{path}: {n} permission checks, expected {allowed}"));
            }
            for (line, sig) in public_signatures(&text) {
                if sig.contains("actor: &Actor") {
                    bad.push(format!(
                        "{path}:{line}: public method takes an actor; make it pub(crate) and expose it through the service"
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn permission_checks_left_in_the_adapter_only_go_down() {
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(adapter_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let n = need_calls(&std::fs::read_to_string(&path).unwrap());
        let allowed = NEED_LEFT
            .iter()
            .find(|(f, _)| *f == name)
            .map_or(0, |x| x.1);
        if n > allowed {
            bad.push(format!("{name}: {n} permission checks, at most {allowed}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

use vab_app::service::*;
use vab_domain::permission::{Action, Function};

type Ops = &'static [(&'static str, &'static [(Function, Action)])];

fn service_ops() -> Vec<(&'static str, Ops)> {
    vec![
        ("assembly", AssemblyService::<()>::OPS),
        ("jobcost", JobcostService::<()>::OPS),
        ("assets", AssetsService::<()>::OPS),
        ("bank", BankService::<()>::OPS),
        ("bankacct", BankacctService::<()>::OPS),
        ("cash_counts", CashcountService::<()>::OPS),
        ("cashctl", CashctlService::<()>::OPS),
        ("orders", OrdersService::<()>::OPS),
        ("policy", PolicyService::<()>::OPS),
        ("catalog_ops", CatalogOpsService::<()>::OPS),
        ("cit", CitService::<()>::OPS),
        ("closing_ops", ClosingOpsService::<()>::OPS),
        ("dimensions", DimensionsService::<()>::OPS),
        ("notetext", NotetextService::<()>::OPS),
        ("payroll", PayrollService::<()>::OPS),
        ("prodcost", ProdcostService::<()>::OPS),
        ("recurring", RecurringService::<()>::OPS),
        ("advance", AdvanceService::<()>::OPS),
        ("custody", CustodyService::<()>::OPS),
        ("pairs", PairsService::<()>::OPS),
        ("stagecosts", StagecostService::<()>::OPS),
        ("overheads", OverheadService::<()>::OPS),
        ("cash_forecasts", CashForecastService::<()>::OPS),
        ("cost_alloc", CostAllocService::<()>::OPS),
        ("comparative", ComparativeService::<()>::OPS),
        ("signers", SignersService::<()>::OPS),
        ("appsettings", AppsettingsService::<()>::OPS),
        ("listing", ListingService::<()>::OPS),
        ("stock", StockService::<()>::OPS),
        ("stock_doc", StockDocService::<()>::OPS),
        ("taxreturn", TaxreturnService::<()>::OPS),
        ("trade_adjust", TradeAdjustService::<()>::OPS),
        ("trade", TradeService::<()>::OPS),
        ("users", UsersService::<()>::OPS),
        ("vat_ops", VatOpsService::<()>::OPS),
    ]
}

fn flag_name(a: Action) -> String {
    let d = format!("{a:?}");
    match (d.find('('), d.rfind(')')) {
        (Some(i), Some(j)) if j > i => d[i + 1..j].to_owned(),
        _ => d,
    }
}

fn api_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../vab-api/src")
}

fn handler_aliases(endpoints: &str) -> Vec<(String, String)> {
    let flat: String = endpoints
        .split("macro_rules!")
        .next()
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = Vec::new();
    for part in flat.split([',', '{', '}']) {
        let p = part.trim();
        if let Some((file, alias)) = p.split_once(" as ")
            && file.trim().starts_with("handlers_")
        {
            out.push((
                alias.trim().trim_end_matches(';').to_owned(),
                file.trim().to_owned(),
            ));
        }
    }
    out
}

fn gated_endpoints(endpoints: &str) -> Vec<(String, String, String, String, String)> {
    let mut out = Vec::new();
    for line in endpoints.lines() {
        let l = line.trim();
        let Some((head, rest)) = l.split_once(" => ") else {
            continue;
        };
        let Some((method, path)) = head.split_once(' ') else {
            continue;
        };
        if !["GET", "POST", "PUT", "DELETE"].contains(&method) || !path.starts_with('"') {
            continue;
        }
        let Some(g) = rest.find("Perm(F::") else {
            continue;
        };
        let (h, _) = rest.split_once(',').unwrap();
        let Some((alias, handler)) = h.trim().split_once("::") else {
            continue;
        };
        let perm = &rest[g + "Perm(F::".len()..];
        let (f, rest2) = perm.split_once(", A::").unwrap();
        let a: String = rest2
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        out.push((
            format!("{method} {}", path.trim_matches('"')),
            alias.to_owned(),
            handler.to_owned(),
            f.to_owned(),
            a,
        ));
    }
    out
}

fn handler_source(api: &std::path::Path, file: &str) -> String {
    let mut src = std::fs::read_to_string(api.join(format!("{file}.rs"))).unwrap();
    if let Ok(dir) = std::fs::read_dir(api.join(file)) {
        let mut children: Vec<_> = dir.flatten().map(|e| e.path()).collect();
        children.sort();
        for p in children {
            src.push('\n');
            src.push_str(&std::fs::read_to_string(p).unwrap());
        }
    }
    src
}

fn service_calls(source: &str, handler: &str) -> Vec<(String, String)> {
    let key = format!("fn {handler}(");
    let Some(i) = source.find(&key) else {
        panic!("handler {handler} not found")
    };
    let rest = &source[i + key.len()..];
    let end = [
        "\npub(crate) async fn ",
        "\nasync fn ",
        "\nfn ",
        "\n#[",
        "\npub async fn ",
    ]
    .iter()
    .filter_map(|m| rest.find(m))
    .min()
    .unwrap_or(rest.len());
    let flat: String = rest[..end].split_whitespace().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = flat[at..].find(".db.") {
        let s = at + p + 4;
        let module: String = flat[s..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let after = &flat[s + module.len()..];
        if let Some(r) = after.strip_prefix("().") {
            let op: String = r
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            out.push((module, op));
        }
        at = s;
    }
    out
}

const GATE_VS_SERVICE: &[(&str, &str)] = &[
    (
        "POST /api/v1/gdt/invoices/{id}/draft",
        "catalog_ops.list_objects",
    ),
    (
        "POST /api/v1/gdt/invoices/{id}/draft",
        "stock.list_stock_items",
    ),
    (
        "POST /api/v1/gdt/invoices/{id}/draft",
        "stock.list_warehouses",
    ),
    ("POST /api/v1/import/opening", "catalog_ops.list_currencies"),
    ("GET /api/v1/reports/export/{kind}", "cit.cit_return_inputs"),
    (
        "GET /api/v1/reports/export/{kind}",
        "payroll.payroll_pit_return_inputs",
    ),
    (
        "GET /api/v1/reports/export/{kind}",
        "payroll.payroll_qtt_inputs",
    ),
    ("POST /api/v1/import/rates", "catalog_ops.list_currencies"),
    ("POST /api/v1/import/objects", "catalog_ops.list_objects"),
    ("POST /api/v1/import/opening", "catalog_ops.list_accounts"),
    ("POST /api/v1/import/opening", "catalog_ops.list_objects"),
    ("POST /api/v1/import/einvoice", "catalog_ops.list_objects"),
    ("POST /api/v1/import/assets", "assets.list_assets"),
    ("POST /api/v1/import/employees", "payroll.list_employees"),
    ("POST /api/v1/import/stock-items", "stock.list_stock_items"),
    (
        "POST /api/v1/import/stock-opening",
        "stock.list_stock_items",
    ),
    ("POST /api/v1/import/stock-opening", "stock.list_warehouses"),
    (
        "POST /api/v1/tax-returns/{id}/file",
        "taxreturn.get_tax_return",
    ),
    (
        "GET /api/v1/payroll/runs/{id}/export",
        "payroll.get_payroll_run",
    ),
    (
        "GET /api/v1/payroll/insurance-changes/export",
        "payroll.insurance_changes",
    ),
    (
        "GET /api/v1/payroll/advances/export",
        "payroll.advance_register",
    ),
    ("GET /api/v1/payroll/leaves/export", "payroll.list_leaves"),
];

#[test]
fn the_endpoint_gate_permission_is_one_the_service_operation_accepts() {
    let ops = service_ops();
    let api = api_dir();
    let endpoints = std::fs::read_to_string(api.join("endpoints.rs")).unwrap();
    let aliases = handler_aliases(&endpoints);
    assert!(
        aliases.len() >= 10,
        "aliases of endpoints.rs not read: {aliases:?}"
    );
    let table = gated_endpoints(&endpoints);
    assert!(
        table.len() > 150,
        "endpoint table not read: {}",
        table.len()
    );
    let mut calls_seen = 0;
    let mut found: Vec<String> = Vec::new();
    for (route, alias, handler, f, a) in &table {
        let file = &aliases
            .iter()
            .find(|x| &x.0 == alias)
            .unwrap_or_else(|| panic!("alias {alias}"))
            .1;
        let src = handler_source(&api, file);
        for (module, op) in service_calls(&src, handler) {
            if !ops.iter().any(|m| m.0 == module) {
                continue;
            }
            let perms = ops
                .iter()
                .find(|m| m.0 == module)
                .and_then(|m| m.1.iter().find(|o| o.0 == op))
                .unwrap_or_else(|| panic!("{route}: {module}.{op} is not in a service table"))
                .1;
            calls_seen += 1;
            let ok = perms
                .iter()
                .any(|(pf, pa)| format!("{pf:?}") == *f && flag_name(*pa) == *a);
            if !ok {
                found.push(format!("{route} | {module}.{op}"));
            }
        }
    }
    assert!(calls_seen > 150, "too few service calls seen: {calls_seen}");
    let mut expected: Vec<String> = GATE_VS_SERVICE
        .iter()
        .map(|(r, o)| format!("{r} | {o}"))
        .collect();
    found.sort();
    found.dedup();
    expected.sort();
    assert_eq!(
        found, expected,
        "the gate of an endpoint and the table permission of an operation it calls disagree; fix the one that is \
         wrong (or, for a lookup only, list it in GATE_VS_SERVICE). Entries that no longer disagree must be removed."
    );
}

#[test]
fn no_source_file_exceeds_1000_lines() {
    const MAX: usize = 1000;
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name()
                    .is_some_and(|n| n == "node_modules" || n == "target")
                {
                    continue;
                }
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for sub in ["crates", "apps"] {
        let Ok(rd) = std::fs::read_dir(root.join(sub)) else {
            continue;
        };
        for e in rd.flatten() {
            walk(&e.path().join("src"), &mut files);
        }
    }
    let mut over = Vec::new();
    for f in files {
        let name = f.to_string_lossy().to_string();
        let ext_ok = name.ends_with(".rs") || name.ends_with(".ts") || name.ends_with(".tsx");
        if !ext_ok || name.ends_with("api/schema.d.ts") {
            continue;
        }
        let n = std::fs::read_to_string(&f)
            .map(|s| s.lines().count())
            .unwrap_or(0);
        if n > MAX {
            over.push(format!("{name}: {n} lines"));
        }
    }
    assert!(
        over.is_empty(),
        "files over {MAX} lines (split by function): {over:#?}"
    );
}

#[test]
fn no_dynamic_sql_outside_sqlsafe() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for sub in ["crates", "apps"] {
        let Ok(rd) = std::fs::read_dir(root.join(sub)) else {
            continue;
        };
        for e in rd.flatten() {
            walk(&e.path().join("src"), &mut files);
        }
    }
    assert!(files.len() > 100, "sources not found: {}", files.len());
    let mut bad = Vec::new();
    let mut helper_seen = false;
    for f in files {
        let name = f.to_string_lossy().replace('\\', "/");
        let src = std::fs::read_to_string(&f).unwrap_or_default();
        if name.ends_with("vab-store-sqlite/src/sqlsafe.rs") {
            helper_seen = src.contains("pub(crate) fn sql(parts: &[&'static str])");
            continue;
        }
        if src.contains("AssertSqlSafe") {
            bad.push(name);
        }
    }
    assert!(
        helper_seen,
        "sqlsafe::sql must take only &'static str fragments"
    );
    assert!(
        bad.is_empty(),
        "AssertSqlSafe outside sqlsafe.rs (use sql(&[..]) or a literal): {bad:#?}"
    );
}

#[test]
fn excel_money_is_not_cast_to_f64_outside_write_money() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../vab-reports/src");
    let mut files = vec![dir.join("export.rs")];
    for e in std::fs::read_dir(dir.join("export")).unwrap().flatten() {
        files.push(e.path());
    }
    assert!(files.len() >= 6, "export sources not found");
    let mut bad = Vec::new();
    for f in files {
        let name = f.to_string_lossy().replace('\\', "/");
        if name.ends_with("export/common.rs") {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        for (i, l) in src.lines().enumerate() {
            if l.contains("as f64") {
                bad.push(format!("{name}:{}: {}", i + 1, l.trim()));
            }
        }
    }
    assert!(bad.is_empty(), "use write_money for amounts: {bad:#?}");
}

#[test]
fn the_old_pages_are_gone_and_both_uis_are_embedded() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert!(
        !root.join("apps/vab-server/ui").exists(),
        "apps/vab-server/ui (the old UI) must not come back"
    );
    let main = std::fs::read_to_string(root.join("apps/vab-server/src/main.rs")).unwrap();
    assert!(
        !main.contains("include_str!(\"../ui/"),
        "main.rs embeds the old UI"
    );
    for gone in [
        "ui",
        "apps/vab-server/ui-next",
        "scripts/build-ui.sh",
        "scripts/build-ui.ps1",
    ] {
        assert!(
            !root.join(gone).exists(),
            "{gone} (the earlier UI) must not come back"
        );
    }
    let build = std::fs::read_to_string(root.join("apps/vab-server/build.rs")).unwrap();
    assert!(
        !build.contains("ui-next") && !main.contains("UI_NEXT"),
        "the earlier UI is embedded again"
    );
    let web = root.join("apps/vab-server/ui-web");
    let index = std::fs::read_to_string(web.join("index.html")).unwrap();
    let assets: Vec<&str> = index
        .split('"')
        .filter(|s| s.starts_with("/assets/"))
        .collect();
    assert!(
        !assets.is_empty(),
        "ui-web/index.html asks for no script (run scripts/build-web.sh)"
    );
    for a in assets {
        assert!(
            web.join(&a[1..]).exists(),
            "ui-web misses {a} (run scripts/build-web.sh)"
        );
    }
}
