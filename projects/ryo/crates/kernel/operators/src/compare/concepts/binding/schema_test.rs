//! Verify binding retains the selected arguments and the terminal failure.
use super::schema::{BindingReply, SelectBinder};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;

#[test]
fn a_deferred_start_is_distinct_from_a_completed_failure() {
    assert!(matches!(BindingReply::from(None), BindingReply::Start));
    assert!(matches!(
        BindingReply::from(Some(Err(OperatorFault::NotRun))),
        BindingReply::Compiled(Err(OperatorFault::NotRun))
    ));
}

#[test]
fn the_binder_borrows_the_original_select_arguments() {
    let calls = crate::test_operations::calls();
    let Some(OperatorCall::Select(args)) = calls
        .iter()
        .find(|call| matches!(call, OperatorCall::Select(_)))
    else {
        panic!("expected a select in the catalog fixture");
    };
    let binder = SelectBinder::from(args);
    assert!(std::ptr::eq(binder.as_ref(), args));
}
