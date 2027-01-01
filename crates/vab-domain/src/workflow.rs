use crate::permission::{Action, Actor, Function};
use crate::voucher::{Voucher, VoucherStatus};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowAction {
    Submit,
    Return,
    Approve,
    Post,
    SelfPost,
    Unpost,
    Cancel,
}

impl WorkflowAction {
    pub const ALL: [WorkflowAction; 7] = [
        Self::Submit,
        Self::Return,
        Self::Approve,
        Self::Post,
        Self::SelfPost,
        Self::Unpost,
        Self::Cancel,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Submit => "submit",
            Self::Return => "return",
            Self::Approve => "approve",
            Self::Post => "post",
            Self::SelfPost => "self_post",
            Self::Unpost => "unpost",
            Self::Cancel => "cancel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorkflowError {
    #[error("Bạn không có quyền thực hiện thao tác này.")]
    Forbidden,
    #[error(
        "Chứng từ do người khác lập hoặc ghi sổ: vai trò của bạn chưa được cấp quyền thao tác trên chứng từ của người khác (kế toán trưởng cấp ở Vai trò và quyền hạn)."
    )]
    NotOwnVoucher,
    #[error("Không thể {action} chứng từ ở trạng thái {from}.")]
    InvalidTransition {
        from: &'static str,
        action: &'static str,
    },
    #[error(
        "Người lập chứng từ không được tự duyệt hoặc ghi sổ chứng từ của mình (cần quyền Tự ghi sổ)."
    )]
    SeparationOfDuties,
}

impl WorkflowError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Forbidden => "forbidden",
            Self::NotOwnVoucher => "not_own_voucher",
            Self::InvalidTransition { .. } => "invalid_transition",
            Self::SeparationOfDuties => "separation_of_duties",
        }
    }
}

pub fn can_unpost(actor: &Actor, v: &Voucher) -> Result<(), WorkflowError> {
    let g = actor.grants(Function::for_voucher_type(&v.voucher_type));
    if actor.is_data_admin || g.contains(Action::UNPOST_ANY) {
        return Ok(());
    }
    let own = v.created_by == actor.user_id || v.posted_by == Some(actor.user_id);
    let allowed = g.contains(Action::UNPOST) || actor.self_posting;
    match (own, allowed) {
        (true, true) => Ok(()),
        (false, true) => Err(WorkflowError::NotOwnVoucher),
        _ => Err(WorkflowError::Forbidden),
    }
}

pub fn transition(
    v: &Voucher,
    action: WorkflowAction,
    actor: &Actor,
) -> Result<VoucherStatus, WorkflowError> {
    let f = Function::for_voucher_type(&v.voucher_type);
    let bad = || WorkflowError::InvalidTransition {
        from: v.status.as_str(),
        action: action.as_str(),
    };
    let not_creator = || {
        if v.created_by == actor.user_id {
            Err(WorkflowError::SeparationOfDuties)
        } else {
            Ok(())
        }
    };
    match action {
        WorkflowAction::Submit => {
            if v.status != VoucherStatus::Draft {
                return Err(bad());
            }
            if !actor.has(f, Action::CREATE) {
                return Err(WorkflowError::Forbidden);
            }
            if v.created_by != actor.user_id && !actor.may_touch_others(f) {
                return Err(WorkflowError::NotOwnVoucher);
            }
            Ok(VoucherStatus::Submitted)
        }
        WorkflowAction::Return | WorkflowAction::Approve => {
            if v.status != VoucherStatus::Submitted {
                return Err(bad());
            }
            if !actor.has(f, Action::APPROVE) {
                return Err(WorkflowError::Forbidden);
            }
            not_creator()?;
            Ok(if action == WorkflowAction::Return {
                VoucherStatus::Draft
            } else {
                VoucherStatus::Approved
            })
        }
        WorkflowAction::Post => {
            if v.status != VoucherStatus::Approved {
                return Err(bad());
            }
            if !actor.has(f, Action::POST) {
                return Err(WorkflowError::Forbidden);
            }
            not_creator()?;
            Ok(VoucherStatus::Posted)
        }
        WorkflowAction::SelfPost => {
            if !matches!(
                v.status,
                VoucherStatus::Draft | VoucherStatus::Submitted | VoucherStatus::Approved
            ) {
                return Err(bad());
            }
            if !actor.can_self_post(v) {
                return Err(if v.created_by == actor.user_id {
                    WorkflowError::Forbidden
                } else {
                    WorkflowError::NotOwnVoucher
                });
            }
            Ok(VoucherStatus::Posted)
        }
        WorkflowAction::Unpost => {
            if v.status != VoucherStatus::Posted {
                return Err(bad());
            }
            can_unpost(actor, v)?;
            Ok(VoucherStatus::Draft)
        }
        WorkflowAction::Cancel => {
            let unposted = v.status == VoucherStatus::Draft && v.posting_revision > 0;
            if v.status != VoucherStatus::Posted && !unposted {
                return Err(bad());
            }
            can_unpost(actor, v)?;
            Ok(VoucherStatus::Cancelled)
        }
    }
}

pub fn allowed_actions(v: &Voucher, actor: &Actor) -> Vec<WorkflowAction> {
    WorkflowAction::ALL
        .into_iter()
        .filter(|a| transition(v, *a, actor).is_ok())
        .collect()
}

pub fn can_edit_draft(v: &Voucher, actor: &Actor, action: Action) -> Result<(), WorkflowError> {
    if v.status != VoucherStatus::Draft {
        return Err(WorkflowError::InvalidTransition {
            from: v.status.as_str(),
            action: "sửa",
        });
    }
    let f = Function::for_voucher_type(&v.voucher_type);
    if actor.is_data_admin {
        return Ok(());
    }
    if !actor.has(f, action) {
        return Err(WorkflowError::Forbidden);
    }
    if v.created_by != actor.user_id && !actor.may_touch_others(f) {
        return Err(WorkflowError::NotOwnVoucher);
    }
    Ok(())
}
