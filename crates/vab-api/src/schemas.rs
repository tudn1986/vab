use crate::gdt_account::GdtAccountView;
use crate::handlers_ai::{ConvIn, FileIn, MemoryIn, SettingIn, TurnIn};
use crate::handlers_ai_skills::{FromConvIn, SkillIn, StatusIn};
use crate::handlers_backup::{
    BackupConfig, BackupConfigOut, BackupInfoOut, RestoreInPlaceInput, UploadChoiceInput,
    UploadRestoreOut,
};
use crate::handlers_bank::MatchedOut;
use crate::handlers_books::{
    DateBody, InterimNotesCopied, NoteTextCopied, OpeningBody, RangeBody, StatementRunGet,
    StatementRunOut,
};
use crate::handlers_core::{
    ActiveBody, ChangePw, DataFileOut, GrantOut, LoginBody, LoginOut, MeOut, RateBody, RoleBody,
    RuleBody, RulePackageOut, TempPasswordOut, UpdateUser,
};
use crate::handlers_core::{ActiveUserOut, ScheduleStopInput, StopPlanOut};
use crate::handlers_core::{
    BackupOut, CreatedDataOut, CreatedIdOut, HealthOut, ShutdownOut, VerifyOut,
};
use crate::handlers_ext101h::{BackupFileOut, RestoreCopyInput, RestoreCopyOut};
use crate::handlers_gdt::{ItemMapIn, LoginIn, SyncIn};
use crate::handlers_gdt_account::GdtAccountInput;
use crate::handlers_gdt_ds::{BookedIn, DraftFromIn, DsInvoice, KeyIn, QueryIn, SkipIn, SuggestIn};
use crate::handlers_general::CostAllocUpdateInput;
use crate::handlers_import::{
    EInvoicePreview, ImportedOut, OpeningImportedOut, VouchersImportedOut,
};
use crate::handlers_production::OpeningWipSaveInput;
use crate::handlers_start::{
    IconInput, LanInput, ProbeInput, ProbeOut, SavedServer, ServerBackupOut, ServersInput,
    StartInfoOut,
};
use crate::handlers_stock::CostingBody;
use crate::handlers_stock_doc::CostingItemsBody;
use crate::handlers_taxreturn::TaxReturnDetail;
use crate::handlers_tvan::TvanIn;
use crate::{OkOut, OpeningOut, VoucherNoOut};
use utoipa::OpenApi;
use vab_app::admin::ExchangeRateRow;
use vab_app::admin::{AuditPage, AuditRow, RoleRow, UserRow};
use vab_app::advance::{
    AdvanceDifferenceInput, AdvanceEmployee, AdvanceItemInput, AdvanceOpenItem, AdvanceOpenView,
    AdvanceSettlementInput, AdvanceSettlementItem, AdvanceSettlementView, ExpenseLine, LineInvoice,
    ReasonInput,
};
use vab_app::appsettings::{
    AppSettingInput, AppSettingView, VatPeriodChange, VatPeriodInput, VatPeriodView,
};
use vab_app::assembly::{
    AssemblyCompleteInput, AssemblyInput, AssemblyLineInput, AssemblyLineView, AssemblyView,
};
use vab_app::assets::{
    AssetCountExtraInput, AssetCountInput, AssetCountLineInput, AssetCountSummary, AssetCountView,
    AssetDisposeDeal, AssetDisposeInput, AssetIncrease, AssetIncreaseInput, AssetOutput,
    AssetOutputInput, AssetRevalueInput, AssetRunInput, AssetUpdateInput, AssetUpgradeInput,
    NewAssetInput,
};
use vab_app::assets::{
    AssetDetail, AssetReconciliationRow, AssetRunRecord, AssetRunView, AssetView,
};
use vab_app::bank::{
    BankAutoInput, BankBatchInput, BankBatchResult, BankBatchSkip, BankBookLine, BankBookRef,
    BankGroupInput, BankImportInput, BankImportResult, BankLineInput, BankMatchInput, BankRecView,
    BankRuleInput, BankRuleView, BankStmtView, BankSuggestion, BankUnmatchInput, BankVoucherInput,
    BankVoucherLine, BankVoucherResult,
};
use vab_app::bankacct::{BankAccountRow, NewBankAccountInput, UpdateBankAccountInput};
use vab_app::branch::{
    BranchInput, BranchPick, BranchView, UserBranchesInput, UserBranchesView, VoucherBranchView,
};
use vab_app::cash_control::CashControl;
use vab_app::cash_forecast::{
    CashAccountBalance, CashBucket, CashFlowItem, CashForecast, CashPlanInput, CashPlanView,
};
use vab_app::cash_item::{
    CashItemInput, CashItemPick, CashItemSummaryRow, CashItemView, VoucherCashItemView,
};
use vab_app::cashcount::{
    CashBookBalance, CashCancelInput, CashCountInput, CashCountView, DenomLine,
};
use vab_app::catalog_ext::{
    CatalogKind, CatalogListInput, CatalogListRow, CatalogListUpdate, CompanyInput, CompanyView,
    DataRev, ExtInput, ExtRow, NumberRuleCounter, NumberRuleUse, NumberRuleView,
    OpeningInvoiceLine, OpeningInvoiceRow, OpeningInvoicesInput, UpdateStockItemInput,
    UpdateWarehouseInput,
};
use vab_app::cit::{
    CitAdjustmentInput, CitAdjustmentView, CitLossUse, CitRunInput, CitRunView, CitSetting,
};
use vab_app::closing::{
    ClosingCancelInput, ClosingCancelOut, ClosingPreview, ClosingRun, FxCancelOut, FxPreview,
    FxRun, LockDateInput, LockDateResult, LockDateView, LockResult, OpeningCheck, OpeningStockLine,
    OpeningView, OpeningViewLine, YearCloseResult,
};
use vab_app::comparative::{
    ComparativeFigure, ComparativeForm, ComparativeInput, ComparativePart, ComparativeRow,
    ComparativeSetInfo, RetroInput, RetroLineView, RetroView,
};
use vab_app::contracts::{
    Contract, ContractInput, ContractListView, ContractStage, ContractStatusInput, StageProgress,
};
use vab_app::cost_alloc::{
    AllocBasisRow, AllocCostInput, AllocCostView, AllocLineView, AllocRatio, AllocReport,
    AllocReportRow, AllocSource, CostAllocInput, CostAllocView,
};
use vab_app::custody::{CustodyBalance, CustodyDoc, CustodyEntry, CustodyInput, CustodyLine};
use vab_app::deferred::{
    DeferredCheck, DeferredMonth, DeferredRevenue, DeferredRevenueInput, DeferredRunLine,
    DeferredRunRecord, DeferredRunView, DeferredStatusInput,
};
use vab_app::dim_extra::{
    BudgetLine, BudgetReport, BudgetReportRow, DimBudget, DimBudgetInput, DimCategory, DimDetail,
    DimDetailInput,
};
use vab_app::dimensions::{DimensionValue, NewDimensionInput, UpdateDimensionInput};
use vab_app::ext101h::{
    ClosingPair, ClosingRulesInput, ClosingRulesView, CurrencyInput, MergeBalance, MergeInput,
    MergeRef, MergeView, OrderProfitRow, VoucherDueInput, VoucherDueView,
};
use vab_app::fx_issue::{
    FxIssueAdjust, FxIssueLine, FxIssueRange, FxIssueSource, FxIssueSourceView, FxIssueView,
    FxMethodInput, FxMethodView, FxPick, FxPickInput,
};
use vab_app::input::{
    CreateDataInput, NewAccountInput, NewObjectInput, NewUserInput, ObjectExpected,
    ObjectRolesInput, OpeningLineInput, RenumberInput, UpdateAccountInput, UpdateObjectInput,
    VoucherInput, VoucherLineInput,
};
use vab_app::jobcost::{JobCostInput, JobCostRow, JobCostSummary, JobCostView};
use vab_app::listing::{
    GridPage, GridTotals, ViewDefaultInput, ViewTemplateInput, ViewTemplateVersion,
    ViewTemplateView,
};
use vab_app::loans::{
    InterestSegment, LoanCancelInput, LoanContract, LoanHistory, LoanInput, LoanInstallment,
    LoanInterestInput, LoanInterestLine, LoanInterestPick, LoanInterestView, LoanPairCheck,
    LoanRate, LoanStatusInput, LoanTermView, LoanVoucherInput, LoanVoucherView,
};
use vab_app::notetext::{InterimNoteTextCopy, InterimNoteTextSave, NoteTextCopy, NoteTextSave};
use vab_app::orders::{
    OrderCancelInput, OrderDocView, OrderInput, OrderLineInput, OrderLineView, OrderLinkInput,
    OrderUpdateInput, OrderView,
};
use vab_app::overhead::{
    OverheadInput, OverheadSource, OverheadTarget, OverheadView, OverheadWeight,
};
use vab_app::pairs::{
    PairCheckInput, PairCheckLine, PairFinding, PairRule, PairRuleInput, PostingPreview,
    PreviewLater, PreviewLine,
};
use vab_app::partners::{
    DebtDoc, DebtDocs, DebtOffsetInput, DebtOffsetPair, DebtOffsetRow, PartnerAging,
    PartnerBalances, SettlementInput, SettlementPair, SettlementView,
};
use vab_app::payroll::{
    AdvanceCashInput, AdvanceRegister, AdvanceRow, AdvanceVoucherView, AttendanceInput,
    AttendanceView, DeductionInput, DependentInput, EmployeeEdit, EmployeeInput, InsuranceReport,
    LeaveInput, LineInsuranceEdit, LineInsuranceInput, ParamSetInput, PayrollDeductionsEdit,
    PayrollDeductionsInput, PayrollLineEdit, PayrollLineInput, PayrollPayInput, PayrollPostInput,
    PayrollRunInput, PayrollSetting, PitAuthorizationInput, PitAuthorizationView, PitMonthsInput,
    PitMonthsView, PitSettlementView,
};
use vab_app::payroll::{
    EmployeeDetail, EmployeeView, InsuranceChangeView, LeaveView, ParamSetView, PayrollRunRow,
    PayrollRunView, PitYearRow,
};
use vab_app::policy::{PolicyInput, PolicyView};
use vab_app::ports::{VoucherRow, VoucherView};
use vab_app::prodcost::{
    ProdCostInput, ProdCostLine, ProdCostView, ProdOutputInput, ProdOutputView,
};
use vab_app::production::{
    OpeningWip, OpeningWipCheck, OpeningWipInput, OpeningWipLine, ProductionLine, ProductionOrder,
    ProductionOrderInput, ProductionStatusInput,
};
use vab_app::purchase::{
    AllocatedCost, InvoiceCandidate, InvoiceCandidateLine, InvoiceReceiptInput,
    InvoiceReceiptLineInput, InvoiceReceiptLineView, InvoiceReceiptView, OrderProgressRow,
    PayableInvoiceRow, PurchaseByBuyerRow, PurchaseCostAllocRow, PurchaseCostInput,
    PurchaseCostReconRow, PurchaseCostTarget, PurchaseCostView, PurchaseDetailRow,
    TransitArrivalInput, TransitArrivalLineInput, TransitArrivalLineView, TransitArrivalView,
    TransitOpenRow,
};
use vab_app::recurring::{
    RecurringDueView, RecurringFromVoucher, RecurringInput, RecurringInvoiceData,
    RecurringInvoiceInput, RecurringInvoiceTemplate, RecurringLineView, RecurringRunInput,
    RecurringRunInvoice, RecurringRunItem, RecurringRunView, RecurringView,
};
use vab_app::reports::VatRateView;
use vab_app::review::{ReviewItem, ReviewSignInput};
use vab_app::signers::{PrintHeader, ReportSigners};
use vab_app::stagecost::{
    StageCostCell, StageQtyInput, StageRouteInput, StageRouteView, StageRunInput, StageRunStep,
    StageRunView, StageStepInput, StageStepView,
};
use vab_app::stock::{
    CostingError, CostingRun, CostingRunView, StockCardLine, StockItemView, StockMoveView,
    StockReconciliationRow, StockSlipView, StockSummaryRow, StockTransferView, WarehouseView,
};
use vab_app::stock::{
    IssueLotInput, NewStockItemInput, NewWarehouseInput, StockCancelInput, StockIssueInput,
    StockLotView, StockOpeningInput, StockReceiptInput, StockTransferInput, StocktakeBatchInput,
    StocktakeInput, StocktakeView,
};
use vab_app::stock::{
    StockIssueSlipInput, StockReceiptSlipInput, StockSlipLineInput, StockTransferSlipInput,
};
use vab_app::stock_doc::{
    CostingChange, CostingLine, CostingRedoInput, CostingRedoView, CountMember,
    CountResolutionInput, CountResolutionLine, CountResolutionView, IssueSourceRow, NormInput,
    NormLine, NormView, ProvisionInput, ProvisionLineInput, ProvisionLineView, ProvisionView,
    StockAgingRow, StockCountInput, StockCountLineInput, StockCountLineView, StockCountView,
    StockDocAction, StockDocInput, StockDocLineInput, StockDocLineView, StockDocRow, StockDocView,
    StockLineSource, StockLinkLine, StockLinkView, StockLotBalance, StockOnHandRow,
    StockOrderInput, StockReasonInput, StockReasonView, StockTransitLine, StockTransitReceipt,
    StockTransitReceiveInput, StockTransitReceiveLine, StockTransitView,
};
use vab_app::suggest::{
    ConfirmedLink, FilledCell, MaybeLink, PortalStats, RelatedVoucher, SeenCell, SeenInput,
    SellerLine, SuggestAnswer, SuggestConfig, SuggestEvidence, SuggestField, SuggestHabit,
    SuggestLine, SuggestOption,
};
use vab_app::taxreturn::{
    TaxOverride, TaxOverrideChange, TaxOverrideList, TaxOverrideSave, TaxReturnFile, TaxReturnMeta,
    TaxReturnSave,
};
use vab_app::trade::{
    AdjustInput, AdjustLine, OffsetInput, PreCustomsCost, TradeDims, TradeInput, TradeInvoice,
    TradeLine,
};
use vab_app::trade::{AdjustView, TradeView};
use vab_app::vat::VatOffsetInput;
use vab_app::vat::VatOffsetView;
use vab_domain::account::{Account, AccountingObject};
use vab_domain::money::Currency;
use vab_domain::period::{FiscalYear, Period};
use vab_domain::{DimKind, Dims};
use vab_reports::cashbook::{CashBook, CashDay};
use vab_reports::dashboard::{
    CashAccount, CashPosition, Dashboard, DebtPosition, MonthPoint, PartnerAmount, PendingCounts,
};
use vab_reports::deposit::{
    DepositBook, DepositRest, DepositRow, DepositSummary, DepositSummaryRow,
};
use vab_reports::dimension::{DimensionAccountRow, DimensionGroup, DimensionReport};
use vab_reports::gtgt01::Gtgt01Form;
use vab_reports::kk05::Kk05Form;
use vab_reports::qtt05::QttForm;
use vab_reports::restate::{RestatedItem, RestatedRow, RestatedStatement, RestatementNote};
use vab_reports::tax_xml::{Pl031a, Pl031aRow};
use vab_reports::tndn03::Tndn03Form;
use vab_reports::vat::VatSummary;

#[derive(utoipa::ToSchema)]
#[allow(dead_code)]
struct ActionBody {
    #[schema(required = false)]
    reason: String,
    date: Option<String>,
}

#[derive(OpenApi)]
#[openapi(components(schemas(
    OkOut,
    MatchedOut,
    Tndn03Form,
    Pl031a,
    Pl031aRow,
    HealthOut,
    ActiveUserOut,
    ScheduleStopInput,
    StopPlanOut,
    StartInfoOut,
    LanInput,
    IconInput,
    ProbeInput,
    ProbeOut,
    SavedServer,
    ServersInput,
    ServerBackupOut,
    CreatedDataOut,
    BackupFileOut,
    BackupConfig,
    BackupConfigOut,
    BackupInfoOut,
    RestoreInPlaceInput,
    UploadChoiceInput,
    UploadRestoreOut,
    RestoreCopyInput,
    RestoreCopyOut,
    CreatedIdOut,
    ExchangeRateRow,
    VerifyOut,
    BackupOut,
    ShutdownOut,
    ImportedOut,
    OpeningImportedOut,
    EInvoicePreview,
    VouchersImportedOut,
    Kk05Form,
    QttForm,
    TaxReturnDetail,
    VatSummary,
    Gtgt01Form,
    AssetView,
    AssetDetail,
    AssetRunRecord,
    AssetOutput,
    AssetCountSummary,
    AssetCountView,
    AssetRunView,
    AssetReconciliationRow,
    UserRow,
    RoleRow,
    Account,
    AccountingObject,
    DimensionValue,
    DimensionReport,
    CashBookBalance,
    CashCancelInput,
    CashCountInput,
    CashCountView,
    DenomLine,
    PolicyInput,
    PolicyView,
    AssemblyCompleteInput,
    AssemblyInput,
    AssemblyLineInput,
    AssemblyLineView,
    AssemblyView,
    JobCostInput,
    JobCostRow,
    JobCostSummary,
    JobCostView,
    OrderCancelInput,
    OrderDocView,
    OrderInput,
    OrderLineInput,
    OrderLineView,
    OrderLinkInput,
    OrderUpdateInput,
    OrderView,
    UpdateAccountInput,
    CashBook,
    CashAccount,
    CashPosition,
    DebtPosition,
    Dashboard,
    MonthPoint,
    PartnerAmount,
    PendingCounts,
    CashDay,
    BankAccountRow,
    CatalogKind,
    CatalogListInput,
    CatalogListRow,
    CatalogListUpdate,
    CompanyInput,
    CompanyView,
    DataRev,
    ExtInput,
    ExtRow,
    NumberRuleCounter,
    NumberRuleUse,
    NumberRuleView,
    OpeningInvoiceLine,
    OpeningInvoiceRow,
    OpeningInvoicesInput,
    MergeInput,
    CurrencyInput,
    ClosingPair,
    ClosingRulesInput,
    ClosingRulesView,
    OrderProfitRow,
    VoucherDueInput,
    VoucherDueView,
    BranchView,
    BranchInput,
    BranchPick,
    VoucherBranchView,
    UserBranchesInput,
    UserBranchesView,
    PairRule,
    PairRuleInput,
    PairFinding,
    PairCheckInput,
    PairCheckLine,
    PostingPreview,
    PreviewLater,
    PreviewLine,
    CashItemView,
    CashItemInput,
    CashItemPick,
    VoucherCashItemView,
    CashItemSummaryRow,
    DimCategory,
    DimDetail,
    DimDetailInput,
    BudgetLine,
    DimBudget,
    DimBudgetInput,
    BudgetReportRow,
    BudgetReport,
    ProductionLine,
    ProductionOrder,
    ProductionOrderInput,
    ProductionStatusInput,
    OpeningWipLine,
    OpeningWipCheck,
    OpeningWip,
    OpeningWipInput,
    OpeningWipSaveInput,
    DeferredRevenueInput,
    DeferredMonth,
    DeferredRevenue,
    DeferredStatusInput,
    DeferredRunLine,
    DeferredRunView,
    DeferredRunRecord,
    DeferredCheck,
    LoanInstallment,
    LoanInput,
    LoanStatusInput,
    InterestSegment,
    LoanRate,
    LoanInterestLine,
    LoanInterestPick,
    LoanInterestInput,
    LoanInterestView,
    LoanVoucherInput,
    LoanVoucherView,
    LoanHistory,
    LoanCancelInput,
    CashFlowItem,
    CashBucket,
    CashAccountBalance,
    CashForecast,
    CashPlanInput,
    CashPlanView,
    OverheadInput,
    OverheadSource,
    OverheadTarget,
    OverheadView,
    OverheadWeight,
    StageCostCell,
    StageQtyInput,
    StageRouteInput,
    StageRouteView,
    StageRunInput,
    StageRunStep,
    StageRunView,
    StageStepInput,
    StageStepView,
    CustodyLine,
    CustodyInput,
    CustodyDoc,
    CustodyBalance,
    CustodyEntry,
    LoanContract,
    LoanPairCheck,
    LoanTermView,
    ContractStage,
    ContractInput,
    ContractStatusInput,
    StageProgress,
    Contract,
    ContractListView,
    FxIssueLine,
    FxIssueAdjust,
    FxIssueView,
    FxIssueRange,
    FxPick,
    FxPickInput,
    FxIssueSource,
    FxIssueSourceView,
    FxMethodInput,
    FxMethodView,
    MergeView,
    MergeBalance,
    MergeRef,
    UpdateStockItemInput,
    UpdateWarehouseInput,
    NewBankAccountInput,
    UpdateBankAccountInput,
    DepositBook,
    DepositRow,
    DepositSummary,
    DepositSummaryRow,
    DepositRest,
    DimensionGroup,
    DimensionAccountRow,
    NewDimensionInput,
    UpdateDimensionInput,
    DimKind,
    Dims,
    Currency,
    AuditRow,
    AuditPage,
    vab_app::input::ObjectSplitInput,
    vab_app::input::ObjectSplitPart,
    vab_app::input::ObjectSplitView,
    vab_app::bank::BankStmtBalance,
    vab_app::bank::BankStmtBalanceInput,
    crate::handlers_appsettings::KeepSessionOut,
    PartnerBalances,
    PartnerAging,
    DebtDoc,
    DebtDocs,
    DebtOffsetPair,
    DebtOffsetInput,
    DebtOffsetRow,
    SettlementPair,
    SettlementInput,
    SettlementView,
    ParamSetView,
    EmployeeView,
    EmployeeDetail,
    PayrollRunRow,
    PayrollRunView,
    PitYearRow,
    InsuranceChangeView,
    LeaveView,
    WarehouseView,
    StockItemView,
    StockMoveView,
    StockTransferView,
    StockSlipView,
    CostingRun,
    CostingError,
    CostingRunView,
    StockCardLine,
    StockSummaryRow,
    StockReconciliationRow,
    TradeView,
    AdjustView,
    AllocatedCost,
    InvoiceCandidate,
    InvoiceCandidateLine,
    InvoiceReceiptInput,
    InvoiceReceiptLineInput,
    InvoiceReceiptLineView,
    InvoiceReceiptView,
    OrderProgressRow,
    PayableInvoiceRow,
    PurchaseByBuyerRow,
    PurchaseCostAllocRow,
    PurchaseCostInput,
    PurchaseCostReconRow,
    PurchaseCostTarget,
    PurchaseCostView,
    PurchaseDetailRow,
    TransitArrivalInput,
    TransitArrivalLineInput,
    TransitArrivalLineView,
    TransitArrivalView,
    TransitOpenRow,
    VatOffsetView,
    vab_reports::statements::StatementResult,
    vab_reports::notes::NotesForm,
    vab_reports::notes_interim::InterimNotesForm,
    vab_reports::notes_text::NoteTextForm,
    vab_reports::vat::InvoiceList,
    vab_reports::vat::InvoiceRateTotal,
    vab_reports::vat::S61Book,
    vab_reports::trade_summary::PartyMonthSummary,
    vab_reports::trade_summary::PartyMonthRow,
    vab_reports::ledger_sets::LedgerSetBook,
    vab_reports::ledger_sets::SetSection,
    vab_reports::ledger_sets::SetSummary,
    vab_reports::export::TableExport,
    vab_reports::export::TableColumn,
    vab_reports::export::TableRow,
    vab_reports::management::MonthlyPnl,
    vab_reports::management::PnlRow,
    vab_reports::management::Compare,
    vab_reports::management::CompareRow,
    vab_reports::management::TwoWay,
    vab_reports::management::TwoWayRow,
    vab_reports::management::Cross,
    vab_reports::management::CrossHead,
    vab_reports::management::CrossRow,
    VatRateView,
    NoteTextCopied,
    InterimNotesCopied,
    StatementRunOut,
    StatementRunGet,
    vab_app::reports::StatementRunInfo,
    vab_reports::books::TrialBalance,
    vab_reports::books::Journal,
    vab_reports::books::LedgerBook,
    vab_reports::books::ObjectBook,
    vab_reports::drill::DetailReport,
    vab_app::drill::DebtInvoices,
    vab_reports::preclose::PreCloseReport,
    VoucherNoOut,
    OpeningOut,
    VoucherView,
    VoucherRow,
    vab_app::cancel::CancelCheck,
    vab_app::cancel::CancelledRow,
    vab_app::cancel::ConvertReport,
    vab_app::cancel::VoucherOwner,
    vab_app::cancel::CancelInfo,
    vab_app::cancel::CancelEffect,
    vab_app::cancel::CancelBlock,
    vab_app::cancel::ConvertItem,
    vab_app::cancel::ConvertDelta,
    vab_app::cancel::VoucherCopy,
    vab_app::cancel::TradeCopy,
    vab_app::cancel::HistoryRow,
    vab_app::cancel::ReversalInput,
    vab_app::cancel::VoucherLink,
    vab_app::cancel::BulkCopyInput,
    vab_app::cancel::BulkCopied,
    vab_app::cancel::BulkSkipped,
    vab_app::cancel::BulkCopyOut,
    Period,
    FiscalYear,
    LockResult,
    LockDateView,
    LockDateInput,
    LockDateResult,
    crate::handlers_ext101h::LockDateCheck,
    crate::handlers_ext101h::LockFinding,
    FxPreview,
    FxRun,
    FxCancelOut,
    ClosingPreview,
    ClosingRun,
    ClosingCancelInput,
    ClosingCancelOut,
    OpeningView,
    OpeningViewLine,
    OpeningStockLine,
    OpeningCheck,
    YearCloseResult,
    DataFileOut,
    RulePackageOut,
    LoginOut,
    MeOut,
    GrantOut,
    CreateDataInput,
    LoginBody,
    ChangePw,
    NewUserInput,
    UpdateUser,
    TempPasswordOut,
    AppSettingView,
    AppSettingInput,
    GdtAccountView,
    GdtAccountInput,
    GridPage,
    GridTotals,
    ViewTemplateView,
    ViewTemplateInput,
    ViewTemplateVersion,
    ViewDefaultInput,
    VatPeriodChange,
    VatPeriodView,
    VatPeriodInput,
    RoleBody,
    NewAccountInput,
    ActiveBody,
    NewObjectInput,
    UpdateObjectInput,
    ObjectExpected,
    ObjectRolesInput,
    RateBody,
    RuleBody,
    OpeningBody,
    OpeningLineInput,
    DateBody,
    RangeBody,
    VoucherInput,
    RenumberInput,
    VoucherLineInput,
    NewWarehouseInput,
    NewStockItemInput,
    StockOpeningInput,
    StockReceiptInput,
    StockIssueInput,
    StockTransferInput,
    StockSlipLineInput,
    StockReceiptSlipInput,
    StockIssueSlipInput,
    StockTransferSlipInput,
    StocktakeInput,
    StocktakeBatchInput,
    StocktakeView,
    CostingItemsBody,
    StockTransitLine,
    StockTransitReceipt,
    StockTransitView,
    StockTransitReceiveLine,
    StockTransitReceiveInput,
    StockReasonView,
    StockReasonInput,
    StockDocLineInput,
    StockDocInput,
    StockDocAction,
    StockDocRow,
    StockDocLineView,
    StockDocView,
    StockLineSource,
    StockLinkLine,
    StockLinkView,
    IssueSourceRow,
    StockOrderInput,
    StockOnHandRow,
    CostingLine,
    CostingRedoInput,
    CostingChange,
    CostingRedoView,
    StockAgingRow,
    StockLotBalance,
    CountMember,
    StockCountLineInput,
    StockCountInput,
    StockCountLineView,
    StockCountView,
    CountResolutionView,
    CountResolutionLine,
    CountResolutionInput,
    ProvisionLineView,
    ProvisionView,
    ProvisionLineInput,
    ProvisionInput,
    NormLine,
    NormInput,
    NormView,
    IssueLotInput,
    StockLotView,
    StockCancelInput,
    CostingBody,
    TradeInput,
    TradeInvoice,
    TradeLine,
    TradeDims,
    SellerLine,
    FilledCell,
    SeenInput,
    SeenCell,
    SuggestAnswer,
    SuggestConfig,
    SuggestLine,
    SuggestField,
    SuggestOption,
    SuggestEvidence,
    SuggestHabit,
    RelatedVoucher,
    MaybeLink,
    PortalStats,
    ConfirmedLink,
    OffsetInput,
    PreCustomsCost,
    AdjustInput,
    AdjustLine,
    TaxReturnSave,
    TaxReturnFile,
    TaxOverride,
    TaxOverrideChange,
    TaxOverrideList,
    TaxOverrideSave,
    NoteTextSave,
    InterimNoteTextSave,
    NoteTextCopy,
    InterimNoteTextCopy,
    TaxReturnMeta,
    AdvanceDifferenceInput,
    AdvanceEmployee,
    AdvanceItemInput,
    AdvanceOpenItem,
    AdvanceOpenView,
    AdvanceSettlementInput,
    AdvanceSettlementItem,
    AdvanceSettlementView,
    ExpenseLine,
    LineInvoice,
    ReasonInput,
    AllocBasisRow,
    AllocCostInput,
    AllocCostView,
    AllocLineView,
    AllocRatio,
    AllocReport,
    AllocReportRow,
    AllocSource,
    CostAllocInput,
    CostAllocUpdateInput,
    CostAllocView,
    ComparativeFigure,
    ComparativeForm,
    ComparativeInput,
    ComparativePart,
    ComparativeRow,
    ComparativeSetInfo,
    RetroInput,
    RetroLineView,
    RetroView,
    RestatedItem,
    RestatedRow,
    RestatedStatement,
    RestatementNote,
    RecurringInvoiceTemplate,
    RecurringInvoiceData,
    RecurringInvoiceInput,
    RecurringRunInvoice,
    RecurringInput,
    RecurringFromVoucher,
    RecurringRunInput,
    RecurringView,
    RecurringLineView,
    RecurringDueView,
    RecurringRunView,
    RecurringRunItem,
    NewAssetInput,
    AssetUpdateInput,
    AssetRunInput,
    AssetDisposeInput,
    AssetDisposeDeal,
    AssetUpgradeInput,
    AssetIncreaseInput,
    AssetIncrease,
    AssetRevalueInput,
    AssetOutputInput,
    AssetCountInput,
    AssetCountLineInput,
    AssetCountExtraInput,
    VatOffsetInput,
    CitSetting,
    CashControl,
    ReportSigners,
    PrintHeader,
    ReviewItem,
    ReviewSignInput,
    CitAdjustmentInput,
    CitAdjustmentView,
    CitRunInput,
    CitRunView,
    BankBatchInput,
    BankBatchResult,
    BankBatchSkip,
    BankBookRef,
    BankGroupInput,
    BankRuleInput,
    BankRuleView,
    BankSuggestion,
    BankVoucherInput,
    BankVoucherLine,
    BankVoucherResult,
    BankAutoInput,
    BankBookLine,
    BankImportInput,
    BankImportResult,
    BankLineInput,
    BankMatchInput,
    BankRecView,
    BankStmtView,
    BankUnmatchInput,
    ProdCostInput,
    ProdCostLine,
    ProdCostView,
    ProdOutputInput,
    ProdOutputView,
    CitLossUse,
    PayrollSetting,
    ParamSetInput,
    EmployeeInput,
    EmployeeEdit,
    DependentInput,
    PayrollRunInput,
    LeaveInput,
    PayrollLineInput,
    PayrollLineEdit,
    DeductionInput,
    PayrollDeductionsInput,
    PayrollDeductionsEdit,
    LineInsuranceInput,
    LineInsuranceEdit,
    AdvanceCashInput,
    AdvanceRegister,
    AdvanceRow,
    AdvanceVoucherView,
    PayrollPayInput,
    PayrollPostInput,
    AttendanceInput,
    AttendanceView,
    PitSettlementView,
    PitAuthorizationInput,
    PitAuthorizationView,
    PitMonthsInput,
    PitMonthsView,
    InsuranceReport,
    ActionBody,
    ConvIn,
    FileIn,
    MemoryIn,
    SettingIn,
    TurnIn,
    FromConvIn,
    SkillIn,
    StatusIn,
    ItemMapIn,
    LoginIn,
    SyncIn,
    BookedIn,
    DraftFromIn,
    DsInvoice,
    KeyIn,
    QueryIn,
    SkipIn,
    SuggestIn,
    TvanIn
)))]
struct ApiSchemas;

pub fn component_schemas() -> serde_json::Value {
    let components = ApiSchemas::openapi()
        .components
        .expect("the schemas are registered above");
    let mut all = serde_json::to_value(components.schemas).expect("schemas serialise");
    crate::schemas_fx_reval::add_to(&mut all);
    all
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    #[test]
    fn schema_type_names_are_unique_across_the_workspace() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut seen: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut stack = vec![crates];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    if name != "target" && name != "tests" && name != "node_modules" {
                        stack.push(p);
                    }
                } else if name.ends_with(".rs") {
                    let src = std::fs::read_to_string(&p).unwrap();
                    let mut derives = false;
                    for line in src.lines() {
                        let l = line.trim_start();
                        if l.starts_with("#[derive(")
                            || l.starts_with("#[cfg_attr(feature = \"openapi\", derive(")
                        {
                            derives |= l.contains("ToSchema");
                        } else if let Some(rest) = l
                            .strip_prefix("pub struct ")
                            .or_else(|| l.strip_prefix("pub enum "))
                            .or_else(|| l.strip_prefix("pub(crate) struct "))
                            .or_else(|| l.strip_prefix("pub(crate) enum "))
                        {
                            if derives && !rest.starts_with('$') {
                                let n: String = rest
                                    .chars()
                                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                                    .collect();
                                seen.entry(n).or_default().push(p.display().to_string());
                            }
                            derives = false;
                        } else if !l.starts_with("#[") && !l.starts_with("///") && !l.is_empty() {
                            derives = false;
                        }
                    }
                }
            }
        }
        let dup: Vec<_> = seen.iter().filter(|(_, v)| v.len() > 1).collect();
        assert!(dup.is_empty(), "schema type names declared twice: {dup:#?}");
        assert!(
            seen.len() > 100,
            "the scan found only {} schema types",
            seen.len()
        );
    }
}
