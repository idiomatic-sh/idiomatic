//! Arguments of the cycles operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::{first, named};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::Shape;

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

item!(Cycles, CyclesArguments);
