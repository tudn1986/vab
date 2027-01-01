use std::collections::HashMap;
use time::OffsetDateTime;
use time::macros::date;
use vab_domain::numbering::VoucherNo;
use vab_domain::permission::{Action, Actor, Function, default_roles};
use vab_domain::workflow::{WorkflowAction as A, transition};
use vab_domain::*;

const STATES: [VoucherStatus; 5] = [
    VoucherStatus::Draft,
    VoucherStatus::Submitted,
    VoucherStatus::Approved,
    VoucherStatus::Posted,
    VoucherStatus::Cancelled,
];

fn voucher(author: UserId, status: VoucherStatus) -> Voucher {
    Voucher {
        id: VoucherId::new(),
        voucher_type: VoucherType::new("PT").unwrap(),
        voucher_no: VoucherNo::new("PT1").unwrap(),
        number_rule_id: None,
        currency: None,
        exchange_rate: None,
        cash_functional: false,
        voucher_date: date!(2026 - 03 - 01),
        posting_date: date!(2026 - 03 - 01),
        memo: String::new(),
        object_id: None,
        status,
        created_by: author,
        created_at: OffsetDateTime::UNIX_EPOCH,
        approved_by: None,
        posted_by: None,
        posted_at: None,
        version: 1,
        request_id: None,
        posting_revision: 0,
        source: "manual".into(),
        entry_id: None,
        lines: vec![],
    }
}

fn expected(
    status: VoucherStatus,
    action: A,
    rights: Action,
    admin: bool,
    tick: bool,
    is_author: bool,
) -> Option<VoucherStatus> {
    use VoucherStatus::*;
    let has = |a: Action| admin || rights.contains(a);
    match action {
        A::Submit => (status == Draft
            && has(Action::CREATE)
            && (is_author || admin || rights.contains(Action::EDIT_ANY)))
        .then_some(Submitted),
        A::Approve => {
            (status == Submitted && has(Action::APPROVE) && !is_author).then_some(Approved)
        }
        A::Return => (status == Submitted && has(Action::APPROVE) && !is_author).then_some(Draft),
        A::Post => (status == Approved && has(Action::POST) && !is_author).then_some(Posted),
        A::SelfPost => (matches!(status, Draft | Submitted | Approved)
            && (is_author || admin || rights.contains(Action::EDIT_ANY))
            && (admin || (tick && rights.contains(Action::CREATE))))
        .then_some(Posted),
        A::Unpost => (status == Posted
            && (admin
                || rights.contains(Action::UNPOST_ANY)
                || (is_author && (rights.contains(Action::UNPOST) || tick))))
            .then_some(Draft),
        A::Cancel => (status == Posted
            && (admin
                || rights.contains(Action::UNPOST_ANY)
                || (is_author && (rights.contains(Action::UNPOST) || tick))))
            .then_some(Cancelled),
    }
}

#[test]
fn the_whole_matrix_agrees_with_the_hand_written_table() {
    let roles = default_roles();
    assert_eq!(roles.len(), 6);
    let mut cells = 0;
    for role in &roles {
        for tick in [false, true] {
            for is_author in [true, false] {
                for status in STATES {
                    for action in A::ALL {
                        let me = UserId::new();
                        let author = if is_author { me } else { UserId::new() };
                        let grants: HashMap<Function, Action> =
                            role.grants.iter().map(|(f, a)| (*f, *a)).collect();
                        let actor = Actor::new(me, "x", role.is_admin, tick, grants);
                        let v = voucher(author, status);
                        let got = transition(&v, action, &actor).ok();
                        let rights = role
                            .grants
                            .get(&Function::CashReceipt)
                            .copied()
                            .unwrap_or(Action::empty());
                        let want = expected(
                            status,
                            action,
                            rights,
                            role.is_admin,
                            tick || role.is_admin,
                            is_author,
                        );
                        assert_eq!(
                            got, want,
                            "role {} tick={tick} author={is_author} state={status:?} action={action:?}",
                            role.code
                        );
                        cells += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cells, 6 * 2 * 2 * 5 * 7);
}

#[test]
fn every_refusal_carries_a_stable_code() {
    let me = UserId::new();
    let viewer = default_roles()
        .into_iter()
        .find(|r| r.code == "XEM")
        .unwrap();
    let grants: HashMap<Function, Action> = viewer.grants.into_iter().collect();
    let actor = Actor::new(me, "x", false, false, grants);
    let mut codes = std::collections::BTreeSet::new();
    for status in STATES {
        for action in A::ALL {
            if let Err(e) = transition(&voucher(me, status), action, &actor) {
                codes.insert(e.code());
            }
        }
    }
    assert!(
        codes.contains("forbidden") && codes.contains("invalid_transition"),
        "{codes:?}"
    );
}

#[test]
fn edit_and_delete_only_on_own_drafts() {
    use vab_domain::workflow::can_edit_draft;
    let me = UserId::new();
    let ketoan = default_roles()
        .into_iter()
        .find(|r| r.code == "KTTT")
        .unwrap();
    let with_any = Actor::new(
        me,
        "x",
        false,
        false,
        ketoan.grants.clone().into_iter().collect(),
    );
    assert!(
        can_edit_draft(
            &voucher(UserId::new(), VoucherStatus::Draft),
            &with_any,
            Action::EDIT
        )
        .is_ok(),
        "default role may edit someone else's draft"
    );
    let own_only: std::collections::HashMap<Function, Action> = ketoan
        .grants
        .into_iter()
        .map(|(f, a)| (f, a - Action::EDIT_ANY))
        .collect();
    let actor = Actor::new(me, "x", false, false, own_only);
    assert!(can_edit_draft(&voucher(me, VoucherStatus::Draft), &actor, Action::EDIT).is_ok());
    assert!(
        can_edit_draft(
            &voucher(UserId::new(), VoucherStatus::Draft),
            &actor,
            Action::EDIT
        )
        .is_err(),
        "someone else's draft"
    );
    assert!(
        can_edit_draft(&voucher(me, VoucherStatus::Submitted), &actor, Action::EDIT).is_err(),
        "not a draft any more"
    );
    assert!(can_edit_draft(&voucher(me, VoucherStatus::Posted), &actor, Action::DELETE).is_err());
}
