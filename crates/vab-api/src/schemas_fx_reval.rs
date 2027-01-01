use utoipa::OpenApi;
use vab_app::fx_reval::*;

#[derive(OpenApi)]
#[openapi(components(schemas(
    FxDocInput,
    FxRateRow,
    FxItemKey,
    FxPlanView,
    FxLine,
    FxTotals,
    FxDocRef,
    FxRateConflict,
    FxDocView,
    FxEntryLine,
    FxHistory,
    FxDocList,
    FxDocRow,
    FxPostInput,
    FxUnpostInput,
    FxStateView,
    FxExclusionInput,
    FxExclusionView,
    FxRevalSettings
)))]
struct FxRevalSchemas;

pub(crate) fn add_to(all: &mut serde_json::Value) {
    let components = FxRevalSchemas::openapi()
        .components
        .expect("the schemas are registered above");
    let mine = serde_json::to_value(components.schemas).expect("schemas serialise");
    if let (Some(all), serde_json::Value::Object(mine)) = (all.as_object_mut(), mine) {
        all.extend(mine);
    }
}
