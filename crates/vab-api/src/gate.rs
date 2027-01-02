use vab_domain::permission::{Action, Function};

use Action as A;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Public,
    Auth,
    Perm(Function, Action),
    Admin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Idem,
    WholeCompany,
    CompanyOnly,
    ReadsLedger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawBody {
    File,
    Empty,
}

#[derive(Clone, Copy, Debug)]
pub struct Endpoint {
    pub method: &'static str,
    pub path: &'static str,
    pub gate: Gate,
    pub summary: &'static str,
    pub request: Option<&'static str>,
    pub request_optional: bool,
    pub raw_body: Option<RawBody>,
    pub response: Option<(&'static str, bool)>,
    pub flags: &'static [Flag],
}

impl Flag {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Flag::Idem => "idem",
            Flag::WholeCompany => "whole_company",
            Flag::CompanyOnly => "company_only",
            Flag::ReadsLedger => "reads_ledger",
        }
    }
}

impl Endpoint {
    #[must_use]
    pub fn has(&self, flag: Flag) -> bool {
        self.flags.contains(&flag)
    }
}

pub use crate::endpoints::ENDPOINTS;

pub fn lookup(method: &str, path: &str) -> Option<&'static Endpoint> {
    ENDPOINTS
        .iter()
        .find(|x| x.method == method && x.path == path)
}

pub fn openapi() -> serde_json::Value {
    use serde_json::{Map, Value, json};
    let mut paths: Map<String, Value> = Map::new();
    for ep in ENDPOINTS {
        let sec = !matches!(ep.gate, Gate::Public);
        let perm = match ep.gate {
            Gate::Public => "public".to_owned(),
            Gate::Auth => "signed-in".to_owned(),
            Gate::Admin => "data-admin".to_owned(),
            Gate::Perm(f, a) => format!("{}:{}", f.as_str(), action_name(a)),
        };
        let mut op = json!({
            "summary": ep.summary,
            "x-permission": perm,
            "responses": { "200": { "description": "Thành công" }, "default": { "description": "Lỗi", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Error" } } } } },
        });
        if sec {
            op["security"] = json!([{ "bearer": [] }]);
        }
        if let Some(name) = ep.request {
            op["requestBody"] = json!({
                "required": !ep.request_optional,
                "content": { "application/json": { "schema": { "$ref": format!("#/components/schemas/{name}") } } },
            });
        }
        match ep.raw_body {
            Some(RawBody::File) => {
                op["requestBody"] = json!({
                    "required": true,
                    "content": { "application/octet-stream": { "schema": { "type": "string", "contentMediaType": "application/octet-stream" } } },
                });
            }
            Some(RawBody::Empty) => op["x-request-body"] = json!("none"),
            None => {}
        }
        if !ep.flags.is_empty() {
            op["x-flags"] = json!(ep.flags.iter().map(|f| f.name()).collect::<Vec<_>>());
        }
        if let Some((name, list)) = ep.response {
            let r = json!({ "$ref": format!("#/components/schemas/{name}") });
            let schema = if list {
                json!({ "type": "array", "items": r })
            } else {
                r
            };
            op["responses"]["200"]["content"] = json!({ "application/json": { "schema": schema } });
        }
        let item = paths.entry(ep.path.to_owned()).or_insert_with(|| json!({}));
        item[ep.method.to_lowercase()] = op;
    }
    let codes: Vec<Value> = vab_app::error::ERROR_CODES
        .iter()
        .map(|(c, s)| json!({ "code": c, "http": s }))
        .collect();
    let mut schemas = json!({ "Error": { "type": "object", "properties": { "code": { "type": "string" }, "message_vi": { "type": "string" }, "details": {} }, "required": ["code", "message_vi"] } });
    if let (Some(dst), Value::Object(src)) =
        (schemas.as_object_mut(), crate::schemas::component_schemas())
    {
        dst.extend(src);
    }
    json!({
        "openapi": "3.1.0",
        "info": { "title": "VAB Core API", "version": env!("CARGO_PKG_VERSION") },
        "paths": paths,
        "components": {
            "securitySchemes": { "bearer": { "type": "http", "scheme": "bearer" } },
            "schemas": schemas,
        },
        "x-error-codes": codes,
    })
}

fn action_name(a: Action) -> String {
    let mut v = Vec::new();
    for (flag, n) in [
        (A::USE, "use"),
        (A::CREATE, "create"),
        (A::EDIT, "edit"),
        (A::DELETE, "delete"),
        (A::PRINT, "print"),
        (A::APPROVE, "approve"),
        (A::POST, "post"),
        (A::UNPOST, "unpost"),
        (A::UNPOST_ANY, "unpost_any"),
        (A::EDIT_ANY, "edit_any"),
    ] {
        if a.contains(flag) {
            v.push(n);
        }
    }
    v.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openapi_lists_every_endpoint_and_error_code() {
        let doc = openapi();
        for ep in ENDPOINTS {
            assert!(
                doc["paths"][ep.path][ep.method.to_lowercase()].is_object(),
                "{} {}",
                ep.method,
                ep.path
            );
        }
        let codes = doc["x-error-codes"].as_array().unwrap();
        assert!(
            codes
                .iter()
                .any(|c| c["code"] == "voucher_no_taken" && c["http"] == 409)
        );
        assert!(
            codes
                .iter()
                .any(|c| c["code"] == "fx_rate_reason_required" && c["http"] == 422)
        );
    }

    #[test]
    fn documented_request_bodies_resolve() {
        let doc = openapi();
        assert_eq!(doc["openapi"], "3.1.0");
        for ep in ENDPOINTS {
            let op = &doc["paths"][ep.path][ep.method.to_lowercase()];
            if let Some(name) = ep.request {
                assert_eq!(
                    op["requestBody"]["content"]["application/json"]["schema"]["$ref"],
                    serde_json::json!(format!("#/components/schemas/{name}")),
                    "{} {}",
                    ep.method,
                    ep.path
                );
                assert!(
                    doc["components"]["schemas"][name].is_object(),
                    "schema {name} is missing from components"
                );
            }
            if let Some((name, list)) = ep.response {
                let s = &op["responses"]["200"]["content"]["application/json"]["schema"];
                let r = if list {
                    &s["items"]["$ref"]
                } else {
                    &s["$ref"]
                };
                assert_eq!(
                    r,
                    &serde_json::json!(format!("#/components/schemas/{name}")),
                    "response of {} {}",
                    ep.method,
                    ep.path
                );
                assert!(
                    doc["components"]["schemas"][name].is_object(),
                    "schema {name} is missing from components"
                );
            }
        }
    }

    #[test]
    fn every_typed_body_is_declared_in_the_table() {
        let mut used = std::collections::BTreeSet::new();
        for src in [
            include_str!("handlers_appsettings.rs"),
            include_str!("handlers_assembly.rs"),
            include_str!("handlers_assets.rs"),
            include_str!("handlers_backup.rs"),
            include_str!("handlers_start.rs"),
            include_str!("handlers_bank.rs"),
            include_str!("handlers_bankacct.rs"),
            include_str!("handlers_branch.rs"),
            include_str!("handlers_cashitem.rs"),
            include_str!("handlers_pairs.rs"),
            include_str!("handlers_dimextra.rs"),
            include_str!("handlers_production.rs"),
            include_str!("handlers_deferred.rs"),
            include_str!("handlers_loans.rs"),
            include_str!("handlers_contracts.rs"),
            include_str!("handlers_fx_issue.rs"),
            include_str!("handlers_catalog_ext.rs"),
            include_str!("handlers_ext101h.rs"),
            include_str!("handlers_books.rs"),
            include_str!("handlers_books/notes.rs"),
            include_str!("handlers_listing.rs"),
            include_str!("handlers_cash.rs"),
            include_str!("handlers_cit.rs"),
            include_str!("handlers_core.rs"),
            include_str!("handlers_cashcount.rs"),
            include_str!("handlers_dimensions.rs"),
            include_str!("handlers_export.rs"),
            include_str!("handlers_fx_reval.rs"),
            include_str!("handlers_gdt_account.rs"),
            include_str!("handlers_general.rs"),
            include_str!("handlers_import.rs"),
            include_str!("handlers_jobcost.rs"),
            include_str!("handlers_partners.rs"),
            include_str!("handlers_orders.rs"),
            include_str!("handlers_policy.rs"),
            include_str!("handlers_payroll.rs"),
            include_str!("handlers_prodcost.rs"),
            include_str!("handlers_recurring.rs"),
            include_str!("handlers_review.rs"),
            include_str!("handlers_stock.rs"),
            include_str!("handlers_stock_doc.rs"),
            include_str!("handlers_cash_forecast.rs"),
            include_str!("handlers_costing.rs"),
            include_str!("handlers_custody.rs"),
            include_str!("handlers_taxreturn.rs"),
            include_str!("handlers_taxreturn/overrides.rs"),
            include_str!("handlers_trade.rs"),
            include_str!("handlers_vat.rs"),
            include_str!("handlers_ai.rs"),
            include_str!("handlers_ai_skills.rs"),
            include_str!("handlers_gdt.rs"),
            include_str!("handlers_gdt_ds.rs"),
            include_str!("handlers_tvan.rs"),
        ] {
            for part in src.split("ApiJson<").skip(1) {
                let path: String = part
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
                    .collect();
                used.insert(path.rsplit("::").next().unwrap_or_default().to_owned());
            }
            for line in src.lines().filter(|l| l.contains("body_or_default(&")) {
                let ty = line
                    .split(": ")
                    .nth(1)
                    .and_then(|t| t.split(" =").next())
                    .unwrap_or_default();
                let ty = ty.rsplit("::").next().unwrap_or_default().to_owned();
                if ENDPOINTS.iter().any(|e| e.request == Some(ty.as_str())) {
                    used.insert(ty);
                }
            }
        }
        let declared: std::collections::BTreeSet<String> = ENDPOINTS
            .iter()
            .filter_map(|e| e.request.map(str::to_owned))
            .collect();
        for t in &used {
            assert!(
                declared.contains(t),
                "ApiJson<{t}> has no OpenAPI schema: derive ToSchema, list it in schemas.rs and add `req \"{t}\"` to its line in endpoints.rs"
            );
        }
        for t in &declared {
            assert!(
                used.contains(t),
                "`req \"{t}\"` is declared in endpoints.rs but no handler takes ApiJson<{t}>"
            );
        }
    }

    #[test]
    fn every_write_declares_its_body() {
        for ep in ENDPOINTS {
            let kinds = usize::from(ep.request.is_some()) + usize::from(ep.raw_body.is_some());
            let wanted = usize::from(matches!(ep.method, "POST" | "PUT"));
            assert_eq!(
                kinds, wanted,
                "{} {}: khai req, opt_req, body File hoặc body Empty (đúng một, chỉ cho POST và PUT)",
                ep.method, ep.path
            );
        }
    }

    #[test]
    fn documented_mirrors_match_their_types() {
        let fields = |src: &str, name: &str| -> std::collections::BTreeSet<String> {
            let body = src
                .split_once(&format!("struct {name} {{"))
                .and_then(|(_, rest)| rest.split_once("\n}"))
                .unwrap_or_else(|| panic!("struct {name} not found"))
                .0;
            body.lines()
                .map(str::trim)
                .filter(|l| !l.starts_with('#') && !l.starts_with('/'))
                .filter_map(|l| l.split_once(':'))
                .map(|(field, _)| field.trim_start_matches("pub ").to_owned())
                .collect()
        };
        assert_eq!(
            fields(include_str!("schemas.rs"), "ActionBody"),
            fields(include_str!("handlers_books.rs"), "ActionBody"),
        );
    }

    #[test]
    fn every_write_is_idempotent_unless_listed() {
        const NO_KEY: &[&str] = &[
            "/api/v1/auth/logout",
            "/api/v1/auth/change-password",
            "/api/v1/users/{id}/reset-password",
            "/api/v1/account-pairs/check",
            "/api/v1/fx-revaluation/plan",
            "/api/v1/import/einvoice",
            "/api/v1/reports/export-table",
            "/api/v1/gdt/captcha",
            "/api/v1/gdt/login",
            "/api/v1/gdt/logout",
            "/api/v1/gdt/sync",
            "/api/v1/gdt/query",
            "/api/v1/gdt/detail",
            "/api/v1/gdt/parse",
            "/api/v1/gdt/draft-from",
            "/api/v1/gdt/suggest",
            "/api/v1/gdt/booked",
            "/api/v1/gdt/skipped",
            "/api/v1/gdt/tvan/info",
            "/api/v1/gdt/tvan/captcha",
            "/api/v1/gdt/tvan/pdf",
            "/api/v1/system/backup",
            "/api/v1/system/backups/restore-copy",
            "/api/v1/system/restore",
            "/api/v1/system/shutdown",
            "/api/v1/system/shutdown/schedule",
            "/api/v1/ai/settings/test",
            "/api/v1/ai/conversations",
            "/api/v1/ai/files",
            "/api/v1/ai/files/{id}/chunk",
            "/api/v1/ai/conversations/{id}/turns",
            "/api/v1/ai/turns/{id}/cancel",
        ];
        for ep in ENDPOINTS {
            let writes = ep.method == "POST"
                && ep.gate != Gate::Public
                && !ep.path.ends_with("/preview")
                && !NO_KEY.contains(&ep.path);
            assert_eq!(ep.has(Flag::Idem), writes, "{} {}", ep.method, ep.path);
        }
    }
}
