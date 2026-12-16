//! A regular select cannot be treated as a seeded closure.
use super::schema::{SeedCandidate, SeededTarget};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::concepts::select_execution::schema::SeedJoin;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::test_operations;
use instrumentation::Off;

#[test]
fn single_source_has_no_seed_projection() {
    let work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = &work.plan.as_ref()[work.node];
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected select")
    };
    let step = bound.binding.as_ref().expect("bound selection");
    let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
        panic!("expected selection")
    };
    assert!(
        Option::<SeededTarget<'_>>::from(SeedCandidate(
            &work.plan,
            bound,
            SeedJoin(selection, args)
        ))
        .is_none()
    );
}
