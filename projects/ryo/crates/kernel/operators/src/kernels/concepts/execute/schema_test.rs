//! The left operand determines the primary reader, even when written second.
use super::schema::KernelDispatch;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SetArguments};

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
