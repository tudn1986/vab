import type { FilledCell, SellerLine, SugAnswer } from "./suggest";
import type { LinkView } from "./stockdoc";

export interface DataFile {
  code: string; name: string; file: string; created_at: string;
  size_bytes?: number | null; modified_at?: number | null; last_backup_at?: number | null;
}
export interface LoginOut { token: string; user_id: string; username: string; display_name: string; is_admin: boolean; must_change_password: boolean }
export interface Me { user_id: string; username: string; display_name: string; is_admin: boolean; self_posting: boolean; data: string; grants: { function: string; actions: number }[]; all_branches?: boolean }

export type AccountKind = "asset" | "liability" | "equity" | "revenue" | "expense" | "result_determination";
export type ObjectKind = "customer" | "supplier" | "employee" | "internal_unit" | "other";
export interface Account {
  id: string; code: string; name: string; parent: string | null; level: number; kind: AccountKind;
  nature: "debit" | "credit" | "both"; is_contra: boolean; is_system: boolean; active: boolean;
  object_kind: ObjectKind | null; track_fx: boolean; dim_required?: string[];
}
export interface AccObject { id: string; code: string; name: string; kind: ObjectKind; tax_code: string; address: string; active: boolean; roles?: { role: ObjectKind; active: boolean }[] }

export type VoucherStatus = "draft" | "submitted" | "approved" | "posted" | "cancelled";
export interface VoucherRow { id: string; voucher_type: string; voucher_no: string; voucher_date: string; posting_date: string; memo: string; status: VoucherStatus; total: number }
export interface VoucherLineIn {
  debit_code?: string | null; credit_code?: string | null; debit_object?: string | null; credit_object?: string | null;
  amount?: number | null; memo: string;
  original?: number | null;
  dims?: Record<string, string | null>;
}
export interface VoucherIn {
  voucher_type: string; voucher_no?: string | null; voucher_date: string; posting_date: string; memo: string;
  object_id?: string | null; version?: number | null; cash_functional?: boolean; lines: VoucherLineIn[];
  currency?: string | null; exchange_rate?: string | null; rate_reason?: string;
  cash_item?: string | null;
}
export interface VoucherLine { debit_account: string; credit_account: string; amount: { amount: number; foreign?: { currency: string; original: number; rate: string; manual: boolean; advance?: boolean } | null }; debit_object: string | null; credit_object: string | null; memo: string; dims?: Record<string, string | null> }
export interface Voucher {
  id: string; voucher_type: string; voucher_no: string; voucher_date: string; posting_date: string; memo: string;
  object_id: string | null; status: VoucherStatus; version: number; cash_functional?: boolean; lines: VoucherLine[]; created_at: string;
  currency?: string | null; exchange_rate?: string | null;
}
export interface Currency { code: string; name: string; minor_units: number; conversion?: string; active: boolean }
export interface VoucherView {
  voucher: Voucher; allowed_actions: string[]; warnings: { message_vi?: string; message?: string }[];
  flags?: VoucherFlag[];
  pending_account?: string | null;
  rate_reason?: string;
  unposted?: boolean;
  owner?: { module: string; label: string; screen: string; run: boolean } | null;
  cancel?: { cancelled_no: string; cancelled_at: string; cancelled_by: string; reason: string } | null;
  reversal_of?: VoucherLink | null;
  reversed_in?: VoucherLink | null;
}
export interface VoucherLink { id: string; voucher_no: string; voucher_type: string; posting_date: string }
export interface BulkCopyOut { created: { from_no: string; id: string; voucher_no: string }[]; skipped: { voucher_no: string; reason: string }[] }

export interface JournalRow {  kind?: string; entry_no: number; posting_date: string; voucher_no: string | null; voucher_id?: string | null; voucher_type?: string | null; voucher_date: string | null; memo: string; account_code: string; debit: number; credit: number }
export interface Journal { from: string; to: string; rows: JournalRow[]; total_debit: number; total_credit: number }
export interface LedgerRow { entry_no: number; posting_date: string; voucher_no: string | null; voucher_id?: string | null; voucher_type?: string | null; memo: string; account_code: string; contra_code: string | null; debit: number; credit: number }
export interface LedgerBook { account: string; from: string; to: string; open_debit: number; open_credit: number; period_debit: number; period_credit: number; close_debit: number; close_credit: number; rows: LedgerRow[] }
export interface TbAmounts { open_debit: number; open_credit: number; period_debit: number; period_credit: number; close_debit: number; close_credit: number }
export interface TbRow extends TbAmounts { code: string; name: string; level: number }
export interface TrialBalance { from: string; to: string; balanced: boolean; rows: TbRow[]; totals: TbAmounts }
export interface StatementRow {
  code: string; name: string; level: number; values: number[]; hidden: boolean;
  formula?: string;
  trace?: { kind: string; func?: string; account?: string; exclude?: string[]; only?: string[]; code?: string; values: number[] }[];
}
export interface StatementResult { code: string; name: string; columns: string[]; rows: StatementRow[]; checks: { name?: string; ok?: boolean; message?: string }[]; review_status: string; from: string; to: string;  simulated?: string }
export interface Dashboard {
  as_of: string;
  cash: { total: number; accounts: { code: string; balance: number }[]; negative: boolean };
  receivable: { total: number; partners: number; top: { name?: string; code?: string; amount?: number }[]; opposite: number };
  payable: { total: number; partners: number; top: { name?: string; code?: string; amount?: number }[]; opposite: number };
  months: { month: string; revenue: number; expense: number; profit: number }[];
  pending: { draft: number; submitted: number; approved: number };
}

export type TradeKind = "purchase" | "sale";
export interface TradeView {
  voucher_id: string; voucher_no: string; kind: TradeKind; date: string; partner: string; invoice_no: string;
  net_amount: number; vat_amount: number; gross_amount: number; settlement: string; settlement_account?: string; stock_moves: number[]; active: boolean;
  status?: "draft" | "posted" | "cancelled" | string;
  currency?: string;
  deliverer?: string; buyer?: string; buyer_name?: string; attachments?: string; reference?: string;
  invoice_late?: boolean; invoice_receipt_no?: string; allocated_costs?: AllocatedCost[];
  doc_type?: string; invoice_mode?: string; payment_method?: string;
  issued?: LinkView[]; link_notes?: string[];
  warnings?: { code: string; message: string }[];
  unseen_cells?: number;
}
export interface TradeLineIn {
  item?: string | null; warehouse?: string | null; qty?: string | null; unit?: string | null; unit_price?: string | null;
  account?: string | null; amount: number; vat_code?: string | null; vat_amount?: number | null; non_deductible?: boolean | null;
  mode?: "stock" | "direct" | "transit" | null; stock_account?: string | null; description?: string;
  dims?: { department?: string | null; expense_item?: string | null; project?: string | null; contract?: string | null; cost_object?: string | null; statistic?: string | null };
  discount?: number | null; original?: number | null;
  import_duty?: number | null; excise_duty?: number | null; env_duty?: number | null;
  import_vat_code?: string | null; import_vat_amount?: number | null;
  antidumping_duty?: number | null; antidumping_account?: string | null; unreasonable?: boolean | null;
  lot_no?: string; expiry?: string | null;
  cogs_account?: string | null; vat_account?: string | null;
  seller?: SellerLine | null; filled?: FilledCell[];
}
export interface TradeInvoiceIn { form_no: string; series: string; number: string; date: string; kind?: string }
export interface TradeCostIn {
  description: string; amount: number; partner?: string | null; counter_account?: string | null;
  allocate?: "value" | "qty" | null; invoice?: TradeInvoiceIn | null; vat_code?: string | null; vat_amount?: number | null;
}
export interface PreCustomsCostIn {
  description: string; partner: string; currency?: string | null; exchange_rate?: string | null; rate_reason?: string; original?: number | null;
  amount?: number; allocate?: string | null;
}
export interface TradeIn {
 cash_functional?: boolean;
  voucher_no?: string | null;
  date: string; partner: string; settlement: string; memo: string;
  invoice: TradeInvoiceIn | null;
  lines: TradeLineIn[];
  vat_reason?: string | null; settlement_account?: string | null; settlement_object?: string | null;
  currency?: string | null; exchange_rate?: string | null; rate_reason?: string;
  customs?: TradeInvoiceIn | null; costs?: TradeCostIn[]; pre_costs?: PreCustomsCostIn[];
  deliverer?: string; buyer?: string | null; attachments?: string; reference?: string;
  doc_type?: string | null; invoice_mode?: string | null; payment_method?: string | null; customs_rate?: string | null;
  accept_duplicate?: string | null;
}
export interface VatRate { code: string; name: string; percent: string;  valid_to?: string }
export interface StockItem { code: string; name: string; unit: string; method: string; inventory_account: string; cogs_account: string; active: boolean;  has_moves?: boolean }
export interface Warehouse { code: string; name: string; active: boolean }
export interface StockSummaryRow {
  item: string; item_name: string; unit: string; warehouse: string; method: string;
  opening_qty: string; opening_amount: number; in_qty: string; in_amount: number; out_qty: string; out_amount: number;
  closing_qty: string; closing_amount: number; provisional: boolean; account?: string; error?: string;
}
export interface StockCardLine {
  id: number; item: string; warehouse: string; date: string; kind: string; qty: string; amount: number | null;
  voucher_id: string | null; costed_voucher_id: string | null; memo: string; running_qty: string; voucher_no?: string; contra_account?: string;
  adjust_of?: number | null; transit_of?: number | null; inventory_account?: string;
  doc_no?: string; doc_id?: number | null;
}
export interface CostingRun { to_date: string; voucher_id: string | null; issues_costed: number; total_cost: number; transfers_costed: number; transfer_value: number; items: { item: string; warehouse: string; issues: number; cost: number; transfers: number; transfer_cost: number }[]; pulled_in?: string[] }
export interface CostingRunView { voucher_id: string; voucher_no: string; date: string; issues: number; total_cost: number }
export interface StockRecon { account: string; ledger: number; sub_ledger: number; difference: number; uncosted_issues: number }
export interface Stocktake { id: number; date: string; item: string; warehouse: string; book_qty: string; counted_qty: string; diff_qty: string; memo: string; amount?: number | null; move_id?: number | null }
export interface PartnerBalanceRow { object_code: string; object_name: string; object_kind: string; opening_debit: number; opening_credit: number; debit: number; credit: number; closing_debit: number; closing_credit: number; group_code?: string; group_name?: string;  fc?: { opening: number; debit: number; credit: number; closing: number } | null }
export interface PartnerBalances { account: string; from: string; to: string; rows: PartnerBalanceRow[]; total: PartnerBalanceRow }
export interface AgingRow { object_code: string; object_name: string; buckets: number[]; open: number; unapplied: number; original?: number | null }
export interface PartnerAging { account: string; as_of: string; owed_side: string; basis?: string; labels: string[]; rows: AgingRow[]; total: AgingRow;  unassigned?: number }
export interface InvoiceRow { posting_date: string; voucher_no: string; voucher_id?: string | null; invoice_date: string; form_no: string; series: string; number: string; party_tax_code: string; party_name: string; vat_code: string; base: number; vat: number }
export interface InvoiceList { direction: string; from: string; to: string; rows: InvoiceRow[]; total_base: number; total_vat: number; ledger_vat: number; difference: number }
export interface VatSummary {
  from: string; to: string; rows: { vat_code: string; output_base: number; output_vat: number; input_base: number; input_vat: number }[];
  output_base: number; output_vat: number; input_base: number; input_vat: number; carried_in: number; deductible: number; payable: number; carry_forward: number;
  offset_in_period: number; ledger_payable: number; ledger_deductible: number; review: string;
}
export interface FormCell { code: string; amount: number; source: string; editable: boolean; overridden: boolean; unit?: string }
export interface Gtgt01Row { stt: string; label: string; kind: string; formula: string; value?: FormCell | null; tax?: FormCell | null }
export interface Gtgt01Form { from: string; to: string; form: string; form_name: string; period_kind: string; period_label: string; rows: Gtgt01Row[]; warnings: string[]; review: string }
export interface Tndn03Row { stt: string; label: string; kind: string; formula: string; cell?: FormCell | null }
export interface Tndn03Form { year: number; from: string; to: string; form: string; form_name: string; rows: Tndn03Row[]; losses: { year: number; amount: number; used_before: number; used_now: number; remaining: number; last_year: number }[]; warnings: string[]; review: string }
export interface VatOffsetView { id: number; from: string; to: string; amount: number; payable_after: number; carry_forward_after: number; voucher_no: string | null; active: boolean; reason?: string | null }
export interface TaxReturnMeta { id: number; kind: string; from: string; to: string; label: string; status: string; headline_label: string; headline_amount: number; note: string; filed_date: string | null; filed_ref: string; created_by: string; created_at: string; updated_at: string }

export interface OpeningViewLine { account_id: string; account_code: string; account_name: string; side: "debit" | "credit"; amount: number; object_id: string | null; object_code: string | null; object_name: string | null; currency: string | null; original: number | null; rate: string | null; balancing: boolean }
export interface OpeningStockLine { move_id: number; item_code: string; item_name: string; warehouse_code: string; lot: string | null; qty: string; amount: number; account_code: string }
export interface OpeningCheck { key: string; label: string; left: number; right: number; difference: number }
export interface OpeningView { date: string; entry_no: number | null; lines: OpeningViewLine[]; debit_total: number; credit_total: number; has_postings: boolean; stock: OpeningStockLine[]; checks: OpeningCheck[]; version?: number | null }
export interface OpeningRemoved { account_code: string; object_code: string; object_name: string; side: "debit" | "credit"; amount: number; currency: string | null; original: number | null }
export interface OpeningAffected { voucher_no: string; date: string; currency: string; fx_difference: number }
export interface OpeningResult { removed?: OpeningRemoved[]; affected?: OpeningAffected[]; entry_no: number; difference: number; difference_account: string | null; warnings: string[]; preview: boolean; replace: string; replaced_lines: number; kept_lines: number; new_lines: number; old_debit: number; old_credit: number; new_debit: number; new_credit: number }

export interface DraftLine {
  description: string; seller_item_code: string; unit: string; qty: string; unit_price: string; amount: number; vat_code: string;
  vat_amount: number | null; item: string | null; item_basis: string; warehouse: string | null; account: string | null;
  discount?: number;
}
export interface TradeDraft {
  inbox_id: number; kind: string; source: string; date: string | null; partner: string | null; partner_name: string; partner_tax_code: string;
  seller_tax_code: string; form_no: string; series: string; number: string; memo: string; lines: DraftLine[];
  total_net: number | null; total_vat: number | null; total_gross: number | null; warnings: string[];
  decrease?: boolean; doc_kind?: string; invoice_status?: string; currency?: string; fx_rate?: string;
  suggest?: string; answer?: SugAnswer;
}

export interface DebtDoc { doc_ref: string; account: string; object_code: string; date: string; due_date: string; voucher_no: string; voucher_type: string; invoice_no: string; memo: string; amount: number; offset: number; open: number;  currency?: string | null; original?: number | null; open_original?: number | null }
export interface DebtDocs { account: string; object_code: string; object_name: string; as_of: string; owed_side: string; raises: DebtDoc[]; settles: DebtDoc[] }
export interface OffsetRow { id: number; account: string; object_code: string; date: string; raise_ref: string; raise_no: string; raise_date: string; settle_ref: string; settle_no: string; settle_date: string; amount: number; valid: boolean; created_by: string }

export interface AllocatedCost { voucher_id: string; voucher_no: string; date: string; amount: number }
export interface InvoiceCandidateLine { line_no: number; description: string; item: string; unit: string; qty: string; account: string; amount: number; original?: number | null; suggested_vat_code: string }
export interface InvoiceCandidate { voucher_id: string; voucher_no: string; date: string; partner: string; partner_name: string; net_amount: number; currency?: string; exchange_rate?: string; lines: InvoiceCandidateLine[] }
export interface InvoiceReceiptLineIn { voucher_id: string; line_no: number; vat_code: string; vat_amount?: number | null; non_deductible?: boolean | null }
export interface InvoiceReceiptIn {
  date: string; partner: string; invoice: TradeInvoiceIn; sources: string[]; lines: InvoiceReceiptLineIn[];
  vat_reason?: string | null; settlement: string; settlement_account?: string | null; memo: string; exchange_rate?: string | null;
}
export interface InvoiceReceiptLineView { source_voucher_id: string; source_voucher_no: string; line_no: number; description: string; item: string; account: string; amount: number; vat_code: string; vat_amount: number; non_deductible: boolean }
export interface InvoiceReceiptView {
  voucher_id: string; voucher_no: string; date: string; partner: string; partner_name: string; form_no: string; series: string; number: string;
  invoice_date: string; net_amount: number; vat_amount: number; gross_amount: number; settlement: string; source_nos: string[];
  lines: InvoiceReceiptLineView[]; active: boolean; currency?: string; exchange_rate?: string; vat_original?: number | null;
}
export interface TransitOpenRow {
  move_id: number; voucher_id: string; voucher_no: string; date: string; partner: string; partner_name: string; item: string; item_name: string; unit: string;
  warehouse: string; account: string; qty: string; arrived_qty: string; remaining_qty: string; value: number; arrived_value: number; remaining_value: number;
}
export interface TransitArrivalIn { date: string; memo: string; lines: { receipt_move_id: number; qty: string; warehouse: string; inventory_account?: string | null }[] }
export interface TransitArrivalLineView {
  line_no: number; transit_move_id: number; source_voucher_no: string; item: string; qty: string; amount: number; from_account: string; warehouse: string;
  account: string; issue_move_id?: number | null; receipt_move_id?: number | null;
}
export interface TransitArrivalView { voucher_id: string; voucher_no: string; date: string; memo: string; amount: number; lines: TransitArrivalLineView[]; active: boolean }
export type CostAllocate = "value" | "qty" | "manual";
export interface PurchaseCostIn {
  date: string; partner: string; description: string; amount: number; invoice?: TradeInvoiceIn | null; vat_code?: string | null; vat_amount?: number | null;
  non_deductible?: boolean | null; vat_reason?: string | null; settlement: string; settlement_account?: string | null; allocate: CostAllocate;
  targets: { voucher_id: string; amount?: number | null }[]; memo: string;
  currency?: string | null; exchange_rate?: string | null; rate_reason?: string; original?: number | null;
}
export interface PurchaseCostAlloc {
  target_voucher_id: string; target_voucher_no: string; target_move_id: number; item: string; warehouse: string; account: string; qty: string;
  value: number; amount: number; adjust_move_id?: number | null;
}
export interface PurchaseCostView {
  voucher_id: string; voucher_no: string; date: string; partner: string; partner_name: string; description: string; amount: number; vat_amount: number;
  allocated: number; allocate: string; invoice_no: string; settlement: string; allocations: PurchaseCostAlloc[]; active: boolean;
  currency?: string; original?: number | null; origin_no?: string;
}
export interface PurchaseDetailRow {
  kind: string; date: string; voucher_no: string; invoice_date: string; invoice_no: string; partner: string; partner_name: string; buyer: string;
  item: string; item_name: string; unit: string; qty: string; unit_price: string; amount: number; discount: number; return_qty: string;
  return_amount: number; reduction: number; vat_amount: number;
}
export interface PurchaseByBuyerRow { buyer: string; buyer_name: string; item: string; item_name: string; unit: string; qty: string; amount: number; discount: number; return_amount: number; reduction: number; net: number }
export interface PayableInvoiceRow { partner: string; partner_name: string; date: string; voucher_no: string; invoice_no: string; due_date: string; amount: number; paid: number; open: number; overdue_days: number }
export interface OrderProgressRow {
  order_no: string; date: string; due_date: string; partner: string; partner_name: string; status: string; line_no: number; item: string; description: string;
  unit: string; qty: string; amount: number; received_qty: string; received_amount: number; remaining_qty: string; remaining_amount: number; overdue: boolean;
}
export interface PurchaseCostReconRow { kind: string; voucher_id: string; voucher_no: string; date: string; partner: string; amount: number; allocated: number; difference: number }
export interface VoucherCopyOut {
  input: Omit<VoucherIn, "lines"> & { lines: (VoucherLineIn & { debit_account?: string | null; credit_account?: string | null })[] };
  copied_from: string; copied_from_no: string; cash_item: string | null; notes: string[];
}
export interface TradeCopyOut { kind: "purchase" | "sale"; input: TradeIn; copied_from: string; copied_from_no: string; notes: string[] }

export interface Versioned { version?: number }
export interface ExpectedVersion { expected_version?: number | null }
export interface VoucherFlag { kind: "pending_account" | "vat_rate_expired"; detail: string }
export interface UserBranches { all_branches?: boolean; branches?: string[] }
export interface EmployeePitYear {
  year: number; months_elsewhere?: number; income_elsewhere?: number; tax_elsewhere?: number; confirmed_months?: number | null;
}
export interface AdjustSource {
  source_voucher_id?: string | null; source_line?: number | null; currency?: string; exchange_rate?: string | null;
  original_amount?: number | null; vat_manual?: number | null;
}
