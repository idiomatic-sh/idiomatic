//! Operations for group max calls.
use super::super::group_min::item::GroupOrderArguments;
use crate::operator_catalog::concepts::arguments::types::StepInputs;

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::OperatorFault;
use crate::operator_catalog::concepts::columns::service::first;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

item!(GroupMax, GroupOrderArguments);
