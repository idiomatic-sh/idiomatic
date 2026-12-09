//! Arguments of the cycles operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// The input step and endpoint names written in the query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CyclesArguments {
    /// The step containing the edge table.
    pub edges: StepNumber,
    /// The column containing each edge origin.
    pub source: ryo_table::ColumnName,
    /// The column containing each edge destination.
    pub destination: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &CyclesArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

use crate::operator_catalog::concepts::columns::service::{first, named};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &CyclesArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    Ok(vec![
        named(source, &arguments.source)?.clone(),
        named(source, &arguments.destination)?.clone(),
    ]
    .into())
}

/// Execute the historical cycles operator into the caller's table.
pub(crate) fn run(
    arguments: &CyclesArguments,
    source: &impl ryo_table::TableColumns,
    shape: &Shape,
    writer: &mut impl ryo_table::TableWrite,
    scratch: &mut crate::kernels::schema::GraphScratch,
) -> Result<(), OperatorFault> {
    let endpoints = crate::kernels::schema::Endpoints {
        start: &arguments.source,
        end: &arguments.destination,
    };
    crate::operator_catalog::collections::operators::closure::item::cycles(
        scratch, endpoints, source, shape, writer,
    )
    .map_err(crate::operator_catalog::collections::operators::closure::item::graph_fault)
}

item!(Cycles, CyclesArguments);
