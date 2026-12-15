//! Catalog and execution behavior for the ordered-match operator.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;

use crate::operator_catalog::types::OrderedMatchArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &OrderedMatchArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::sided;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &OrderedMatchArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    sided(shapes, &arguments.output)
}

use super::types::{Input, Pairing};
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
item!(OrderedMatchItem, OrderedMatch, OrderedMatchArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::super::interface::OrderedMatchKernelServicePort for Owner
{
    type Arguments = OrderedMatchArguments;
    /// Consume later rows once per key in order.
    fn write_ordered_match<T>(
        &self,
        arguments: &OrderedMatchArguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        dictionary: &Dictionary,
        out: &mut impl RowWriteServicePort,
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
