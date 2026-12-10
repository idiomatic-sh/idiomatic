//! Arguments of the closure operator.
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::{first, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::{ColumnName, Shape};

/// The input step and endpoint names written in the query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EdgeArguments {
    /// The step containing the edge table.
    pub edges: StepNumber,
    /// The column containing each edge origin.
    pub source: ColumnName,
    /// The column containing each edge destination.
    pub destination: ColumnName,
    /// The ordered columns identifying independent graphs.
    pub keys: EdgeKeys,
}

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

item!(Closure, EdgeArguments);
