//! Catalog and execution behavior for the as-of operator.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::interface::{ColumnsServicePort, PairIo};
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;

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

impl<'scan, Session> crate::kernels::concepts::as_of_kernel::interface::AsOfKernelServicePort
    for Session
where
    Session: ColumnsServicePort<'scan, 0, Right = <Session as ColumnsServicePort<'scan, 0>>::Left>,
    Session::Matcher: OrderedMatchGroupsServicePort,
{
    type Arguments = AsOfArguments;
    /// Pair each left row with its nearest eligible peers.
    fn write_as_of(
        &mut self,
        arguments: &AsOfArguments,
        left_shape: &Shape,
        right_shape: &Shape,
        excluded: Option<&[ryo_table::table::types::CellWord]>,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let matcher = self.matcher();
                let PairIo {
                    left,
                    right,
                    writer: out,
                    related: [],
                } = self.active_pair();
                matcher.pair_rows(
                    &super::super::ordered_match::types::Input {
                        rows: left,
                        shape: left_shape,
                        keys: &arguments.left_on,
                        order: &arguments.left_order,
                    },
                    &super::super::ordered_match::types::Input {
                        rows: right,
                        shape: right_shape,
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
