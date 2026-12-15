//! Catalog and execution behavior for the as-of operator.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort as _;

use crate::operator_catalog::types::AsOfArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &AsOfArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::sided;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &AsOfArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    sided(shapes, &arguments.output)
}

item!(AsOfItem, AsOf, AsOfArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::super::interface::AsOfKernelServicePort for Owner
{
    type Arguments = AsOfArguments;
    /// Pair each left row with its nearest eligible peers.
    fn write_as_of<T>(
        &self,
        arguments: &AsOfArguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        excluded: Option<&[ryo_table::table::types::CellWord]>,
        out: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        T: ryo_table::table_columns::interface::TableColumnsServicePort,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.pair_rows(
                    &super::super::ordered_match::types::Input {
                        rows: left.rows,
                        shape: left.shape,
                        keys: &arguments.left_on,
                        order: &arguments.left_order,
                    },
                    &super::super::ordered_match::types::Input {
                        rows: right.rows,
                        shape: right.shape,
                        keys: &arguments.right_on,
                        order: &arguments.right_order,
                    },
                    &arguments.output,
                    super::super::ordered_match::types::Pairing::Nearest(arguments.bound),
                    excluded,
                    out,
                )
            })
    }
}
