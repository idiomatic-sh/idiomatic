//! Arguments of the as-of operator.
use crate::operator_catalog::concepts::arguments::types::AsOfBound;
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// `as-of`: each left row with the nearest right row of its key on the order the bound names.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AsOfArguments {
    /// The rows each answered once.
    pub left: StepNumber,
    /// The rows searched.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ryo_table::ColumnName>,
    /// The right key's columns.
    pub right_on: Vec<ryo_table::ColumnName>,
    /// The left order column.
    pub left_order: ryo_table::ColumnName,
    /// The right order column.
    pub right_order: ryo_table::ColumnName,
    /// Which right row is the nearest.
    pub bound: AsOfBound,
    /// The columns written, each from one side.
    pub output: Vec<OutputColumn>,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &AsOfArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::sided;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(arguments: &AsOfArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    sided(shapes, &arguments.output)
}

item!(AsOf, AsOfArguments);
