//! Operations for follow calls.
use super::super::closure::item::EdgeArguments;
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::{first, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &EdgeArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(arguments: &EdgeArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    let mut output = match &arguments.keys {
        EdgeKeys::Unwritten => Vec::new(),
        EdgeKeys::Written(keys) => pick(source, keys)?,
    };
    output.extend([
        named(source, &arguments.source)?.clone(),
        named(source, &arguments.destination)?.clone(),
    ]);
    Ok(output.into())
}

item!(Follow, EdgeArguments);
