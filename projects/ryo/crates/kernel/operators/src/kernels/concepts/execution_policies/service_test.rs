//! Check that each execution borrows the same caller-selected instances.
use super::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort as _;
use crate::operands::types::ProbeMark;
use instrumentation::recording::Recorder;
#[test]
fn worker_reuses_its_installed_policies() {
    check(&crate::builder::execution(Recorder::default()));
}

fn check(policies: &impl ExecutionPoliciesServicePort) {
    assert!(std::ptr::eq(policies.evaluator(), policies.evaluator()));
    assert!(std::ptr::eq(policies.resolver(), policies.resolver()));
    assert!(std::ptr::eq(policies.native(), policies.native()));
    assert!(std::ptr::eq(policies.order(), policies.order()));
    assert_eq!(
        policies
            .order()
            .partner_ordinal(&ProbeMark::Probed(0.into())),
        0.into()
    );
}
