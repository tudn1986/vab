use super::*;
use std::collections::BTreeMap;

pub(crate) struct Notes {
    facts: NoteFacts,
    years: BTreeMap<i32, Vec<NoteTextRow>>,
    interim: (String, Vec<NoteTextRow>),
}

impl Db {
    pub async fn note_snapshot(&self, actor: &Actor, to: Date) -> Result<LedgerSnapshot, AppError> {
        let facts = NoteSource::note_facts(self, actor).await?;
        let day = format_date(to);
        let interim = NoteSource::list_interim_note_texts(self, actor, &day).await?;
        let mut years = BTreeMap::new();
        for y in to.year() - 2..=to.year() + 1 {
            years.insert(y, NoteSource::list_note_texts(self, actor, y).await?);
        }
        let mut snap = self.ledger_snapshot_for(actor).await?;
        snap.notes = Some(Notes {
            facts,
            years,
            interim: (day, interim),
        });
        Ok(snap)
    }
}

impl LedgerSnapshot {
    fn notes(&self) -> Result<&Notes, AppError> {
        self.notes
            .as_ref()
            .ok_or_else(|| AppError::internal("ảnh chụp sổ không kèm chữ thuyết minh"))
    }
}

impl NoteSource for LedgerSnapshot {
    async fn note_facts(&self, _actor: &Actor) -> Result<NoteFacts, AppError> {
        Ok(self.notes()?.facts.clone())
    }
    async fn list_note_texts(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<Vec<NoteTextRow>, AppError> {
        self.notes()?
            .years
            .get(&year)
            .cloned()
            .ok_or_else(|| AppError::internal(format!("chưa đọc chữ thuyết minh năm {year}")))
    }
    async fn list_interim_note_texts(
        &self,
        _actor: &Actor,
        to: &str,
    ) -> Result<Vec<NoteTextRow>, AppError> {
        let (day, rows) = &self.notes()?.interim;
        if day == to {
            Ok(rows.clone())
        } else {
            Err(AppError::internal(format!("chưa đọc chữ thuyết minh {to}")))
        }
    }
}

impl LedgerRead for Db {
    async fn accounts(&self) -> Result<Vec<AccountNode>, AppError> {
        self.ledger_snapshot().await?.accounts().await
    }
    async fn account_movements(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<AccountMovement>, AppError> {
        self.ledger_snapshot()
            .await?
            .account_movements(from, to, include_voided)
            .await
    }
    async fn object_movements(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<AccountMovement>, AppError> {
        self.ledger_snapshot()
            .await?
            .object_movements(from, to, include_voided)
            .await
    }
    async fn journal_lines(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<JournalLine>, AppError> {
        self.ledger_snapshot()
            .await?
            .journal_lines(from, to, include_voided)
            .await
    }
    async fn opening_net(
        &self,
        prefix: &str,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<i64, AppError> {
        self.ledger_snapshot()
            .await?
            .opening_net(prefix, from, to, include_voided)
            .await
    }
    async fn ledger_lines(
        &self,
        prefix: &str,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<LedgerLine>, AppError> {
        self.ledger_snapshot()
            .await?
            .ledger_lines(prefix, from, to, include_voided)
            .await
    }
    async fn object_lines(
        &self,
        prefix: &str,
        object_code: Option<&str>,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<ObjectLine>, AppError> {
        self.ledger_snapshot()
            .await?
            .object_lines(prefix, object_code, to, include_voided)
            .await
    }

    async fn long_term_objects(&self) -> Result<Vec<ObjectId>, AppError> {
        self.ledger_snapshot().await?.long_term_objects().await
    }
    async fn account_term_classes(&self) -> Result<Vec<(String, String)>, AppError> {
        self.ledger_snapshot().await?.account_term_classes().await
    }
    async fn loan_plans(&self, asof: Date) -> R<Vec<vab_app::loans::LoanPair>> {
        self.ledger_snapshot().await?.loan_plans(asof).await
    }
    async fn fx_turnover(&self, from: Date, to: Date) -> Result<Vec<CodeTurnover>, AppError> {
        self.ledger_snapshot().await?.fx_turnover(from, to).await
    }
    async fn cash_item_turnover(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Vec<vab_app::cash_item::CashItemTurnover>, AppError> {
        self.ledger_snapshot()
            .await?
            .cash_item_turnover(from, to)
            .await
    }
    async fn disposal_turnover(&self, from: Date, to: Date) -> Result<Vec<CodeTurnover>, AppError> {
        self.ledger_snapshot()
            .await?
            .disposal_turnover(from, to)
            .await
    }
    async fn retro_effects(&self) -> R<Vec<vab_app::comparative::RetroEffect>> {
        self.ledger_snapshot().await?.retro_effects().await
    }
    async fn comparative_figures(
        &self,
        statement: &str,
        from: Date,
        to: Date,
    ) -> R<Vec<vab_app::comparative::ComparativeFigure>> {
        self.ledger_snapshot()
            .await?
            .comparative_figures(statement, from, to)
            .await
    }
    async fn code_balances(&self, asof: Date) -> Result<Vec<CodeBalance>, AppError> {
        self.ledger_snapshot().await?.code_balances(asof).await
    }
    async fn opening_code_balances(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Vec<CodeBalance>, AppError> {
        self.ledger_snapshot()
            .await?
            .opening_code_balances(from, to)
            .await
    }
    async fn code_turnover(&self, from: Date, to: Date) -> Result<Vec<CodeTurnover>, AppError> {
        self.ledger_snapshot().await?.code_turnover(from, to).await
    }
    async fn account_names(&self) -> Result<Vec<(String, String)>, AppError> {
        self.ledger_snapshot().await?.account_names().await
    }
    async fn dimension_turnover(
        &self,
        kind: DimKind,
        prefix: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<DimensionTurnover>, AppError> {
        self.ledger_snapshot()
            .await?
            .dimension_turnover(kind, prefix, from, to)
            .await
    }
    async fn dimension_cross(
        &self,
        row: DimKind,
        col: DimKind,
        prefix: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<DimensionCross>, AppError> {
        self.ledger_snapshot()
            .await?
            .dimension_cross(row, col, prefix, from, to)
            .await
    }
    async fn note_movements(&self, from: Date, to: Date) -> Result<Vec<NoteMovement>, AppError> {
        self.ledger_snapshot().await?.note_movements(from, to).await
    }
    async fn partner_balances(&self, from: Date, to: Date) -> Result<Vec<ObjectBalance>, AppError> {
        self.ledger_snapshot()
            .await?
            .partner_balances(from, to)
            .await
    }
    async fn report_settings(&self) -> Result<ReportSettings, AppError> {
        self.ledger_snapshot().await?.report_settings().await
    }
}

impl TaxRead for Db {
    async fn invoice_rows(
        &self,
        direction: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<InvoiceRecord>, AppError> {
        self.ledger_snapshot()
            .await?
            .invoice_rows(direction, from, to)
            .await
    }
    async fn vat_ledger_net(&self, prefix: &str, from: Date, to: Date) -> Result<i64, AppError> {
        self.ledger_snapshot()
            .await?
            .vat_ledger_net(prefix, from, to)
            .await
    }
    async fn s61_opening(&self, from: Date, to: Date) -> Result<i64, AppError> {
        self.ledger_snapshot().await?.s61_opening(from, to).await
    }
    async fn s61_payments(&self, from: Date, to: Date) -> Result<Vec<VatPayment>, AppError> {
        self.ledger_snapshot().await?.s61_payments(from, to).await
    }
    async fn vat_by_rate(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        self.ledger_snapshot().await?.vat_by_rate(from, to).await
    }
    async fn vat_adjust_by_rate(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        self.ledger_snapshot()
            .await?
            .vat_adjust_by_rate(from, to)
            .await
    }
    async fn vat_by_month(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        self.ledger_snapshot().await?.vat_by_month(from, to).await
    }
    async fn vat_adjust_by_month(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        self.ledger_snapshot()
            .await?
            .vat_adjust_by_month(from, to)
            .await
    }
    async fn prefix_net(&self, prefix: &str, cutoff: NetCutoff) -> Result<i64, AppError> {
        self.ledger_snapshot()
            .await?
            .prefix_net(prefix, cutoff)
            .await
    }
    async fn vat_filings(&self, before: Date) -> Result<VatFilings, AppError> {
        self.ledger_snapshot().await?.vat_filings(before).await
    }
    async fn vat_offset_by_end(&self, from: Date, to: Date) -> Result<i64, AppError> {
        self.ledger_snapshot()
            .await?
            .vat_offset_by_end(from, to)
            .await
    }
    async fn vat_offset_by_posting(&self, from: Date, to: Date) -> Result<i64, AppError> {
        self.ledger_snapshot()
            .await?
            .vat_offset_by_posting(from, to)
            .await
    }
    async fn pending_vouchers(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Vec<PendingVoucher>, AppError> {
        self.ledger_snapshot()
            .await?
            .pending_vouchers(from, to)
            .await
    }
    async fn cash_daily(&self, to: Date) -> Result<Vec<CashDay>, AppError> {
        self.ledger_snapshot().await?.cash_daily(to).await
    }
    async fn payable_lines(&self, to: Date) -> Result<Vec<PayableLine>, AppError> {
        self.ledger_snapshot().await?.payable_lines(to).await
    }
    async fn direct_cash_vouchers(&self, from: Date, to: Date) -> Result<Vec<String>, AppError> {
        self.ledger_snapshot()
            .await?
            .direct_cash_vouchers(from, to)
            .await
    }
    async fn closing_profit(&self, from: Date, to: Date) -> Result<ClosingProfit, AppError> {
        self.ledger_snapshot().await?.closing_profit(from, to).await
    }
}

impl NoteSource for Db {
    async fn note_facts(&self, actor: &Actor) -> Result<NoteFacts, AppError> {
        self.notetext().note_facts(actor).await
    }
    async fn list_note_texts(
        &self,
        actor: &Actor,
        year: i32,
    ) -> Result<Vec<NoteTextRow>, AppError> {
        self.notetext().list_note_texts(actor, year).await
    }
    async fn list_interim_note_texts(
        &self,
        actor: &Actor,
        to: &str,
    ) -> Result<Vec<NoteTextRow>, AppError> {
        self.notetext().list_interim_note_texts(actor, to).await
    }
}
