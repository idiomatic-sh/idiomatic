//! Arguments of the as-of operator.
use crate::operator_catalog::concepts::arguments::types::AsOfBound;
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedPairing;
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
fn inputs(arguments: &AsOfArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &AsOfArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    shapes.sided(&arguments.output)
}

item!(AsOf, AsOfArguments);

impl<Owner: OperationInstruments + OrderedPairing> super::super::interface::AsOfKernel for Owner {
    type Arguments = AsOfArguments;
    /// Pair each left row with its nearest eligible peers.
    fn write_as_of<T>(
        &self,
        arguments: &AsOfArguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        excluded: Option<&[ryo_table::CellWord]>,
        out: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault>
    where
        T: ryo_table::TableColumns,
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
                    super::super::ordered_match::types::Pairing::<Owner::Kit>::Nearest(
                        arguments.bound,
                    ),
                    excluded,
                    out,
                )
            })
    }
}
