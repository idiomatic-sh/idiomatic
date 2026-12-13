//! Arguments of the ordered-match operator.
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::prepare::concepts::steps::types::StepNumber;

/// `ordered-match`: left and right rows of one key paired in the order of their order columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderedMatchArguments {
    /// The left rows.
    pub left: StepNumber,
    /// The right rows.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ColumnName>,
    /// The right key's columns.
    pub right_on: Vec<ColumnName>,
    /// The left order column.
    pub left_order: ColumnName,
    /// The right order column.
    pub right_order: ColumnName,
    /// The columns written, each from one side.
    pub output: Vec<OutputColumn>,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &OrderedMatchArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::sided;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &OrderedMatchArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    sided(shapes, &arguments.output)
}

use super::types::{Input, Pairing};
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedPairing as _;
use ryo_symbols::Dictionary;
use ryo_table::{ColumnName, TableColumns};
item!(OrderedMatch, OrderedMatchArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::OrderedMatchKernel for Owner
{
    type Arguments = OrderedMatchArguments;
    /// Consume later rows once per key in order.
    fn write_ordered_match<T>(
        &self,
        arguments: &OrderedMatchArguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        dictionary: &Dictionary<impl instrumentation::Instruments>,
        out: &mut impl RowWrite,
    ) -> Result<(), OperatorFault>
    where
        T: TableColumns,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.pair_rows(
                    &Input {
                        rows: left.rows,
                        shape: left.shape,
                        keys: &arguments.left_on,
                        order: &arguments.left_order,
                    },
                    &Input {
                        rows: right.rows,
                        shape: right.shape,
                        keys: &arguments.right_on,
                        order: &arguments.right_order,
                    },
                    &arguments.output,
                    Pairing::Consume(dictionary),
                    None,
                    out,
                )
            })
    }
}
