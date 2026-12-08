//! Arguments of the closure operator.
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// The input step and endpoint names written in the query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EdgeArguments {
    /// The step containing the edge table.
    pub edges: StepNumber,
    /// The column containing each edge origin.
    pub source: ryo_table::ColumnName,
    /// The column containing each edge destination.
    pub destination: ryo_table::ColumnName,
    /// The ordered columns identifying independent graphs.
    pub keys: EdgeKeys,
}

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

/// Execute the historical closure operator into the caller's table.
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
    crate::kernels::schema::traverse(
        scratch,
        endpoints,
        partitions,
        source,
        shape,
        writer,
        crate::kernels::schema::Destinations::Reachable,
    )
    .map_err(crate::kernels::schema::graph_fault)
}

item!(Closure, EdgeArguments);
