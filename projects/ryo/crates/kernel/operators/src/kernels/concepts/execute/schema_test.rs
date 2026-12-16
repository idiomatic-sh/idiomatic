//! Dispatch uses the left operand and publishes exactly one kernel result.
use super::schema::KernelDispatch;
use crate::kernels::types::KernelOutcome;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SetArguments};
use crate::run::types::{NodeTable, TableHandle};

#[test]
fn set_dispatch_resolves_the_written_position_of_the_left_operand() {
    let left = 7.into();
    let right = 5.into();
    let reversed = OperatorCall::Intersection(SetArguments {
        left,
        right,
        written_inputs: StepInputs(vec![right, left]),
    });
    let KernelDispatch::Standard(primary) = KernelDispatch::try_from(&reversed).unwrap() else {
        panic!("intersection needs the standard pull loop")
    };
    assert_eq!(primary, Some(1.into()));

    let missing = OperatorCall::Difference(SetArguments {
        left,
        right,
        written_inputs: StepInputs(vec![right]),
    });
    assert_eq!(
        KernelDispatch::try_from(&missing).err(),
        Some(OperatorFault::MissingInput)
    );
}

#[test]
fn an_empty_publication_and_a_missing_result_have_distinct_statuses() {
    let empty = KernelOutcome::<u8>::from((3_u64.into(), NodeTable::Empty));
    let missing = KernelOutcome::<u8>::from((4_u64.into(), NodeTable::Absent));
    assert_eq!(empty.as_ref(), &Ok(()));
    assert_eq!(missing.as_ref(), &Err(OperatorFault::NotRun));
    assert!(matches!(empty.output, NodeTable::Empty));
    assert!(matches!(missing.output, NodeTable::Absent));
    assert_eq!(u64::from(empty.rows_in), 3);
    assert_eq!(u64::from(missing.rows_in), 4);
}

#[test]
fn a_materialized_result_transfers_owned_storage_and_retains_accounting() {
    let table = vec![3_u8, 5];
    let original = table.as_ptr();
    let outcome = KernelOutcome::from((7_u64.into(), NodeTable::Materialized(table)));
    assert_eq!(outcome.as_ref(), &Ok(()));
    assert_eq!(u64::from(outcome.rows_in), 7);
    let NodeTable::Materialized(TableHandle::Owned(rows)) = outcome.output else {
        panic!("a replacement kernel must transfer its table to the worker");
    };
    assert_eq!(rows, [3, 5]);
    assert_eq!(rows.as_ptr(), original);
}

#[test]
fn a_refusal_preserves_the_fault_without_publishing_or_counting_rows() {
    let outcome = KernelOutcome::<u8>::from(OperatorFault::Interrupted);
    assert_eq!(outcome.as_ref(), &Err(OperatorFault::Interrupted));
    assert_eq!(u64::from(outcome.rows_in), 0);
    assert!(matches!(outcome.output, NodeTable::Absent));
}
