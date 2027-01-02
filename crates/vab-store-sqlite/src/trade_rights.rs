use crate::codec::IdBlob;
use crate::{Db, db};
use time::Date;
use vab_app::AppError;
use vab_app::ext101h::VoucherDueInput;
use vab_app::listing::GridQuery;
use vab_app::stock::StockCancelInput;
use vab_app::suggest::{SeenInput, SuggestQuery};
use vab_app::trade::TradeInput;
use vab_domain::VoucherId;
use vab_domain::permission::{Action, Actor, Function};

type Needs = Result<Vec<(Function, Action)>, AppError>;

fn kind_needs(kind: Option<&str>, action: Action) -> Vec<(Function, Action)> {
    match kind.map(str::trim).unwrap_or("") {
        "" => vec![(Function::Sale, action), (Function::Purchase, action)],
        "sale" => vec![(Function::Sale, action)],
        "purchase" => vec![(Function::Purchase, action)],
        _ => Vec::new(),
    }
}

impl Db {
    async fn doc_needs(&self, id: VoucherId, action: Action) -> Needs {
        let mut r = self.read().await?;
        let kind: Option<String> =
            sqlx::query_scalar("SELECT kind FROM trade_doc WHERE voucher_id = ?1")
                .bind(id.blob())
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?;
        Ok(kind.map_or_else(Vec::new, |k| kind_needs(Some(&k), action)))
    }

    pub(crate) async fn get_trade_needs(&self, _a: &Actor, id: VoucherId) -> Needs {
        self.doc_needs(id, Action::USE).await
    }

    pub(crate) async fn trade_input_needs(&self, _a: &Actor, id: VoucherId) -> Needs {
        self.doc_needs(id, Action::USE).await
    }

    pub(crate) async fn update_trade_needs(
        &self,
        _a: &Actor,
        id: VoucherId,
        _input: &TradeInput,
    ) -> Needs {
        self.doc_needs(id, Action::EDIT).await
    }

    pub(crate) async fn update_trade_checked_needs(
        &self,
        _a: &Actor,
        id: VoucherId,
        _input: &TradeInput,
        _expected_version: Option<i64>,
    ) -> Needs {
        self.doc_needs(id, Action::EDIT).await
    }

    pub(crate) async fn mark_trade_seen_needs(
        &self,
        _a: &Actor,
        id: VoucherId,
        _input: &SeenInput,
    ) -> Needs {
        self.doc_needs(id, Action::EDIT).await
    }

    pub(crate) async fn repost_trade_needs(&self, _a: &Actor, id: VoucherId) -> Needs {
        self.doc_needs(id, Action::EDIT).await
    }

    pub(crate) async fn cancel_trade_needs(
        &self,
        _a: &Actor,
        id: VoucherId,
        _input: &StockCancelInput,
    ) -> Needs {
        self.doc_needs(id, Action::UNPOST).await
    }

    pub(crate) async fn unpost_trade_needs(
        &self,
        _a: &Actor,
        id: VoucherId,
        _input: &StockCancelInput,
    ) -> Needs {
        self.doc_needs(id, Action::UNPOST).await
    }

    pub(crate) async fn purchase_suggest_needs(&self, _a: &Actor, _q: &SuggestQuery) -> Needs {
        Ok(vec![(Function::Purchase, Action::CREATE)])
    }

    pub(crate) async fn suggest_config_needs(&self, _a: &Actor) -> Needs {
        Ok(vec![(Function::Purchase, Action::CREATE)])
    }

    pub(crate) async fn list_trades_needs(
        &self,
        _a: &Actor,
        kind: Option<&str>,
        _from: Date,
        _to: Date,
    ) -> Needs {
        Ok(kind_needs(kind, Action::USE))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn list_trades_page_needs(
        &self,
        _a: &Actor,
        kind: Option<&str>,
        _from: Date,
        _to: Date,
        _limit: i64,
        _offset: i64,
        _status: Option<&str>,
        _text: Option<&str>,
    ) -> Needs {
        Ok(kind_needs(kind, Action::USE))
    }

    pub(crate) async fn count_trades_needs(
        &self,
        _a: &Actor,
        kind: Option<&str>,
        _from: Date,
        _to: Date,
        _status: Option<&str>,
        _text: Option<&str>,
    ) -> Needs {
        Ok(kind_needs(kind, Action::USE))
    }

    pub(crate) async fn list_trades_by_buyer_needs(
        &self,
        _a: &Actor,
        kind: Option<&str>,
        _from: Date,
        _to: Date,
        _buyer: &str,
    ) -> Needs {
        Ok(kind_needs(kind, Action::USE))
    }

    pub(crate) async fn trade_grid_needs(&self, _a: &Actor, kind: &str, _q: &GridQuery) -> Needs {
        Ok(match kind {
            "" => Vec::new(),
            k => kind_needs(Some(k), Action::USE),
        })
    }

    pub(crate) async fn voucher_due_needs(&self, _a: &Actor, id: VoucherId) -> Needs {
        self.doc_needs(id, Action::USE).await
    }

    pub(crate) async fn save_voucher_due_needs(
        &self,
        _a: &Actor,
        id: VoucherId,
        _input: &VoucherDueInput,
    ) -> Needs {
        self.doc_needs(id, Action::EDIT).await
    }

    pub(crate) async fn invoice_receipt_candidates_needs(
        &self,
        _a: &Actor,
        _partner: Option<&str>,
        _from: Date,
        _to: Date,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn list_invoice_receipts_needs(
        &self,
        _a: &Actor,
        _partner: Option<&str>,
        _from: Date,
        _to: Date,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn get_invoice_receipt_needs(&self, _a: &Actor, _id: VoucherId) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn cancel_invoice_receipt_needs(
        &self,
        _a: &Actor,
        _id: VoucherId,
        _input: &StockCancelInput,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::UNPOST)])
    }

    pub(crate) async fn transit_open_needs(
        &self,
        _a: &Actor,
        _as_of: Date,
        _partner: Option<&str>,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn list_transit_arrivals_needs(
        &self,
        _a: &Actor,
        _from: Date,
        _to: Date,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn get_transit_arrival_needs(&self, _a: &Actor, _id: VoucherId) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn cancel_transit_arrival_needs(
        &self,
        _a: &Actor,
        _id: VoucherId,
        _input: &StockCancelInput,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::UNPOST)])
    }

    pub(crate) async fn list_purchase_costs_needs(
        &self,
        _a: &Actor,
        _from: Date,
        _to: Date,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn get_purchase_cost_needs(&self, _a: &Actor, _id: VoucherId) -> Needs {
        Ok(vec![(Function::Purchase, Action::USE)])
    }

    pub(crate) async fn cancel_purchase_cost_needs(
        &self,
        _a: &Actor,
        _id: VoucherId,
        _input: &StockCancelInput,
    ) -> Needs {
        Ok(vec![(Function::Purchase, Action::UNPOST)])
    }
}
