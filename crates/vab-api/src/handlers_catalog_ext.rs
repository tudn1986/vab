use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::Path;
use vab_app::catalog_ext::*;
use vab_app::stock::{StockItemView, WarehouseView};

type Cx = axum::Extension<Ctx>;

pub(crate) async fn list_kinds(_cx: Cx) -> ApiResult<Json<Vec<CatalogKind>>> {
    Ok(Json(
        LIST_KINDS
            .iter()
            .map(|(code, label)| CatalogKind {
                code: (*code).into(),
                label: (*label).into(),
            })
            .collect(),
    ))
}

pub(crate) async fn list_catalog(
    axum::Extension(cx): Cx,
    Path(list): Path<String>,
) -> ApiResult<Json<Vec<CatalogListRow>>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .list_catalog(&cx.session.actor, &list)
            .await?,
    ))
}

pub(crate) async fn add_catalog(
    axum::Extension(cx): Cx,
    Path(list): Path<String>,
    ApiJson(b): ApiJson<CatalogListInput>,
) -> ApiResult<Json<CatalogListRow>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .add_catalog(&cx.session.actor, &list, &b)
            .await?,
    ))
}

pub(crate) async fn update_catalog(
    axum::Extension(cx): Cx,
    Path((list, code)): Path<(String, String)>,
    ApiJson(b): ApiJson<CatalogListUpdate>,
) -> ApiResult<Json<CatalogListRow>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .update_catalog(&cx.session.actor, &list, &code, &b)
            .await?,
    ))
}

pub(crate) async fn delete_catalog(
    axum::Extension(cx): Cx,
    Path((list, code)): Path<(String, String)>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .catalog_ext()
        .delete_catalog(&cx.session.actor, &list, &code)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn list_ext(
    axum::Extension(cx): Cx,
    Path(kind): Path<String>,
) -> ApiResult<Json<Vec<ExtRow>>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .list_ext(&cx.session.actor, &kind)
            .await?,
    ))
}

pub(crate) async fn put_ext(
    axum::Extension(cx): Cx,
    Path((kind, key)): Path<(String, String)>,
    ApiJson(b): ApiJson<ExtInput>,
) -> ApiResult<Json<ExtRow>> {
    let s = cx.db.catalog_ext();
    let row = if kind == "object" {
        s.put_object_ext(&cx.session.actor, &key, &b).await?
    } else if kind == "account" {
        s.put_account_ext(&cx.session.actor, &key, &b).await?
    } else if kind == "asset" {
        s.put_asset_ext(&cx.session.actor, &key, &b).await?
    } else {
        s.put_stock_ext(&cx.session.actor, &kind, &key, &b).await?
    };
    Ok(Json(row))
}

pub(crate) async fn data_rev(axum::Extension(cx): Cx) -> ApiResult<Json<DataRev>> {
    Ok(Json(cx.db.catalog_ext().data_rev(&cx.session.actor).await?))
}

pub(crate) async fn get_company(axum::Extension(cx): Cx) -> ApiResult<Json<CompanyView>> {
    Ok(Json(
        cx.db.catalog_ext().get_company(&cx.session.actor).await?,
    ))
}

pub(crate) async fn update_company(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CompanyInput>,
) -> ApiResult<Json<CompanyView>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .update_company(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn list_number_rules(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<NumberRuleView>>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .list_number_rules(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn update_stock_item(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<UpdateStockItemInput>,
) -> ApiResult<Json<StockItemView>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .update_stock_item(&cx.session.actor, &code, &b)
            .await?,
    ))
}

pub(crate) async fn update_warehouse(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<UpdateWarehouseInput>,
) -> ApiResult<Json<WarehouseView>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .update_warehouse(&cx.session.actor, &code, &b)
            .await?,
    ))
}

pub(crate) async fn list_opening_invoices(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<OpeningInvoiceRow>>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .list_opening_invoices(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn save_opening_invoices(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<OpeningInvoicesInput>,
) -> ApiResult<Json<Vec<OpeningInvoiceRow>>> {
    Ok(Json(
        cx.db
            .catalog_ext()
            .save_opening_invoices(&cx.session.actor, &b)
            .await?,
    ))
}
