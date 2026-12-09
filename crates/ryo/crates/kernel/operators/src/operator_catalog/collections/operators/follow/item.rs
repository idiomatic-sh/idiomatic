//! Operations for follow calls.
use super::super::closure::item::EdgeArguments;
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::concepts::arguments::types::StepInputs;

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &EdgeArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

use crate::operator_catalog::concepts::columns::service::{first, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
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

/// Execute the historical follow operator into the caller's table.
pub(crate) fn run(
    arguments: &EdgeArguments,
    source: &impl ryo_table::TableColumns,
    shape: &Shape,
    writer: &mut impl ryo_table::TableWrite,
    scratch: &mut crate::kernels::schema::GraphScratch,
) -> Result<(), OperatorFault> {
    let endpoints = crate::kernels::schema::Endpoints {
        start: &arguments.source,
        end: &arguments.destination,
    };
    let partitions = match &arguments.keys {
        EdgeKeys::Written(names) => names.as_slice(),
        EdgeKeys::Unwritten => &[],
    };
    crate::operator_catalog::collections::operators::closure::item::traverse(
        scratch,
        endpoints,
        partitions,
        source,
        shape,
        writer,
        crate::kernels::schema::Destinations::Fixed,
    )
    .map_err(crate::operator_catalog::collections::operators::closure::item::graph_fault)
}

item!(Follow, EdgeArguments);
